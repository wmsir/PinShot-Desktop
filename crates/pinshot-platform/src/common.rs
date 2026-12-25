use arboard::{Clipboard, Error as ArboardError, ImageData};
use enigo::{Axis, Enigo, Mouse, Settings as EnigoSettings};
use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
    },
    DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage,
};
use pinshot_core::types::{
    ColorSwatchItem, DetectedStorageTarget, DisplayTargetInfo, ImageExportFormat, OcrTextBlock,
    PhotoExportFormat, PhotoSiblingEntry, PixelColorSample, RectArea, WindowSnapRect,
    APP_IDENTIFIER,
};
use pinshot_core::{
    encode_rgba_frames_to_pdf, PdfExportOptions, PdfPageSizeMode, RecordableWindowInfo,
};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::fmt::Write as _;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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

/// Actions triggered when the user right-clicks the exterior red recording border line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeRecordingBorderAction {
    Stop,
    TogglePause,
    Restart,
    AddMarker,
    ToggleMicMute,
    ToggleControlBar,
    ToggleCameraBubble,
    ToggleTeleprompter,
    Cancel,
}

/// Live recording state mirrored onto the native recording border so its right-click menu
/// always displays accurate dynamic labels (e.g., Pause vs Resume, Show vs Hide Control Bar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRecordingBorderMenuState {
    pub mode: String,
    pub paused: bool,
    pub bar_visible: bool,
    pub mic_enabled: bool,
    pub mic_muted: bool,
    pub camera_visible: bool,
    pub teleprompter_visible: bool,
    pub locale: String,
    pub stop_shortcut: String,
    pub marker_shortcut: String,
}

impl Default for NativeRecordingBorderMenuState {
    fn default() -> Self {
        Self {
            mode: "mp4".to_string(),
            paused: false,
            bar_visible: true,
            mic_enabled: false,
            mic_muted: false,
            camera_visible: false,
            teleprompter_visible: false,
            locale: "zh-CN".to_string(),
            stop_shortcut: "Ctrl+Shift+R".to_string(),
            marker_shortcut: "Ctrl+Shift+M".to_string(),
        }
    }
}

/// Localized labels rendered inside the native exterior recording border context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRecordingBorderMenuLabels {
    pub gif_stop: String,
    pub gif_toggle_pause: String,
    pub gif_toggle_bar: String,
    pub gif_cancel: String,
    pub scroll_stop: String,
    pub scroll_cancel: String,
    pub video_stop: String,
    pub video_toggle_pause: String,
    pub video_restart: String,
    pub video_add_marker: String,
    pub video_toggle_mic: String,
    pub video_toggle_bar: String,
    pub video_toggle_camera: String,
    pub video_toggle_teleprompter: String,
    pub video_cancel: String,
}

fn append_shortcut_suffix(base: &str, shortcut: &str) -> String {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        base.to_string()
    } else {
        format!("{base} ({trimmed})")
    }
}

/// Builds localized menu labels for the native recording border context menu,
/// incorporating the user's active locale (`zh-CN`, `zh-TW`, or English fallback)
/// and configured recording hotkeys.
pub fn border_menu_labels(state: &NativeRecordingBorderMenuState) -> NativeRecordingBorderMenuLabels {
    let norm = state.locale.trim().replace('_', "-").to_ascii_lowercase();
    let is_zh_tw = norm == "zh-tw"
        || norm == "zh-hk"
        || norm == "zh-mo"
        || norm.starts_with("zh-hant");
    let is_zh_cn = norm.is_empty()
        || norm == "zh"
        || norm == "zh-cn"
        || norm == "zh-sg"
        || norm.starts_with("zh-hans");

    if is_zh_cn {
        NativeRecordingBorderMenuLabels {
            gif_stop: "完成并保存 GIF 动图".to_string(),
            gif_toggle_pause: if state.paused {
                "恢复 GIF 录制"
            } else {
                "暂停 GIF 录制"
            }
            .to_string(),
            gif_toggle_bar: if state.bar_visible {
                "隐藏 GIF 控制栏（后台继续录）"
            } else {
                "显示 GIF 控制栏"
            }
            .to_string(),
            gif_cancel: "取消本次 GIF 录制".to_string(),
            scroll_stop: "完成滚动长截图并复制".to_string(),
            scroll_cancel: "取消滚动长截图".to_string(),
            video_stop: append_shortcut_suffix("完成并导出视频", &state.stop_shortcut),
            video_toggle_pause: if state.paused {
                "恢复录制"
            } else {
                "暂停录制"
            }
            .to_string(),
            video_restart: "放弃当前片段并重新录制".to_string(),
            video_add_marker: append_shortcut_suffix("添加重点打点标记", &state.marker_shortcut),
            video_toggle_mic: if state.mic_muted {
                "恢复麦克风收音"
            } else {
                "静音麦克风"
            }
            .to_string(),
            video_toggle_bar: if state.bar_visible {
                "隐藏录屏悬浮条（转后台录屏）"
            } else {
                "显示录屏悬浮控制条"
            }
            .to_string(),
            video_toggle_camera: if state.camera_visible {
                "关闭摄像头画中画"
            } else {
                "开启摄像头画中画"
            }
            .to_string(),
            video_toggle_teleprompter: if state.teleprompter_visible {
                "隐藏录屏隐形提词器"
            } else {
                "呼出录屏隐形提词器"
            }
            .to_string(),
            video_cancel: "取消并放弃本次录屏".to_string(),
        }
    } else if is_zh_tw {
        NativeRecordingBorderMenuLabels {
            gif_stop: "完成並儲存 GIF 動圖".to_string(),
            gif_toggle_pause: if state.paused {
                "恢復 GIF 錄製"
            } else {
                "暫停 GIF 錄製"
            }
            .to_string(),
            gif_toggle_bar: if state.bar_visible {
                "隱藏 GIF 控制欄（後台繼續錄）"
            } else {
                "顯示 GIF 控制欄"
            }
            .to_string(),
            gif_cancel: "取消本次 GIF 錄製".to_string(),
            scroll_stop: "完成滾動長截圖並複製".to_string(),
            scroll_cancel: "取消滾動長截圖".to_string(),
            video_stop: append_shortcut_suffix("完成並匯出影片", &state.stop_shortcut),
            video_toggle_pause: if state.paused {
                "恢復錄製"
            } else {
                "暫停錄製"
            }
            .to_string(),
            video_restart: "放棄目前片段並重新錄製".to_string(),
            video_add_marker: append_shortcut_suffix("新增重點打點標記", &state.marker_shortcut),
            video_toggle_mic: if state.mic_muted {
                "恢復麥克風收音"
            } else {
                "靜音麥克風"
            }
            .to_string(),
            video_toggle_bar: if state.bar_visible {
                "隱藏錄屏懸浮條（轉後台錄屏）"
            } else {
                "顯示錄屏懸浮控制條"
            }
            .to_string(),
            video_toggle_camera: if state.camera_visible {
                "關閉攝影機畫中畫"
            } else {
                "開啟攝影機畫中畫"
            }
            .to_string(),
            video_toggle_teleprompter: if state.teleprompter_visible {
                "隱藏錄屏隱形提詞器"
            } else {
                "喚出錄屏隱形提詞器"
            }
            .to_string(),
            video_cancel: "取消並放棄本次錄屏".to_string(),
        }
    } else {
        NativeRecordingBorderMenuLabels {
            gif_stop: "Finish & Save GIF".to_string(),
            gif_toggle_pause: if state.paused {
                "Resume GIF Recording"
            } else {
                "Pause GIF Recording"
            }
            .to_string(),
            gif_toggle_bar: if state.bar_visible {
                "Hide GIF Control Bar (Keep Recording)"
            } else {
                "Show GIF Control Bar"
            }
            .to_string(),
            gif_cancel: "Cancel GIF Recording".to_string(),
            scroll_stop: "Finish Scrolling Capture & Copy".to_string(),
            scroll_cancel: "Cancel Scrolling Capture".to_string(),
            video_stop: append_shortcut_suffix("Finish & Export Video", &state.stop_shortcut),
            video_toggle_pause: if state.paused {
                "Resume Recording"
            } else {
                "Pause Recording"
            }
            .to_string(),
            video_restart: "Discard & Restart Recording".to_string(),
            video_add_marker: append_shortcut_suffix("Add Key Marker", &state.marker_shortcut),
            video_toggle_mic: if state.mic_muted {
                "Unmute Microphone"
            } else {
                "Mute Microphone"
            }
            .to_string(),
            video_toggle_bar: if state.bar_visible {
                "Hide Recording Bar (Record in Background)"
            } else {
                "Show Recording Control Bar"
            }
            .to_string(),
            video_toggle_camera: if state.camera_visible {
                "Close Camera Bubble"
            } else {
                "Open Camera Bubble"
            }
            .to_string(),
            video_toggle_teleprompter: if state.teleprompter_visible {
                "Hide Stealth Teleprompter"
            } else {
                "Show Stealth Teleprompter"
            }
            .to_string(),
            video_cancel: "Cancel & Discard Recording".to_string(),
        }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Normalizes OS monitor or window geometry into physical pixels.
/// On macOS, `xcap 0.9` reports `Monitor`/`Window` origin and dimensions in logical points while
/// `capture_image()` returns physical backing pixels (`scale_factor`× on Retina displays).
pub fn scale_monitor_origin_and_size_to_physical(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale_factor: f64,
    is_logical_coords: bool,
) -> (i32, i32, u32, u32) {
    if !is_logical_coords {
        return (x, y, width, height);
    }
    let scale = scale_factor.max(0.5);
    let px_x = (f64::from(x) * scale).round() as i32;
    let px_y = (f64::from(y) * scale).round() as i32;
    let px_w = ((f64::from(width) * scale).round().max(1.0)) as u32;
    let px_h = ((f64::from(height) * scale).round().max(1.0)) as u32;
    (px_x, px_y, px_w, px_h)
}

/// Projects a top-level window rectangle into a target display's local physical-pixel coordinate space.
#[allow(clippy::too_many_arguments)]
pub fn project_window_rect_to_display(
    wx: i32,
    wy: i32,
    width: u32,
    height: u32,
    display_origin_x: i32,
    display_origin_y: i32,
    display_width: u32,
    display_height: u32,
    scale_factor: f64,
    is_logical_coords: bool,
) -> Option<RectArea> {
    let (phys_x, phys_y, phys_w, phys_h) = scale_monitor_origin_and_size_to_physical(
        wx,
        wy,
        width,
        height,
        scale_factor,
        is_logical_coords,
    );
    if phys_w < 32 || phys_h < 32 {
        return None;
    }

    let disp_right = display_origin_x.saturating_add(display_width as i32);
    let disp_bottom = display_origin_y.saturating_add(display_height as i32);
    let w_right = phys_x.saturating_add(phys_w as i32);
    let w_bottom = phys_y.saturating_add(phys_h as i32);

    let left = phys_x.max(display_origin_x);
    let top = phys_y.max(display_origin_y);
    let right = w_right.min(disp_right);
    let bottom = w_bottom.min(disp_bottom);
    if right - left < 32 || bottom - top < 32 {
        return None;
    }

    Some(RectArea {
        x: left - display_origin_x,
        y: top - display_origin_y,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

/// Computes OCR-safe downscaled dimensions that stay strictly within `max_dim` while preserving aspect ratio.
pub fn compute_ocr_downscale_dims(width: u32, height: u32, max_dim: u32) -> (u32, u32) {
    let limit = max_dim.max(64);
    let long_edge = width.max(height);
    if long_edge <= limit {
        return (width.max(1), height.max(1));
    }
    let scale = f64::from(limit) / f64::from(long_edge);
    let dst_w = ((f64::from(width) * scale).floor() as u32).clamp(1, limit);
    let dst_h = ((f64::from(height) * scale).floor() as u32).clamp(1, limit);
    (dst_w, dst_h)
}

/// Rescales OCR bounding boxes produced on a downscaled buffer back into source pixel coordinates.
pub fn rescale_ocr_bounds(
    bounds: RectArea,
    ocr_w: u32,
    ocr_h: u32,
    src_w: u32,
    src_h: u32,
) -> RectArea {
    if ocr_w == 0 || ocr_h == 0 || (ocr_w == src_w && ocr_h == src_h) {
        return bounds;
    }
    let sx = f64::from(src_w) / f64::from(ocr_w);
    let sy = f64::from(src_h) / f64::from(ocr_h);
    let max_x = src_w.saturating_sub(1) as i32;
    let max_y = src_h.saturating_sub(1) as i32;
    let x = ((f64::from(bounds.x) * sx).round() as i32).clamp(0, max_x);
    let y = ((f64::from(bounds.y) * sy).round() as i32).clamp(0, max_y);
    let w = ((f64::from(bounds.width) * sx).round().max(1.0) as u32)
        .min(src_w.saturating_sub(x as u32).max(1));
    let h = ((f64::from(bounds.height) * sy).round().max(1.0) as u32)
        .min(src_h.saturating_sub(y as u32).max(1));
    RectArea {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Pure-Rust bilinear RGBA image resizer used for OCR dimension normalization.
pub fn resize_rgba_bilinear_platform(frame: &RgbaFrame, dst_w: u32, dst_h: u32) -> RgbaFrame {
    let target_w = dst_w.max(1);
    let target_h = dst_h.max(1);
    if frame.width == target_w && frame.height == target_h {
        return frame.clone();
    }

    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    let out_w = target_w as usize;
    let out_h = target_h as usize;
    let mut out = vec![0u8; out_w * out_h * 4];

    let x_ratio = if out_w > 1 {
        (src_w.saturating_sub(1)) as f64 / (out_w - 1) as f64
    } else {
        0.0
    };
    let y_ratio = if out_h > 1 {
        (src_h.saturating_sub(1)) as f64 / (out_h - 1) as f64
    } else {
        0.0
    };

    for y in 0..out_h {
        let sy = (y as f64) * y_ratio;
        let y0 = (sy.floor() as usize).min(src_h.saturating_sub(1));
        let y1 = (y0 + 1).min(src_h.saturating_sub(1));
        let fy = sy - y0 as f64;

        for x in 0..out_w {
            let sx = (x as f64) * x_ratio;
            let x0 = (sx.floor() as usize).min(src_w.saturating_sub(1));
            let x1 = (x0 + 1).min(src_w.saturating_sub(1));
            let fx = sx - x0 as f64;

            let i00 = (y0 * src_w + x0) * 4;
            let i10 = (y0 * src_w + x1) * 4;
            let i01 = (y1 * src_w + x0) * 4;
            let i11 = (y1 * src_w + x1) * 4;
            let dst_i = (y * out_w + x) * 4;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            for c in 0..4 {
                let val = f64::from(frame.rgba[i00 + c]) * w00
                    + f64::from(frame.rgba[i10 + c]) * w10
                    + f64::from(frame.rgba[i01 + c]) * w01
                    + f64::from(frame.rgba[i11 + c]) * w11;
                out[dst_i + c] = val.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    RgbaFrame {
        width: target_w,
        height: target_h,
        rgba: out,
    }
}

/// Enumerates all connected physical displays via `xcap` (normalized into physical pixels on macOS Retina).
pub fn list_displays() -> PlatformResult<Vec<DisplayTargetInfo>> {
    let monitors = Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    let is_macos = cfg!(target_os = "macos");
    let mut out = Vec::with_capacity(monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        let display_id = m.id().unwrap_or(idx as u32);
        let raw_name = m.name().unwrap_or_else(|_| format!("Display {}", idx + 1));
        let scale_factor = f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5);
        let (x, y, width_px, height_px) = scale_monitor_origin_and_size_to_physical(
            m.x().unwrap_or(0),
            m.y().unwrap_or(0),
            m.width().unwrap_or(1920),
            m.height().unwrap_or(1080),
            scale_factor,
            is_macos,
        );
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

/// Computes vertical OCR bands `(y_offset, band_height)` for tall stitched long screenshots so
/// Windows WinRT OCR (`MaxImageDimension ~ 2600`) preserves crisp readable typography instead of
/// crushing a `1000x12000` strip down to 216px wide.
pub fn compute_ocr_vertical_bands(width: u32, height: u32, max_dim: u32) -> Vec<(u32, u32)> {
    let limit = max_dim.max(256);
    if height == 0 {
        return Vec::new();
    }
    if height <= limit || height <= width.saturating_mul(2) {
        return vec![(0, height)];
    }

    let band_h = limit.min(height);
    let overlap = (band_h / 10).clamp(64, 240).min(band_h / 2);
    let step = band_h.saturating_sub(overlap).max(1);
    let mut bands = Vec::new();
    let mut y = 0u32;
    while y < height && bands.len() < 32 {
        let cur_h = height.saturating_sub(y).min(band_h);
        bands.push((y, cur_h));
        if y.saturating_add(cur_h) >= height {
            break;
        }
        y = y.saturating_add(step);
    }
    bands
}

/// Merges `OcrTextBlock`s emitted across overlapping vertical OCR bands, deduplicating lines
/// recognized twice in band seam zones and re-indexing in reading order `(y, x)`.
pub fn merge_tiled_ocr_blocks(mut raw_blocks: Vec<OcrTextBlock>) -> Vec<OcrTextBlock> {
    raw_blocks.sort_by(|a, b| a.bounds.y.cmp(&b.bounds.y).then_with(|| a.bounds.x.cmp(&b.bounds.x)));
    let mut merged: Vec<OcrTextBlock> = Vec::with_capacity(raw_blocks.len());
    for block in raw_blocks {
        let trimmed = block.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cy = block.bounds.y + (block.bounds.height as i32) / 2;
        let is_dup = merged.iter().rev().take(12).any(|prev| {
            if prev.text.trim() != trimmed {
                return false;
            }
            let prev_cy = prev.bounds.y + (prev.bounds.height as i32) / 2;
            let y_tol = (prev.bounds.height.max(block.bounds.height) as i32).clamp(16, 64);
            let x_diff = (prev.bounds.x - block.bounds.x).abs();
            (cy - prev_cy).abs() <= y_tol && x_diff <= 48
        });
        if !is_dup {
            merged.push(block);
        }
    }
    for (idx, block) in merged.iter_mut().enumerate() {
        block.id = format!("win_ocr_{idx}");
    }
    merged
}

/// Returns `true` for PinShot's own internal floating chrome windows (capture overlay, toast,
/// recording border, recorder/GIF bars, scroll HUD) so window-snapping never snaps onto them.
pub fn is_pinshot_internal_chrome_title(title: &str) -> bool {
    let lower = title.to_lowercase();
    let is_pinshot = lower.contains("pinshot") || title.contains("瞬贴");
    if !is_pinshot {
        return false;
    }
    lower.contains("overlay")
        || lower.contains("toast")
        || lower.contains("gif 录制栏")
        || lower.contains("gif-bar")
        || title.contains("录制区域边框")
        || title.contains("录屏控制栏")
        || title.contains("滚动长截图")
        || title.contains("SOP 录制栏")
        || lower.contains("sop-bar")
        || title.contains("分屏参考停靠栏")
        || lower.contains("split-dock")
        || title.contains("双图分屏对比")
        || lower.contains("split-compare")
        || title.contains("剪贴板")
        || title.contains("提词器")
        || title.contains("摄像头画中画")
}

/// Selects the display ID containing a CoreGraphics logical cursor point `(lx, ly)` by projecting
/// each `DisplayTargetInfo` back into non-overlapping logical coordinates (`x / scale`, `w / scale`).
/// Eliminates mixed-DPI overlap on macOS (e.g. 2x Retina + 1x external monitor).
pub fn select_display_for_logical_cursor(
    displays: &[DisplayTargetInfo],
    cursor_logical: Option<(f64, f64)>,
) -> Option<u32> {
    if let Some((lx, ly)) = cursor_logical {
        if lx.is_finite() && ly.is_finite() {
            if let Some(hit) = displays.iter().find(|d| {
                let scale = d.scale_factor.max(0.5);
                let left = f64::from(d.x) / scale;
                let top = f64::from(d.y) / scale;
                let right = left + f64::from(d.width_px) / scale;
                let bottom = top + f64::from(d.height_px) / scale;
                lx >= left && lx < right && ly >= top && ly < bottom
            }) {
                return Some(hit.display_id);
            }
        }
    }
    displays
        .iter()
        .find(|d| d.is_default)
        .or_else(|| displays.first())
        .map(|d| d.display_id)
}

/// Selects the display ID containing the physical cursor `(cx, cy)`, falling back to the
/// primary display (`is_default`) or the first available display.
pub fn select_display_for_cursor(
    displays: &[DisplayTargetInfo],
    cursor_xy: Option<(i32, i32)>,
) -> Option<u32> {
    if let Some((cx, cy)) = cursor_xy {
        let matches: Vec<&DisplayTargetInfo> = displays
            .iter()
            .filter(|d| {
                let right = d.x.saturating_add(i32::try_from(d.width_px).unwrap_or(i32::MAX));
                let bottom = d.y.saturating_add(i32::try_from(d.height_px).unwrap_or(i32::MAX));
                cx >= d.x && cx < right && cy >= d.y && cy < bottom
            })
            .collect();
        #[cfg(target_os = "macos")]
        if matches.len() > 1 {
            if let Some(logical_xy) = crate::macos::get_cursor_position_logical() {
                if let Some(id) = select_display_for_logical_cursor(displays, Some(logical_xy)) {
                    return Some(id);
                }
            }
        }
        if let Some(first) = matches.first() {
            return Some(first.display_id);
        }
    }
    displays
        .iter()
        .find(|d| d.is_default)
        .or_else(|| displays.first())
        .map(|d| d.display_id)
}

/// Captures a full display screenshot by optional `display_id` (defaults to monitor under cursor, then primary).
pub fn capture_display(display_id: Option<u32>) -> PlatformResult<(DisplayTargetInfo, RgbaFrame)> {
    let monitors = Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    if monitors.is_empty() {
        return Err(PlatformError::Capture("no active display detected".to_string()));
    }

    let is_macos = cfg!(target_os = "macos");
    let resolved_display_id = display_id.or_else(|| {
        let infos: Vec<DisplayTargetInfo> = monitors
            .iter()
            .enumerate()
            .map(|(idx, m)| {
                let scale_factor = f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5);
                let (x, y, width_px, height_px) = scale_monitor_origin_and_size_to_physical(
                    m.x().unwrap_or(0),
                    m.y().unwrap_or(0),
                    m.width().unwrap_or(1920),
                    m.height().unwrap_or(1080),
                    scale_factor,
                    is_macos,
                );
                DisplayTargetInfo {
                    display_id: m.id().unwrap_or(idx as u32),
                    name: String::new(),
                    x,
                    y,
                    width_px,
                    height_px,
                    scale_factor,
                    is_default: m.is_primary().unwrap_or(idx == 0),
                }
            })
            .collect();
        #[cfg(target_os = "macos")]
        {
            select_display_for_logical_cursor(&infos, crate::macos::get_cursor_position_logical())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let cursor_xy = crate::get_cursor_position_physical();
            select_display_for_cursor(&infos, cursor_xy)
        }
    });

    let selected_idx = if let Some(target_id) = resolved_display_id {
        monitors
            .iter()
            .enumerate()
            .position(|(idx, m)| m.id().unwrap_or(idx as u32) == target_id)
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
    let scale_factor = f64::from(monitor.scale_factor().unwrap_or(1.0)).max(0.5);
    let (phys_x, phys_y, _, _) = scale_monitor_origin_and_size_to_physical(
        monitor.x().unwrap_or(0),
        monitor.y().unwrap_or(0),
        monitor.width().unwrap_or(captured_w),
        monitor.height().unwrap_or(captured_h),
        scale_factor,
        cfg!(target_os = "macos"),
    );
    let info = DisplayTargetInfo {
        display_id: monitor.id().unwrap_or(selected_idx as u32),
        name: raw_name,
        x: phys_x,
        y: phys_y,
        width_px: captured_w,
        height_px: captured_h,
        scale_factor,
        is_default: monitor.is_primary().unwrap_or(selected_idx == 0),
    };
    let frame = RgbaFrame::new(captured_w, captured_h, img.into_raw())?;
    Ok((info, frame))
}

/// Captures an arbitrary rectangular region on a monitor safely via bounds-clamped capture.
/// On Windows uses direct region BitBlt (`Monitor::capture_region`) so capturing a small region
/// on a 2K/4K display avoids grabbing and cropping the entire monitor every frame.
pub fn capture_display_region(
    display_id: Option<u32>,
    region: RectArea,
) -> PlatformResult<RgbaFrame> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(monitors) = Monitor::all() {
            if !monitors.is_empty() {
                let resolved_id = display_id.or_else(|| {
                    let infos: Vec<DisplayTargetInfo> = monitors
                        .iter()
                        .enumerate()
                        .map(|(idx, m)| DisplayTargetInfo {
                            display_id: m.id().unwrap_or(idx as u32),
                            name: String::new(),
                            x: m.x().unwrap_or(0),
                            y: m.y().unwrap_or(0),
                            width_px: m.width().unwrap_or(1920),
                            height_px: m.height().unwrap_or(1080),
                            scale_factor: f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5),
                            is_default: m.is_primary().unwrap_or(idx == 0),
                        })
                        .collect();
                    select_display_for_cursor(&infos, crate::get_cursor_position_physical())
                });
                let selected_idx = if let Some(target_id) = resolved_id {
                    monitors
                        .iter()
                        .enumerate()
                        .position(|(idx, m)| m.id().unwrap_or(idx as u32) == target_id)
                        .unwrap_or(0)
                } else {
                    monitors
                        .iter()
                        .position(|m| m.is_primary().unwrap_or(false))
                        .unwrap_or(0)
                };
                let mon = &monitors[selected_idx];
                if let (Ok(mw), Ok(mh)) = (mon.width(), mon.height()) {
                    if mw > 0 && mh > 0 {
                        let start_x = region.x.clamp(0, mw.saturating_sub(1) as i32) as u32;
                        let start_y = region.y.clamp(0, mh.saturating_sub(1) as i32) as u32;
                        let crop_w = region.width.clamp(1, mw.saturating_sub(start_x).max(1));
                        let crop_h = region.height.clamp(1, mh.saturating_sub(start_y).max(1));
                        if let Ok(img) = mon.capture_region(start_x, start_y, crop_w, crop_h) {
                            if let Ok(frame) =
                                RgbaFrame::new(img.width(), img.height(), img.into_raw())
                            {
                                return Ok(frame);
                            }
                        }
                    }
                }
            }
        }
    }
    let (_, full) = capture_display(display_id)?;
    crop_rgba(&full, region)
}

/// Enumerates visible, non-minimized top-level OS windows for instant window boundary snapping.
pub fn list_visible_window_rects(
    display_origin_x: i32,
    display_origin_y: i32,
    display_width: u32,
    display_height: u32,
    display_scale_factor: f64,
) -> Vec<WindowSnapRect> {
    let windows = match Window::all() {
        Ok(list) => list,
        Err(_) => return Vec::new(),
    };

    let is_macos = cfg!(target_os = "macos");
    let mut rects = Vec::new();

    for (idx, win) in windows.iter().enumerate() {
        if win.is_minimized().unwrap_or(false) {
            continue;
        }
        let width = win.width().unwrap_or(0);
        let height = win.height().unwrap_or(0);
        let wx = win.x().unwrap_or(0);
        let wy = win.y().unwrap_or(0);

        let Some(rect) = project_window_rect_to_display(
            wx,
            wy,
            width,
            height,
            display_origin_x,
            display_origin_y,
            display_width,
            display_height,
            display_scale_factor,
            is_macos,
        ) else {
            continue;
        };

        let title = win.title().unwrap_or_default();
        let app_name = win.app_name().unwrap_or_default();
        let lower_app = app_name.to_lowercase();
        if is_pinshot_internal_chrome_title(&title) {
            continue;
        }
        if lower_app == "window server" || (title.is_empty() && lower_app.is_empty()) {
            continue;
        }

        rects.push(WindowSnapRect {
            window_id: win.id().unwrap_or(idx as u32),
            title,
            app_name,
            rect,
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

/// Lists all visible, non-minimized external application windows eligible for exclusive
/// window recording (filtering out tiny system helpers and PinShot's own floating HUD windows).
pub fn list_recordable_windows() -> Vec<RecordableWindowInfo> {
    let Ok(windows) = Window::all() else {
        return Vec::new();
    };
    let displays = list_displays().unwrap_or_default();
    let default_disp_id = displays
        .iter()
        .find(|d| d.is_default)
        .or_else(|| displays.first())
        .map(|d| d.display_id)
        .unwrap_or(0);
    let is_macos = cfg!(target_os = "macos");

    let mut out = Vec::new();
    for win in windows {
        if win.is_minimized().unwrap_or(false) {
            continue;
        }
        let Ok(win_id) = win.id() else {
            continue;
        };
        let raw_w = win.width().unwrap_or(0);
        let raw_h = win.height().unwrap_or(0);
        if raw_w < 120 || raw_h < 80 {
            continue;
        }
        let raw_x = win.x().unwrap_or(0);
        let raw_y = win.y().unwrap_or(0);
        let title = win.title().unwrap_or_default().trim().to_string();
        let app_name = win.app_name().unwrap_or_default().trim().to_string();
        if title.is_empty() && app_name.is_empty() {
            continue;
        }
        let lower_app = app_name.to_lowercase();
        let lower_title = title.to_lowercase();
        if is_pinshot_internal_chrome_title(&title)
            || lower_app == "window server"
            || lower_title == "program manager"
            || lower_title == "windows input experience"
        {
            continue;
        }

        // Find matching display & scale macOS logical window bounds to physical pixels
        let mut display_id = default_disp_id;
        let mut scale = 1.0_f64;
        for d in &displays {
            let s = if is_macos && d.scale_factor.is_finite() && d.scale_factor > 0.0 {
                d.scale_factor
            } else {
                1.0
            };
            let px_cx = ((f64::from(raw_x) + f64::from(raw_w) * 0.5) * s).round() as i32;
            let px_cy = ((f64::from(raw_y) + f64::from(raw_h) * 0.5) * s).round() as i32;
            if px_cx >= d.x
                && px_cx < d.x.saturating_add(d.width_px as i32)
                && px_cy >= d.y
                && px_cy < d.y.saturating_add(d.height_px as i32)
            {
                display_id = d.display_id;
                scale = s;
                break;
            }
        }
        let phys_x = (f64::from(raw_x) * scale).round() as i32;
        let phys_y = (f64::from(raw_y) * scale).round() as i32;
        let phys_w = ((f64::from(raw_w) * scale).round() as u32).max(16);
        let phys_h = ((f64::from(raw_h) * scale).round() as u32).max(16);

        out.push(RecordableWindowInfo {
            window_id: win_id,
            title: if title.is_empty() {
                app_name.clone()
            } else {
                title
            },
            app_name,
            x: phys_x,
            y: phys_y,
            width: phys_w,
            height: phys_h,
            display_id,
        });
        if out.len() >= 40 {
            break;
        }
    }
    out
}

/// Returns the live physical desktop bounds `(x, y, width, height)` of a specific OS window.
pub fn get_window_bounds_by_id(window_id: u32) -> Option<(i32, i32, u32, u32)> {
    let windows = Window::all().ok()?;
    let win = windows.into_iter().find(|w| w.id().ok() == Some(window_id))?;
    let raw_w = win.width().ok()?;
    let raw_h = win.height().ok()?;
    if raw_w < 16 || raw_h < 16 {
        return None;
    }
    let raw_x = win.x().unwrap_or(0);
    let raw_y = win.y().unwrap_or(0);
    let scale = if cfg!(target_os = "macos") {
        list_displays()
            .ok()
            .and_then(|displays| {
                displays.into_iter().find_map(|d| {
                    let s = if d.scale_factor.is_finite() && d.scale_factor > 0.0 {
                        d.scale_factor
                    } else {
                        1.0
                    };
                    let cx = ((f64::from(raw_x) + f64::from(raw_w) * 0.5) * s).round() as i32;
                    let cy = ((f64::from(raw_y) + f64::from(raw_h) * 0.5) * s).round() as i32;
                    if cx >= d.x
                        && cx < d.x.saturating_add(d.width_px as i32)
                        && cy >= d.y
                        && cy < d.y.saturating_add(d.height_px as i32)
                    {
                        Some(s)
                    } else {
                        None
                    }
                })
            })
            .unwrap_or(1.0)
    } else {
        1.0
    };
    Some((
        (f64::from(raw_x) * scale).round() as i32,
        (f64::from(raw_y) * scale).round() as i32,
        ((f64::from(raw_w) * scale).round() as u32).max(16),
        ((f64::from(raw_h) * scale).round() as u32).max(16),
    ))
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

/// Encodes an `RgbaFrame` into PNG (fast Sub-filtered), JPEG (configurable quality), or WebP bytes.
pub fn encode_rgba_image(
    frame: &RgbaFrame,
    format: ImageExportFormat,
    jpeg_quality: u8,
) -> PlatformResult<Vec<u8>> {
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Image("invalid RGBA dimensions for encode".to_string()));
    }

    match format {
        ImageExportFormat::Png => {
            let mut out = Vec::with_capacity((frame.rgba.len() / 4).max(1024));
            let encoder =
                PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
            encoder
                .write_image(
                    &frame.rgba,
                    frame.width,
                    frame.height,
                    ExtendedColorType::Rgba8,
                )
                .map_err(|e| PlatformError::Image(format!("PNG encode failed: {e}")))?;
            Ok(out)
        }
        ImageExportFormat::Jpeg => {
            let rgba_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .ok_or_else(|| PlatformError::Image("invalid RGBA dimensions for encode".to_string()))?;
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
            let rgba_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .ok_or_else(|| PlatformError::Image("invalid RGBA dimensions for encode".to_string()))?;
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut out, ImageFormat::WebP)
                .map_err(|e| PlatformError::Image(format!("WebP encode failed: {e}")))?;
            Ok(out.into_inner())
        }
    }
}

/// Ultra-fast PNG encoder (`CompressionType::Fast` + `FilterType::NoFilter`) for internal
/// `pinshot://` frame streaming, history thumbnails, and companion clipboard `"PNG"` format.
pub fn encode_rgba_png_fast(frame: &RgbaFrame) -> PlatformResult<Vec<u8>> {
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Image("invalid RGBA dimensions for fast PNG".to_string()));
    }
    let mut out = Vec::with_capacity((frame.rgba.len() / 3).max(1024));
    let encoder =
        PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::NoFilter);
    encoder
        .write_image(
            &frame.rgba,
            frame.width,
            frame.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| PlatformError::Image(format!("fast PNG encode failed: {e}")))?;
    Ok(out)
}

/// Builds a standards-compliant Win32 `CF_DIB` buffer (40-byte `BITMAPINFOHEADER` with positive
/// bottom-up `biHeight`, 32-bit `BI_RGB`, BGRA rows composited onto white when `a < 255`) for
/// universal paste compatibility across WeChat, QQ, Office, Paint, and Chromium on Windows.
pub fn build_win32_cf_dib_bytes(frame: &RgbaFrame) -> PlatformResult<Vec<u8>> {
    let width_i32 = i32::try_from(frame.width)
        .map_err(|_| PlatformError::Image("CF_DIB width exceeds i32::MAX".to_string()))?;
    let height_i32 = i32::try_from(frame.height)
        .map_err(|_| PlatformError::Image("CF_DIB height exceeds i32::MAX".to_string()))?;
    if width_i32 <= 0 || height_i32 <= 0 {
        return Err(PlatformError::Image("CF_DIB frame dimensions must be positive".to_string()));
    }
    let pixel_bytes = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| PlatformError::Image("CF_DIB pixel buffer size overflow".to_string()))?;
    if frame.rgba.len() < pixel_bytes {
        return Err(PlatformError::Image("CF_DIB source RGBA buffer too short".to_string()));
    }
    let image_size_u32 = u32::try_from(pixel_bytes)
        .map_err(|_| PlatformError::Image("CF_DIB biSizeImage exceeds u32::MAX".to_string()))?;

    let mut out = Vec::with_capacity(40 + pixel_bytes);
    // 40-byte BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&width_i32.to_le_bytes()); // biWidth
    out.extend_from_slice(&height_i32.to_le_bytes()); // biHeight (>0: bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&image_size_u32.to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_stride = (frame.width as usize) * 4;
    for y in (0..(frame.height as usize)).rev() {
        let row_start = y * row_stride;
        let row = &frame.rgba[row_start..row_start + row_stride];
        for px in row.as_chunks::<4>().0 {
            let r = px[0];
            let g = px[1];
            let b = px[2];
            let a = px[3];
            if a == 255 {
                out.extend_from_slice(&[b, g, r, 255]);
            } else {
                let alpha = u16::from(a);
                let inv = 255 - alpha;
                let comp_r = ((u16::from(r) * alpha + 255 * inv + 127) / 255) as u8;
                let comp_g = ((u16::from(g) * alpha + 255 * inv + 127) / 255) as u8;
                let comp_b = ((u16::from(b) * alpha + 255 * inv + 127) / 255) as u8;
                out.extend_from_slice(&[comp_b, comp_g, comp_r, 255]);
            }
        }
    }

    Ok(out)
}

/// Maximum working edge for giant photos (e.g. 50MP+ DSLR/iPhone ProRAW) to stay responsive.
pub const MAX_PHOTO_DECODE_DIMENSION: u32 = 8192;

/// All common photo & image extensions recognized by PinShot Desktop (file picker, drag-and-drop,
/// OS "Open With" associations, and folder sibling photo browsing).
pub const SUPPORTED_PHOTO_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico", "cur",
    "heic", "heif", "hif", "avif", "svg", "svgz", "tga", "pnm", "ppm", "pgm", "pbm", "pam", "qoi",
    "dds", "hdr", "ff", "psd", "dng", "cr2", "cr3", "nef", "nrw", "arw", "raf", "orf", "rw2",
    "pef", "srw", "jxr", "wdp", "hdp", "jp2", "j2k", "exr", "icns", "dxf", "dwg", "eps", "ai",
];

/// Formats best decoded first via OS-native imaging codecs (Windows WIC / macOS ImageIO).
pub fn prefers_native_os_decoder(bytes: &[u8], ext_hint: Option<&str>) -> bool {
    if let Some(ext) = ext_hint {
        let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "heic"
                | "heif"
                | "hif"
                | "avif"
                | "psd"
                | "dng"
                | "cr2"
                | "cr3"
                | "nef"
                | "nrw"
                | "arw"
                | "raf"
                | "orf"
                | "rw2"
                | "pef"
                | "srw"
                | "jxr"
                | "wdp"
                | "hdp"
                | "jp2"
                | "j2k"
                | "exr"
                | "icns"
        ) {
            return true;
        }
    }
    // Check ISO-BMFF `ftyp` box for HEIC / HEIF / AVIF even if extension was renamed (e.g. `.jpg`)
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if matches!(
            brand,
            b"heic"
                | b"heix"
                | b"hevc"
                | b"hevx"
                | b"heim"
                | b"heis"
                | b"mif1"
                | b"msf1"
                | b"avif"
                | b"avis"
        ) {
            return true;
        }
    }
    // Adobe Photoshop PSD magic (`8BPS`) or OpenEXR magic
    bytes.starts_with(b"8BPS") || bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01])
}

pub fn is_supported_photo_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_PHOTO_EXTENSIONS.iter().any(|&item| item == lower)
}

pub fn is_svg_photo_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

pub fn is_overwritable_photo_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(PhotoExportFormat::from_extension)
        .is_some_and(|fmt| fmt != PhotoExportFormat::Pdf)
}

pub fn detect_photo_format_label(bytes: &[u8], path: Option<&Path>) -> String {
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if matches!(brand, b"avif" | b"avis") {
            return "AVIF".to_string();
        }
        if matches!(
            brand,
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1"
        ) {
            return "HEIC".to_string();
        }
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return "PNG".to_string();
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "JPEG".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "WebP".to_string();
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return "GIF".to_string();
    }
    if bytes.starts_with(b"BM") {
        return "BMP".to_string();
    }
    if bytes.starts_with(b"8BPS") {
        return "PSD".to_string();
    }
    if bytes.starts_with(b"qoif") {
        return "QOI".to_string();
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return "ICO".to_string();
    }
    if bytes.len() >= 6
        && matches!(
            &bytes[0..6],
            b"AC1012"
                | b"AC1014"
                | b"AC1015"
                | b"AC1018"
                | b"AC1021"
                | b"AC1024"
                | b"AC1027"
                | b"AC1032"
        )
    {
        return "DWG".to_string();
    }
    if let Some(ext) = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .filter(|s| !s.is_empty())
    {
        return ext.to_ascii_uppercase();
    }
    if bytes.starts_with(b"II\x2A\x00") || bytes.starts_with(b"MM\x00\x2A") {
        return "TIFF".to_string();
    }
    "IMAGE".to_string()
}

/// Helper converting a `std::time::SystemTime` to epoch milliseconds safely.
pub fn system_time_to_epoch_ms(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|st| st.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Enumerates all supported photo files inside a directory using human natural sorting.
pub fn list_folder_photo_entries(folder: &Path) -> Vec<PhotoSiblingEntry> {
    let Ok(read_dir) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<(String, PathBuf, String, u64, u64)> = Vec::new();
    for entry in read_dir.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_file() {
            continue;
        }
        let p = entry.path();
        if !is_supported_photo_path(&p) {
            continue;
        }
        let fname = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if fname.is_empty() || fname.starts_with('.') {
            continue;
        }
        let fmt = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_uppercase())
            .unwrap_or_else(|| "IMG".to_string());
        let meta = entry.metadata().ok();
        let file_size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_ms = meta
            .as_ref()
            .map(|m| system_time_to_epoch_ms(m.modified()))
            .unwrap_or(0);
        entries.push((fname, p, fmt, file_size, modified_ms));
        if entries.len() >= 1000 {
            break;
        }
    }
    entries.sort_by(|a, b| crate::photo_exif::natural_cmp_str(&a.0, &b.0));

    entries
        .into_iter()
        .map(|(file_name, p, format_label, file_size_bytes, modified_at_ms)| PhotoSiblingEntry {
            path: p.to_string_lossy().into_owned(),
            file_name,
            format_label,
            file_size_bytes,
            modified_at_ms,
            thumb_token: String::new(),
        })
        .collect()
}

/// Enumerates sibling photos in the same directory as `path` for Prev/Next filmstrip browsing.
pub fn list_sibling_photo_entries(path: &Path) -> (Vec<PhotoSiblingEntry>, i32) {
    let Some(parent) = path.parent() else {
        return (Vec::new(), -1);
    };
    let out = list_folder_photo_entries(parent);
    let target_canon = fs::canonicalize(path).ok();
    let target_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_lowercase());
    let mut current_idx = -1_i32;
    for (idx, item) in out.iter().enumerate() {
        let matched = target_canon
            .as_ref()
            .and_then(|tc| fs::canonicalize(Path::new(&item.path)).ok().map(|pc| pc == *tc))
            .unwrap_or_else(|| target_name.as_deref() == Some(item.file_name.to_lowercase().as_str()));
        if matched {
            current_idx = idx as i32;
            break;
        }
    }
    (out, current_idx)
}

/// Parses TIFF IFD0 tag `0x0112` (Orientation, values `1..=8`) from a raw TIFF payload.
fn parse_tiff_exif_orientation(tiff: &[u8]) -> Option<u8> {
    if tiff.len() < 8 {
        return None;
    }
    let little_endian = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let slice: [u8; 2] = tiff.get(off..off + 2)?.try_into().ok()?;
        Some(if little_endian {
            u16::from_le_bytes(slice)
        } else {
            u16::from_be_bytes(slice)
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let slice: [u8; 4] = tiff.get(off..off + 4)?.try_into().ok()?;
        Some(if little_endian {
            u32::from_le_bytes(slice)
        } else {
            u32::from_be_bytes(slice)
        })
    };
    if read_u16(2)? != 42 {
        return None;
    }
    let ifd0_off = read_u32(4)? as usize;
    let entry_count = read_u16(ifd0_off)? as usize;
    let max_entries = entry_count.min(256);
    for i in 0..max_entries {
        let entry_off = ifd0_off.checked_add(2)?.checked_add(i.checked_mul(12)?)?;
        if entry_off + 12 > tiff.len() {
            break;
        }
        let tag = read_u16(entry_off)?;
        if tag == 0x0112 {
            let val = read_u16(entry_off + 8)?;
            if (1..=8).contains(&val) {
                return Some(val as u8);
            }
            return None;
        }
    }
    None
}

/// Reads the EXIF orientation tag (`1..=8`, defaulting to `1`) from JPEG APP1, TIFF, or WebP EXIF chunks.
pub fn read_exif_orientation(bytes: &[u8]) -> u8 {
    // Direct TIFF / DNG
    if bytes.starts_with(b"II\x2A\x00") || bytes.starts_with(b"MM\x00\x2A") {
        return parse_tiff_exif_orientation(bytes).unwrap_or(1);
    }
    // JPEG APP1 (`FF E1`)
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 4 <= bytes.len() {
            if bytes[i] != 0xFF {
                break;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            if marker == 0xE1 && seg_len >= 16 && bytes.get(i + 2..i + 8) == Some(b"Exif\0\0") {
                if let Some(ori) = parse_tiff_exif_orientation(&bytes[i + 8..i + seg_len]) {
                    return ori;
                }
            }
            i += seg_len;
        }
    }
    // WebP RIFF `EXIF` chunk
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut i = 12usize;
        while i + 8 <= bytes.len() {
            let chunk_id = &bytes[i..i + 4];
            let chunk_len =
                u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]])
                    as usize;
            let data_start = i + 8;
            let Some(data_end) = data_start.checked_add(chunk_len) else {
                break;
            };
            if data_end > bytes.len() {
                break;
            }
            if chunk_id == b"EXIF" {
                let payload = &bytes[data_start..data_end];
                let tiff_slice = payload.strip_prefix(b"Exif\0\0").unwrap_or(payload);
                if let Some(ori) = parse_tiff_exif_orientation(tiff_slice) {
                    return ori;
                }
            }
            i = data_end + (chunk_len & 1);
        }
    }
    1
}

/// Applies an EXIF orientation (`1..=8`) to an `RgbaFrame` so portrait phone photos display upright.
pub fn apply_exif_orientation(frame: RgbaFrame, orientation: u8) -> RgbaFrame {
    if orientation <= 1 || orientation > 8 || frame.width == 0 || frame.height == 0 {
        return frame;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let (dst_w, dst_h) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; dst_w * dst_h * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                8 => (y, w - 1 - x),
                _ => (x, y),
            };
            let src_off = (y * w + x) * 4;
            let dst_off = (ny * dst_w + nx) * 4;
            out[dst_off..dst_off + 4].copy_from_slice(&frame.rgba[src_off..src_off + 4]);
        }
    }
    RgbaFrame {
        width: dst_w as u32,
        height: dst_h as u32,
        rgba: out,
    }
}

/// Decoded photo bundle returned by `decode_photo_file_universal` / `decode_photo_bytes_universal`.
#[derive(Debug, Clone)]
pub struct DecodedPhotoFrame {
    pub frame: RgbaFrame,
    pub original_width: u32,
    pub original_height: u32,
    pub format_label: String,
    pub exif_orientation: u8,
}

/// Pure-Rust decoder covering PNG, JPEG, WebP, BMP, GIF, TIFF, ICO, TGA, PNM, QOI, DDS, HDR, FF
/// with automatic EXIF orientation correction and optional giant-image downscaling.
pub fn decode_image_bytes_pure_rust(
    bytes: &[u8],
    ext_hint: Option<&str>,
    max_dim: u32,
) -> PlatformResult<DecodedPhotoFrame> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| PlatformError::Image(format!("built-in image decode failed: {e}")))?;
    let rgba = img.to_rgba8();
    let base = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())?;
    let orientation = read_exif_orientation(bytes);
    let oriented = apply_exif_orientation(base, orientation);
    let orig_w = oriented.width;
    let orig_h = oriented.height;
    let safe_max = max_dim.max(256);
    let frame = if orig_w > safe_max || orig_h > safe_max {
        let scale = f64::from(safe_max) / f64::from(orig_w.max(orig_h));
        let tw = ((f64::from(orig_w) * scale).round() as u32).max(1);
        let th = ((f64::from(orig_h) * scale).round() as u32).max(1);
        resize_rgba_bilinear_platform(&oriented, tw, th)
    } else {
        oriented
    };
    let path_hint = ext_hint.map(|e| PathBuf::from(format!("file.{}", e.trim_start_matches('.'))));
    let format_label = detect_photo_format_label(bytes, path_hint.as_deref());
    Ok(DecodedPhotoFrame {
        frame,
        original_width: orig_w,
        original_height: orig_h,
        format_label,
        exif_orientation: orientation,
    })
}

/// Composites an RGBA frame onto opaque white RGB8 so JPEG/BMP outputs never suffer dark alpha fringes.
fn rgba_to_white_composited_rgb(frame: &RgbaFrame) -> Vec<u8> {
    let px_count = (frame.width as usize).saturating_mul(frame.height as usize);
    let mut rgb = Vec::with_capacity(px_count * 3);
    for px in frame.rgba.as_chunks::<4>().0.iter().take(px_count) {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else {
            let inv = 255 - a;
            rgb.push(((u16::from(px[0]) * a + 255 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[1]) * a + 255 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[2]) * a + 255 * inv + 127) / 255) as u8);
        }
    }
    rgb
}

/// Encodes an `RgbaFrame` into any Photo Editor export format (PNG, JPEG, WebP, BMP, TIFF, ICO, PDF).
pub fn encode_photo_bytes(
    frame: &RgbaFrame,
    format: PhotoExportFormat,
    quality: u8,
) -> PlatformResult<Vec<u8>> {
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Image("invalid photo dimensions for export".to_string()));
    }
    match format {
        PhotoExportFormat::Png => encode_rgba_image(frame, ImageExportFormat::Png, quality),
        PhotoExportFormat::Jpeg => {
            let rgb = rgba_to_white_composited_rgb(frame);
            let mut out = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut out, quality.clamp(50, 100));
            encoder
                .encode(&rgb, frame.width, frame.height, ExtendedColorType::Rgb8)
                .map_err(|e| PlatformError::Image(format!("JPEG encode failed: {e}")))?;
            Ok(out)
        }
        PhotoExportFormat::Webp => encode_rgba_image(frame, ImageExportFormat::Webp, quality),
        PhotoExportFormat::Bmp => {
            let rgb = rgba_to_white_composited_rgb(frame);
            let rgb_img = image::RgbImage::from_raw(frame.width, frame.height, rgb)
                .ok_or_else(|| PlatformError::Image("invalid RGB dimensions for BMP".to_string()))?;
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgb8(rgb_img)
                .write_to(&mut out, ImageFormat::Bmp)
                .map_err(|e| PlatformError::Image(format!("BMP encode failed: {e}")))?;
            Ok(out.into_inner())
        }
        PhotoExportFormat::Tiff => {
            let rgba_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .ok_or_else(|| PlatformError::Image("invalid RGBA dimensions for TIFF".to_string()))?;
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut out, ImageFormat::Tiff)
                .map_err(|e| PlatformError::Image(format!("TIFF encode failed: {e}")))?;
            Ok(out.into_inner())
        }
        PhotoExportFormat::Ico => {
            let icon_frame = if frame.width > 256 || frame.height > 256 {
                let scale = 256.0 / f64::from(frame.width.max(frame.height));
                let tw = ((f64::from(frame.width) * scale).round() as u32).clamp(1, 256);
                let th = ((f64::from(frame.height) * scale).round() as u32).clamp(1, 256);
                resize_rgba_bilinear_platform(frame, tw, th)
            } else {
                frame.clone()
            };
            let rgba_img =
                RgbaImage::from_raw(icon_frame.width, icon_frame.height, icon_frame.rgba)
                    .ok_or_else(|| {
                        PlatformError::Image("invalid RGBA dimensions for ICO".to_string())
                    })?;
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut out, ImageFormat::Ico)
                .map_err(|e| PlatformError::Image(format!("ICO encode failed: {e}")))?;
            Ok(out.into_inner())
        }
        PhotoExportFormat::Pdf => {
            let opts = PdfExportOptions {
                page_size_mode: PdfPageSizeMode::FitImage,
                margin_pt: 0.0,
                jpeg_quality: quality.clamp(60, 98),
            };
            encode_rgba_frames_to_pdf(&[(frame.width, frame.height, frame.rgba.clone())], &opts)
                .map_err(PlatformError::Image)
        }
    }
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

/// Copies an `RgbaFrame` to the OS clipboard via `arboard` with a brief transient-lock retry loop.
pub(crate) fn copy_rgba_to_clipboard_arboard(frame: &RgbaFrame) -> PlatformResult<()> {
    const MAX_ATTEMPTS: usize = 5;
    let mut last_err = String::new();
    for attempt in 0..MAX_ATTEMPTS {
        let res = Clipboard::new().and_then(|mut clipboard| {
            let img_data = ImageData {
                width: frame.width as usize,
                height: frame.height as usize,
                bytes: Cow::Borrowed(&frame.rgba),
            };
            clipboard.set_image(img_data)
        });
        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < MAX_ATTEMPTS {
                    thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    Err(PlatformError::Clipboard(last_err))
}

/// Copies UTF-8 text to the OS clipboard via `arboard` with a brief transient-lock retry loop.
pub(crate) fn copy_text_to_clipboard_arboard(text: &str) -> PlatformResult<()> {
    const MAX_ATTEMPTS: usize = 5;
    let mut last_err = String::new();
    for attempt in 0..MAX_ATTEMPTS {
        let res = Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text.to_string()));
        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < MAX_ATTEMPTS {
                    thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    Err(PlatformError::Clipboard(last_err))
}

/// Copies an `RgbaFrame` directly to the OS clipboard (native Win32 `CF_DIB` + `"PNG"` with
/// 15× retry on Windows; retried `arboard` on macOS/Linux).
pub fn copy_rgba_to_clipboard(frame: &RgbaFrame) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        crate::windows::copy_rgba_to_clipboard(frame)
    }
    #[cfg(not(target_os = "windows"))]
    {
        copy_rgba_to_clipboard_arboard(frame)
    }
}

/// Copies UTF-8 text to the OS clipboard (native Win32 `CF_UNICODETEXT` with 15× retry on
/// Windows; retried `arboard` on macOS/Linux).
pub fn copy_text_to_clipboard(text: &str) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        crate::windows::copy_text_to_clipboard(text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        copy_text_to_clipboard_arboard(text)
    }
}

/// Reads an image (preferred) or plain text from the OS clipboard, retrying transient lock contention.
pub fn read_clipboard_payload() -> PlatformResult<ClipboardPayload> {
    const MAX_ATTEMPTS: usize = 6;
    let mut last_err = String::new();
    for attempt in 0..MAX_ATTEMPTS {
        let mut clipboard = match Clipboard::new() {
            Ok(cb) => cb,
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < MAX_ATTEMPTS {
                    thread::sleep(Duration::from_millis(15));
                }
                continue;
            }
        };

        let mut occupied = false;
        match clipboard.get_image() {
            Ok(img) if img.width > 0 && img.height > 0 => {
                let frame = RgbaFrame::new(
                    img.width as u32,
                    img.height as u32,
                    img.bytes.into_owned(),
                )?;
                return Ok(ClipboardPayload::Image(frame));
            }
            Err(ArboardError::ClipboardOccupied) => {
                occupied = true;
            }
            _ => {}
        }

        match clipboard.get_text() {
            Ok(text) if !text.trim().is_empty() => {
                return Ok(ClipboardPayload::Text(text));
            }
            Err(ArboardError::ClipboardOccupied) => {
                occupied = true;
            }
            _ => {}
        }

        if occupied {
            last_err = "clipboard temporarily occupied by another application".to_string();
            if attempt + 1 < MAX_ATTEMPTS {
                thread::sleep(Duration::from_millis(15));
            }
            continue;
        }
        return Ok(ClipboardPayload::Empty);
    }
    Err(PlatformError::Clipboard(last_err))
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

/// Saves raw bytes into a caller-specified directory (creating it if needed) with unique naming.
/// Falls back to `<Download>/PinShot` only when `dir` is empty.
pub fn save_bytes_to_dir(dir: &Path, bytes: &[u8], file_name: &str) -> PlatformResult<PathBuf> {
    if dir.as_os_str().is_empty() {
        return save_bytes_to_download_dir(bytes, file_name);
    }
    fs::create_dir_all(dir)
        .map_err(|e| PlatformError::Storage(format!("mkdir '{}' failed: {e}", dir.display())))?;
    let target = resolve_unique_file_path(dir, file_name);
    fs::write(&target, bytes)
        .map_err(|e| PlatformError::Storage(format!("write '{}' failed: {e}", target.display())))?;
    Ok(target)
}

/// Saves an `RgbaFrame` into `dir` with the given base name and image format.
pub fn save_rgba_to_dir(
    dir: &Path,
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
    save_bytes_to_dir(dir, &bytes, &file_name)
}

/// Copies an existing file into `dir` with collision-free naming.
pub fn copy_file_to_dir(dir: &Path, src_path: &Path, file_name: &str) -> PlatformResult<PathBuf> {
    if dir.as_os_str().is_empty() {
        return copy_file_to_download_dir(src_path, file_name);
    }
    fs::create_dir_all(dir)
        .map_err(|e| PlatformError::Storage(format!("mkdir '{}' failed: {e}", dir.display())))?;
    let target = resolve_unique_file_path(dir, file_name);
    fs::copy(src_path, &target)
        .map_err(|e| PlatformError::Storage(format!("copy to '{}' failed: {e}", target.display())))?;
    Ok(target)
}

/// Verifies that `dir` can be created and written to by creating and deleting a temporary probe file.
pub fn probe_directory_writable(dir: &Path) -> Result<(), String> {
    if dir.as_os_str().is_empty() {
        return Err("存储目录路径不能为空".to_string());
    }
    fs::create_dir_all(dir)
        .map_err(|e| format!("无法创建或访问目录 '{}'：{e}", dir.display()))?;
    let probe = dir.join(format!(
        ".pinshot_probe_{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));
    fs::write(&probe, b"pinshot_ok")
        .map_err(|e| format!("目录 '{}' 不可写或网络共享未连通：{e}", dir.display()))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn is_protected_or_build_exe_dir(dir: &Path) -> bool {
    let norm = dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if norm.is_empty() {
        return true;
    }
    norm.contains("/program files/")
        || norm.ends_with("/program files")
        || norm.contains("/program files (x86)/")
        || norm.ends_with("/program files (x86)")
        || norm.contains(":/windows/")
        || norm.ends_with(":/windows")
        || norm == "/applications"
        || norm.starts_with("/applications/")
        || norm == "/system"
        || norm.starts_with("/system/")
        || norm == "/usr"
        || norm.starts_with("/usr/")
        || norm == "/bin"
        || norm.starts_with("/bin/")
        || norm == "/sbin"
        || norm.starts_with("/sbin/")
        || norm == "/opt"
        || norm.starts_with("/opt/")
        || norm == "/snap"
        || norm.starts_with("/snap/")
        || norm.starts_with("/private/var/folders/")
        || norm.contains("/target/debug")
        || norm.contains("/target/release")
        || norm.contains("/.mount_")
}

fn resolve_exe_sibling_parent(exe: &Path) -> Option<PathBuf> {
    let effective_exe = if exe.to_string_lossy().contains("/tmp/.mount_") {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .unwrap_or_else(|| exe.to_path_buf())
    } else {
        exe.to_path_buf()
    };

    let parent1 = effective_exe.parent()?;
    // On macOS, never write inside `<App>.app/Contents/MacOS/` (breaks code signing);
    // resolve the outer folder containing `<App>.app` instead.
    if parent1
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("MacOS"))
    {
        if let Some(parent2) = parent1.parent() {
            if parent2
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("Contents"))
            {
                if let Some(app_bundle) = parent2.parent() {
                    if app_bundle
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case("app"))
                    {
                        return app_bundle.parent().map(Path::to_path_buf);
                    }
                }
            }
        }
    }
    Some(parent1.to_path_buf())
}

/// Resolves the default storage root directory: prefers `<exe_sibling>/PinShot_Data` when the
/// executable resides in a user-writable folder (portable `.exe`, D-drive, user Programs dir),
/// and falls back to `fallback_app_data_dir` when inside read-only OS folders (`Program Files`,
/// `/Applications`, App Translocation, or Cargo build output).
pub fn resolve_default_exe_storage_root(
    exe_path: Option<&Path>,
    fallback_app_data_dir: &Path,
) -> (PathBuf, bool) {
    if let Some(exe) = exe_path {
        if let Some(sibling_dir) = resolve_exe_sibling_parent(exe) {
            if !is_protected_or_build_exe_dir(&sibling_dir) {
                let candidate = sibling_dir.join("PinShot_Data");
                if probe_directory_writable(&candidate).is_ok() {
                    return (candidate, true);
                }
            }
        }
    }
    (fallback_app_data_dir.to_path_buf(), false)
}

/// Auto-detects commonly used local Cloud Sync folders, mounted NAS volumes, the current
/// executable sibling directory, and the OS Downloads directory for one-click storage setup.
pub fn detect_common_storage_targets(
    exe_sibling_root: &Path,
    is_exe_writable: bool,
) -> Vec<DetectedStorageTarget> {
    let mut targets: Vec<DetectedStorageTarget> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let mut push_target = |id: String,
                           label: String,
                           kind: &str,
                           base_path: &Path,
                           recommended_root: &Path,
                           available: bool| {
        let key = recommended_root
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        if key.is_empty() || !seen.insert(key) {
            return;
        }
        targets.push(DetectedStorageTarget {
            id,
            label,
            kind: kind.to_string(),
            base_path: base_path.to_string_lossy().into_owned(),
            recommended_root: recommended_root.to_string_lossy().into_owned(),
            available,
        });
    };

    push_target(
        "exe_sibling".to_string(),
        if is_exe_writable {
            "当前 exe 同级目录（默认）".to_string()
        } else {
            "应用数据目录（默认回退）".to_string()
        },
        "exe_sibling",
        exe_sibling_root.parent().unwrap_or(exe_sibling_root),
        exe_sibling_root,
        true,
    );

    // 1. OneDrive (Windows & macOS)
    for (idx, env_key) in ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
        .iter()
        .enumerate()
    {
        if let Some(val) = std::env::var_os(env_key) {
            let p = PathBuf::from(val);
            if p.is_dir() {
                let label = if *env_key == "OneDriveCommercial" {
                    "OneDrive 企业版"
                } else {
                    "OneDrive 云盘"
                };
                push_target(
                    format!("onedrive_{idx}"),
                    label.to_string(),
                    "cloud_sync",
                    &p,
                    &p.join("PinShot"),
                    true,
                );
            }
        }
    }

    if let Some(home) = dirs::home_dir() {
        let cloud_candidates: &[(&str, &str, &str)] = &[
            ("onedrive_home", "OneDrive 云盘", "OneDrive"),
            ("icloud_win", "iCloud Drive", "iCloudDrive"),
            (
                "icloud_mac",
                "iCloud Drive",
                "Library/Mobile Documents/com~apple~CloudDocs",
            ),
            ("nutstore_en", "坚果云同步盘", "Nutstore Files"),
            ("nutstore_cn", "坚果云同步盘", "坚果云"),
            ("baidu_ws", "百度网盘同步空间", "BaiduNetdiskWorkspace"),
            ("baidu_dl", "百度网盘目录", "BaiduNetdiskDownload"),
            ("aliyun_drive", "阿里云盘目录", "AliyunDrive"),
            ("quark_drive", "夸克网盘目录", "QuarkPan"),
            ("google_drive", "Google Drive", "Google Drive"),
            ("dropbox", "Dropbox", "Dropbox"),
            ("synology_drive", "群晖 Synology Drive", "SynologyDrive"),
        ];
        for (id, label, rel) in cloud_candidates {
            let p = home.join(rel);
            if p.is_dir() {
                push_target(
                    (*id).to_string(),
                    (*label).to_string(),
                    if *id == "synology_drive" {
                        "nas_mount"
                    } else {
                        "cloud_sync"
                    },
                    &p,
                    &p.join("PinShot"),
                    true,
                );
            }
        }

        // macOS CloudStorage mounts (OneDrive, Google Drive, Dropbox, Box, etc.)
        let cloud_storage = home.join("Library/CloudStorage");
        if let Ok(entries) = fs::read_dir(&cloud_storage) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let label = format!("云盘 · {name}");
                    push_target(
                        format!("cloudstorage_{name}"),
                        label,
                        "cloud_sync",
                        &p,
                        &p.join("PinShot"),
                        true,
                    );
                }
            }
        }
    }

    // 2. Mounted NAS / external folders per OS
    #[cfg(target_os = "windows")]
    {
        for letter in b'D'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if !root.is_dir() {
                continue;
            }
            for (sub, label) in [
                ("SynologyDrive", "群晖 Synology Drive"),
                ("NAS", "NAS 共享目录"),
                ("BaiduNetdiskWorkspace", "百度网盘同步空间"),
                ("AliyunDrive", "阿里云盘目录"),
                ("Nutstore Files", "坚果云同步盘"),
            ] {
                let p = root.join(sub);
                if p.is_dir() {
                    let kind = if sub == "SynologyDrive" || sub == "NAS" {
                        "nas_mount"
                    } else {
                        "cloud_sync"
                    };
                    push_target(
                        format!("drive_{}_{sub}", (letter as char).to_ascii_lowercase()),
                        format!("{} ({}:)", label, letter as char),
                        kind,
                        &p,
                        &p.join("PinShot"),
                        true,
                    );
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let lower = name.to_ascii_lowercase();
                if !p.is_dir()
                    || lower.starts_with("macintosh hd")
                    || matches!(lower.as_str(), "recovery" | "preboot" | "vm" | "update")
                {
                    continue;
                }
                push_target(
                    format!("volume_{name}"),
                    format!("外置 / NAS 卷 · {name}"),
                    "nas_mount",
                    &p,
                    &p.join("PinShot"),
                    true,
                );
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        for base in ["/mnt", "/media"] {
            if let Ok(entries) = fs::read_dir(base) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        push_target(
                            format!("mount_{name}"),
                            format!("挂载 / NAS 卷 · {name}"),
                            "nas_mount",
                            &p,
                            &p.join("PinShot"),
                            true,
                        );
                    }
                }
            }
        }
    }

    if let Some(dl) = dirs::download_dir() {
        push_target(
            "downloads".to_string(),
            "系统下载目录 (Downloads/PinShot)".to_string(),
            "system",
            &dl,
            &dl.join("PinShot"),
            true,
        );
    }

    targets
}

fn is_valid_secret_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && !key.contains("..")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

#[cfg(target_os = "windows")]
mod dpapi_fallback {
    use std::ffi::c_void;

    const DPAPI_PREFIX: &str = "DPAPI1:";
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct CryptIntegerBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const CryptIntegerBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const CryptIntegerBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptIntegerBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const CryptIntegerBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const CryptIntegerBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptIntegerBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    fn hex_encode(bytes: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len() * 2);
        for &b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        out
    }

    fn hex_decode(hex: &str) -> Option<Vec<u8>> {
        let bytes = hex.as_bytes();
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let mut out = Vec::with_capacity(bytes.len() / 2);
        let nibble = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            }
        };
        for pair in bytes.as_chunks::<2>().0 {
            out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
        }
        Some(out)
    }

    pub fn protect(plaintext: &str) -> Result<String, String> {
        let mut raw = plaintext.as_bytes().to_vec();
        let cb = u32::try_from(raw.len()).map_err(|_| "secret payload too large".to_string())?;
        let input = CryptIntegerBlob {
            cb_data: cb,
            pb_data: raw.as_mut_ptr(),
        };
        let mut output = CryptIntegerBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("DPAPI CryptProtectData failed".to_string());
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
        let encoded = format!("{DPAPI_PREFIX}{}", hex_encode(slice));
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(encoded)
    }

    pub fn unprotect(stored: &str) -> Option<String> {
        let hex = stored.strip_prefix(DPAPI_PREFIX)?;
        let mut cipher = hex_decode(hex.trim())?;
        let cb = u32::try_from(cipher.len()).ok()?;
        let input = CryptIntegerBlob {
            cb_data: cb,
            pb_data: cipher.as_mut_ptr(),
        };
        let mut output = CryptIntegerBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
        let plain = String::from_utf8(slice.to_vec()).ok();
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        plain
    }

    pub fn is_protected(stored: &str) -> bool {
        stored.starts_with(DPAPI_PREFIX)
    }
}

/// Persists a sensitive secret in the OS Keyring (Credential Manager / macOS Keychain / Secret Service)
/// with an optional fallback file inside the app data directory (Windows DPAPI user-encrypted on
/// Windows, `0o600` on Unix) when running headless or when an OS keyring rejects large credential
/// blobs (e.g., Windows Credential Manager's 2,560-byte limit).
pub fn keyring_set_secret(key: &str, value: &str, fallback_dir: Option<&Path>) -> PlatformResult<()> {
    if !is_valid_secret_key(key) {
        return Err(PlatformError::Storage("invalid secret key name".to_string()));
    }
    let entry_res = keyring::Entry::new(APP_IDENTIFIER, key)
        .and_then(|entry| entry.set_password(value));
    if entry_res.is_ok() {
        // Remove any stale fallback file so keyring remains the single authoritative source.
        if let Some(dir) = fallback_dir {
            let _ = fs::remove_file(dir.join(format!(".ks_{key}")));
        }
        return Ok(());
    }
    if let Some(dir) = fallback_dir {
        fs::create_dir_all(dir)
            .map_err(|e| PlatformError::Storage(format!("fallback dir error: {e}")))?;
        let path = dir.join(format!(".ks_{key}"));
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&path)
                .map_err(|e| PlatformError::Storage(format!("fallback open error: {e}")))?;
            f.write_all(value.as_bytes())
                .map_err(|e| PlatformError::Storage(format!("fallback write error: {e}")))?;
        }
        #[cfg(target_os = "windows")]
        {
            let protected = dpapi_fallback::protect(value)
                .map_err(|e| PlatformError::Storage(format!("fallback protect error: {e}")))?;
            fs::write(&path, protected)
                .map_err(|e| PlatformError::Storage(format!("fallback write error: {e}")))?;
        }
        #[cfg(all(not(unix), not(target_os = "windows")))]
        {
            fs::write(&path, value)
                .map_err(|e| PlatformError::Storage(format!("fallback write error: {e}")))?;
        }
        // Clear any stale OS keyring entry so `keyring_get_secret` cannot shadow the newer file.
        if let Ok(entry) = keyring::Entry::new(APP_IDENTIFIER, key) {
            let _ = entry.delete_credential();
        }
        return Ok(());
    }
    Err(PlatformError::Storage(
        entry_res
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "keyring write failed".to_string()),
    ))
}

/// Reads a persisted secret from OS Keyring (falling back to encrypted app data fallback file if unavailable).
pub fn keyring_get_secret(key: &str, fallback_dir: Option<&Path>) -> Option<String> {
    if !is_valid_secret_key(key) {
        return None;
    }
    if let Ok(entry) = keyring::Entry::new(APP_IDENTIFIER, key) {
        if let Ok(val) = entry.get_password() {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    if let Some(dir) = fallback_dir {
        let path = dir.join(format!(".ks_{key}"));
        if let Ok(raw) = fs::read_to_string(&path) {
            if !raw.is_empty() {
                #[cfg(target_os = "windows")]
                {
                    if dpapi_fallback::is_protected(&raw) {
                        return dpapi_fallback::unprotect(&raw).filter(|s| !s.is_empty());
                    }
                    // Transparently migrate legacy plaintext fallback file to user-scoped DPAPI.
                    if let Ok(protected) = dpapi_fallback::protect(&raw) {
                        let _ = fs::write(&path, protected);
                    }
                    return Some(raw);
                }
                #[cfg(not(target_os = "windows"))]
                {
                    return Some(raw);
                }
            }
        }
    }
    None
}

/// Removes a persisted secret from OS Keyring and optional fallback file.
pub fn keyring_delete_secret(key: &str, fallback_dir: Option<&Path>) {
    if !is_valid_secret_key(key) {
        return;
    }
    if let Ok(entry) = keyring::Entry::new(APP_IDENTIFIER, key) {
        let _ = entry.delete_credential();
    }
    if let Some(dir) = fallback_dir {
        let _ = fs::remove_file(dir.join(format!(".ks_{key}")));
    }
}

/// Hashes a raw OS machine identifier with an OS-salted domain prefix into an irreversible
/// 36-character fingerprint (`hw2-<32 lowercase hex chars>`). Raw machine IDs are never stored
/// or transmitted. Returns `None` for empty, too-short (<6 chars), or dummy all-zero identifiers.
pub fn hash_hardware_fingerprint(os_tag: &str, raw_machine_id: &str) -> Option<String> {
    let normalized = raw_machine_id.trim();
    if normalized.len() < 6 {
        return None;
    }
    let meaningful: String = normalized
        .chars()
        .filter(|c| !matches!(c, '-' | ':' | '_' | ' ' | '{' | '}'))
        .collect();
    if meaningful.len() < 6 || meaningful.chars().all(|c| c == '0') {
        return None;
    }

    let os_clean = os_tag.trim().to_ascii_lowercase();
    let mut hasher = Sha256::new();
    hasher.update(b"pinshot:hw:v2:");
    hasher.update(os_clean.as_bytes());
    hasher.update(b":");
    hasher.update(normalized.to_ascii_lowercase().as_bytes());
    let digest = hasher.finalize();

    let mut hex_out = String::with_capacity(32);
    for byte in &digest[..16] {
        let _ = write!(&mut hex_out, "{byte:02x}");
    }
    Some(format!("hw2-{hex_out}"))
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_macos_ioreg_platform_uuid(output: &str) -> Option<String> {
    for line in output.lines() {
        let Some(key_idx) = line.find("\"IOPlatformUUID\"") else {
            continue;
        };
        let rest = &line[key_idx + "\"IOPlatformUUID\"".len()..];
        let Some((_, rhs)) = rest.split_once('=') else {
            continue;
        };
        let trimmed = rhs.trim();
        let value = if let Some(after_open) = trimmed.strip_prefix('"') {
            after_open.split('"').next().unwrap_or("")
        } else {
            trimmed.trim_matches('"')
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

pub(crate) fn format_device_label(os: &str, arch: &str, raw_host: Option<&str>) -> String {
    let os_label = match os {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let arch_label = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let clean_host: String = raw_host
        .map(|h| {
            h.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(36)
                .collect()
        })
        .unwrap_or_default();
    let clean_host = clean_host.trim();
    if clean_host.is_empty() {
        format!("{os}-{arch}")
    } else {
        format!("{os_label} {arch_label} ({clean_host})")
    }
}

/// Returns a human-friendly local device label such as `Windows x64 (PC-NAME)` or
/// `macOS arm64 (host)` using `COMPUTERNAME` / `HOSTNAME` truncated to 36 chars,
/// falling back safely to `<os>-<arch>` when unavailable.
pub fn describe_local_device_label() -> String {
    let raw_host = std::env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("HOSTNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    format_device_label(
        std::env::consts::OS,
        std::env::consts::ARCH,
        raw_host.as_deref(),
    )
}

/// Returns a deterministic hardware-anchored per-device identifier (`hw2-<32hex>`), caching it
/// best-effort under `"device_id"` in OS Keyring / fallback. Falls back to a persisted random
/// `ps-<uuid>` only when the OS hardware identifier cannot be read (e.g., restricted containers).
pub fn get_or_create_device_id(app_data_dir: Option<&Path>) -> String {
    const HW_DEVICE_CACHE_KEY: &str = "device_id";
    const FALLBACK_DEVICE_ID_KEY: &str = "device_anchor_id_v1";

    if let Some(hw_id) = crate::compute_hardware_device_id() {
        if keyring_get_secret(HW_DEVICE_CACHE_KEY, app_data_dir).as_deref() != Some(hw_id.as_str())
        {
            let _ = keyring_set_secret(HW_DEVICE_CACHE_KEY, &hw_id, app_data_dir);
        }
        return hw_id;
    }

    if let Some(existing) = keyring_get_secret(FALLBACK_DEVICE_ID_KEY, app_data_dir) {
        return existing;
    }
    let generated = format!("ps-{}", uuid::Uuid::new_v4());
    let _ = keyring_set_secret(FALLBACK_DEVICE_ID_KEY, &generated, app_data_dir);
    generated
}

/// Projects a display-local `RectArea` into global physical desktop coordinates `(left, top, right, bottom)`.
pub fn compute_global_region_bounds(
    display_origin_x: i32,
    display_origin_y: i32,
    region: RectArea,
) -> (i32, i32, i32, i32) {
    let left = display_origin_x.saturating_add(region.x);
    let top = display_origin_y.saturating_add(region.y);
    let width_i32 = i32::try_from(region.width).unwrap_or(i32::MAX);
    let height_i32 = i32::try_from(region.height).unwrap_or(i32::MAX);
    let right = left.saturating_add(width_i32);
    let bottom = top.saturating_add(height_i32);
    (left, top, right, bottom)
}

/// Computes the interior center `(cx, cy)` of a display-local `RectArea` in global physical coordinates.
pub fn compute_global_region_center(
    display_origin_x: i32,
    display_origin_y: i32,
    region: RectArea,
) -> (i32, i32) {
    let (left, top, right, bottom) =
        compute_global_region_bounds(display_origin_x, display_origin_y, region);
    let half_w = i32::try_from(region.width / 2).unwrap_or(i32::MAX / 2);
    let half_h = i32::try_from(region.height / 2).unwrap_or(i32::MAX / 2);
    let cx = left.saturating_add(half_w).min(right.saturating_sub(1).max(left));
    let cy = top.saturating_add(half_h).min(bottom.saturating_sub(1).max(top));
    (cx, cy)
}

/// Returns `true` when global physical cursor coordinates `(cx, cy)` fall within the half-open
/// global bounds `(left, top, right, bottom)`.
pub fn is_cursor_inside_global_rect(
    cursor_xy: (i32, i32),
    bounds: (i32, i32, i32, i32),
) -> bool {
    let (cx, cy) = cursor_xy;
    let (left, top, right, bottom) = bounds;
    cx >= left && cx < right && cy >= top && cy < bottom
}

/// Moves the OS mouse pointer to global physical coordinates `(x, y)` (converting into logical
/// points on macOS Retina displays using `scale_factor`).
pub fn move_cursor_physical(x: i32, y: i32, scale_factor: f64) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        let _ = scale_factor;
        crate::windows::move_cursor_physical(x, y)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let (target_x, target_y) = {
            #[cfg(target_os = "macos")]
            {
                let scale = scale_factor.max(0.5);
                (
                    (f64::from(x) / scale).round() as i32,
                    (f64::from(y) / scale).round() as i32,
                )
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = scale_factor;
                (x, y)
            }
        };
        let mut enigo = Enigo::new(&EnigoSettings::default())
            .map_err(|e| PlatformError::Input(format!("failed to initialize Enigo: {e}")))?;
        enigo
            .move_mouse(target_x, target_y, enigo::Coordinate::Abs)
            .map_err(|e| PlatformError::Input(format!("mouse move failed: {e}")))
    }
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

/// Renders a crisp multi-line text card RGBA image for clipboard text pinning (with built-in 5×7 bitmap glyphs).
pub fn render_text_card_rgba(text: &str) -> RgbaFrame {
    const WIDTH: u32 = 520;
    const HEADER_H: u32 = 38;
    const PAD_X: u32 = 18;
    const PAD_Y: u32 = 16;
    const SCALE: u32 = 2;
    const CELL_W: u32 = 6 * SCALE; // 12px per ASCII char
    const LINE_H: u32 = 10 * SCALE + 4; // 24px per line
    const MAX_LINES: usize = 18;

    let max_cols = ((WIDTH - PAD_X * 2) / CELL_W).max(16) as usize;
    let mut wrapped_lines: Vec<String> = Vec::new();
    for raw_line in text.lines() {
        if raw_line.is_empty() {
            wrapped_lines.push(String::new());
            if wrapped_lines.len() >= MAX_LINES {
                break;
            }
            continue;
        }
        let mut current = String::new();
        let mut col_w = 0usize;
        for ch in raw_line.chars() {
            let ch_cols = if ch.is_ascii() { 1 } else { 2 };
            if col_w + ch_cols > max_cols && !current.is_empty() {
                wrapped_lines.push(std::mem::take(&mut current));
                col_w = 0;
                if wrapped_lines.len() >= MAX_LINES {
                    break;
                }
            }
            current.push(ch);
            col_w += ch_cols;
        }
        if !current.is_empty() && wrapped_lines.len() < MAX_LINES {
            wrapped_lines.push(current);
        }
        if wrapped_lines.len() >= MAX_LINES {
            break;
        }
    }
    if wrapped_lines.is_empty() {
        wrapped_lines.push("(Empty Text)".to_string());
    }

    let line_count = wrapped_lines.len().clamp(1, MAX_LINES) as u32;
    let height: u32 = (HEADER_H + PAD_Y * 2 + line_count * LINE_H).clamp(140, 560);
    let mut rgba = vec![0u8; (WIDTH as usize) * (height as usize) * 4];

    for y in 0..height {
        for x in 0..WIDTH {
            let idx = ((y as usize) * (WIDTH as usize) + (x as usize)) * 4;
            let is_border = x < 2 || y < 2 || x + 2 >= WIDTH || y + 2 >= height;
            let is_header = y < HEADER_H;
            let is_divider = y == HEADER_H;
            if is_border {
                rgba[idx..idx + 4].copy_from_slice(&[59, 130, 246, 255]);
            } else if is_header {
                rgba[idx..idx + 4].copy_from_slice(&[15, 23, 42, 255]);
            } else if is_divider {
                rgba[idx..idx + 4].copy_from_slice(&[203, 213, 225, 255]);
            } else {
                rgba[idx..idx + 4].copy_from_slice(&[248, 250, 252, 255]);
            }
        }
    }

    // Accent dot + crisp header title
    draw_filled_rect_rgba(&mut rgba, WIDTH, height, 14, 14, 10, 10, [56, 189, 248, 255]);
    draw_bitmap_text_line(
        &mut rgba,
        WIDTH,
        height,
        32,
        12,
        2,
        "PINSHOT NOTE",
        [241, 245, 249, 255],
    );

    // Body text lines
    for (idx, line) in wrapped_lines.iter().enumerate() {
        let baseline_y = HEADER_H + PAD_Y + (idx as u32) * LINE_H;
        if baseline_y + 7 * SCALE >= height - 4 {
            break;
        }
        draw_bitmap_text_line(
            &mut rgba,
            WIDTH,
            height,
            PAD_X,
            baseline_y,
            SCALE,
            line,
            [15, 23, 42, 255],
        );
    }

    RgbaFrame {
        width: WIDTH,
        height,
        rgba,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_filled_rect_rgba(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    color: [u8; 4],
) {
    let x1 = x0.saturating_add(w).min(canvas_w);
    let y1 = y0.saturating_add(h).min(canvas_h);
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y as usize) * (canvas_w as usize) + (x as usize)) * 4;
            if idx + 3 < rgba.len() {
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_bitmap_text_line(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    start_x: u32,
    start_y: u32,
    scale: u32,
    line: &str,
    color: [u8; 4],
) {
    let mut cursor_x = start_x;
    for ch in line.chars() {
        if cursor_x + 5 * scale >= canvas_w.saturating_sub(8) {
            break;
        }
        if ch.is_ascii() {
            let glyph = bitmap_glyph_5x7(ch);
            for (row_idx, &row_bits) in glyph.iter().enumerate() {
                for col_idx in 0..5u32 {
                    if ((row_bits >> (4 - col_idx)) & 1) != 0 {
                        draw_filled_rect_rgba(
                            rgba,
                            canvas_w,
                            canvas_h,
                            cursor_x + col_idx * scale,
                            start_y + (row_idx as u32) * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cursor_x = cursor_x.saturating_add(6 * scale);
        } else {
            // Render a structured double-width CJK/Unicode token glyph for exported PNGs
            // (live PinWindowView renders crisp native system typography from `meta.cardText`).
            let glyph_w = 10 * scale;
            let glyph_h = 7 * scale;
            let code = ch as u32;
            draw_filled_rect_rgba(rgba, canvas_w, canvas_h, cursor_x, start_y, glyph_w, scale, color);
            draw_filled_rect_rgba(
                rgba,
                canvas_w,
                canvas_h,
                cursor_x,
                start_y + glyph_h - scale,
                glyph_w,
                scale,
                color,
            );
            draw_filled_rect_rgba(rgba, canvas_w, canvas_h, cursor_x, start_y, scale, glyph_h, color);
            draw_filled_rect_rgba(
                rgba,
                canvas_w,
                canvas_h,
                cursor_x + glyph_w - scale,
                start_y,
                scale,
                glyph_h,
                color,
            );
            // Deterministic inner strokes derived from Unicode codepoint
            for r in 0..3u32 {
                if ((code >> r) & 1) != 0 || r == 1 {
                    draw_filled_rect_rgba(
                        rgba,
                        canvas_w,
                        canvas_h,
                        cursor_x + 2 * scale,
                        start_y + (r * 2 + 1) * scale,
                        glyph_w.saturating_sub(4 * scale),
                        scale,
                        color,
                    );
                }
            }
            draw_filled_rect_rgba(
                rgba,
                canvas_w,
                canvas_h,
                cursor_x + 4 * scale + ((code % 3) * scale),
                start_y + scale,
                scale,
                glyph_h.saturating_sub(2 * scale),
                color,
            );
            cursor_x = cursor_x.saturating_add(12 * scale);
        }
    }
}

fn bitmap_glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        ';' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x08],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '\\' => [0x10, 0x08, 0x08, 0x04, 0x02, 0x02, 0x01],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;

    #[test]
    fn resolve_default_exe_storage_root_prefers_writable_exe_sibling_and_guards_system_dirs() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_exe_root_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let portable_dir = base.join("portable_pinshot");
        let fallback_dir = base.join("appdata_fallback");
        let _ = fs::create_dir_all(&portable_dir);
        let _ = fs::create_dir_all(&fallback_dir);

        let fake_exe = portable_dir.join("PinShot.exe");
        let (resolved, is_sibling) =
            resolve_default_exe_storage_root(Some(&fake_exe), &fallback_dir);
        assert!(is_sibling);
        assert_eq!(resolved, portable_dir.join("PinShot_Data"));

        // Protected OS and Cargo build paths must fall back to app_data_dir
        let prog_files = PathBuf::from(r"C:\Program Files\PinShot\PinShot.exe");
        let (pf_res, pf_sib) = resolve_default_exe_storage_root(Some(&prog_files), &fallback_dir);
        assert!(!pf_sib);
        assert_eq!(pf_res, fallback_dir);

        let mac_app = PathBuf::from("/Applications/PinShot.app/Contents/MacOS/PinShot");
        let (mac_res, mac_sib) = resolve_default_exe_storage_root(Some(&mac_app), &fallback_dir);
        assert!(!mac_sib);
        assert_eq!(mac_res, fallback_dir);

        let cargo_exe = base.join("target").join("debug").join("deps").join("pinshot.exe");
        let (cargo_res, cargo_sib) =
            resolve_default_exe_storage_root(Some(&cargo_exe), &fallback_dir);
        assert!(!cargo_sib);
        assert_eq!(cargo_res, fallback_dir);

        let saved = save_bytes_to_dir(&resolved.join("images"), b"hello", "shot.png")
            .expect("save_bytes_to_dir");
        assert!(saved.is_file());
        let saved2 = save_bytes_to_dir(&resolved.join("images"), b"hello2", "shot.png")
            .expect("save_bytes_to_dir collision");
        assert_ne!(saved, saved2);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn secret_key_validation_blocks_path_traversal() {
        assert!(is_valid_secret_key("fwpt_account_token"));
        assert!(is_valid_secret_key("media.source-123"));
        assert!(!is_valid_secret_key(""));
        assert!(!is_valid_secret_key("../escape"));
        assert!(!is_valid_secret_key("nested/key"));
        assert!(!is_valid_secret_key(r"nested\key"));
        assert!(!is_valid_secret_key("key with space"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_dpapi_fallback_roundtrips_secret_without_plaintext_leak() {
        let secret = "pinshot_super_secret_token_v1";
        let protected = dpapi_fallback::protect(secret).expect("dpapi protect");
        assert!(dpapi_fallback::is_protected(&protected));
        assert!(!protected.contains(secret));
        let restored = dpapi_fallback::unprotect(&protected).expect("dpapi unprotect");
        assert_eq!(restored, secret);
    }

    #[test]
    fn border_menu_labels_localize_and_format_custom_shortcuts() {
        let mut st = NativeRecordingBorderMenuState {
            locale: "en".to_string(),
            stop_shortcut: "Alt+F9".to_string(),
            marker_shortcut: "".to_string(),
            paused: true,
            bar_visible: false,
            mic_muted: true,
            camera_visible: true,
            teleprompter_visible: true,
            ..Default::default()
        };
        let en = border_menu_labels(&st);
        assert_eq!(en.video_stop, "Finish & Export Video (Alt+F9)");
        assert_eq!(en.video_add_marker, "Add Key Marker");
        assert_eq!(en.video_toggle_pause, "Resume Recording");
        assert_eq!(en.video_toggle_mic, "Unmute Microphone");
        assert_eq!(en.gif_stop, "Finish & Save GIF");

        st.locale = "zh-TW".to_string();
        st.paused = false;
        let tw = border_menu_labels(&st);
        assert_eq!(tw.video_stop, "完成並匯出影片 (Alt+F9)");
        assert_eq!(tw.video_toggle_pause, "暫停錄製");

        st.locale = "zh-CN".to_string();
        st.marker_shortcut = "Ctrl+Shift+M".to_string();
        let cn = border_menu_labels(&st);
        assert_eq!(cn.video_add_marker, "添加重点打点标记 (Ctrl+Shift+M)");
    }
}
