pub mod ai_vision;
pub mod common;
pub mod desktop_env;
pub mod doc_reader;
pub mod file_assoc;
pub mod file_drag;
pub mod input_hud;
pub mod ocr_preprocess;
pub mod photo_exif;
pub mod photo_pro;
pub mod photo_v17_pro;
pub mod ppocr_engine;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
mod linux;

use pinshot_core::types::{
    DisplayTargetInfo, OcrEngineMode, OcrLanguageOption, OcrRecognizeOptions, OcrResultData,
    RectArea,
};
use pinshot_core::SplitDockEdge;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub use ppocr_engine::{
    current_ocr_platform_pack_key, default_ppocr_pack_size_label, inspect_ppocr_install,
    install_ppocr_pack_from_zip_bytes, ppocr_model_dir, recognize_rgba_ppocr, sha256_hex_bytes,
    uninstall_ppocr_pack, unload_ppocr_sessions_if_idle, warmup_ppocr_sessions, PpOcrInstallInfo,
    DEFAULT_PPOCR_MANIFEST_URL, DEFAULT_PPOCR_VERSION, ORT_RUNTIME_LIB_NAME,
};

pub use doc_reader::{
    create_standalone_photo_viewer_shortcut, decode_ico_entry_rgba, encode_photo_to_target_kb,
    extract_pdf_embedded_jpegs, inspect_multipage_image, inspect_pdf_document,
    is_ofd_document_path, is_pdf_document_path, is_supported_viewer_document_path,
    parse_ofd_document, SUPPORTED_VIEWER_DOC_EXTENSIONS,
};
pub use photo_exif::{
    decode_gif_frame_rgba, decode_photo_thumbnail_jpeg, extract_gif_frames_to_dir,
    inspect_photo_animation, natural_cmp_str, read_photo_exif_metadata, PhotoAnimationInfo,
};
pub use photo_v17_pro::{
    compose_multi_photo_animation_v17, decode_animated_webp_frames_v17,
    decode_animation_frames_v17, decode_apng_frames_v17, decode_canon_cr3_bytes,
    decode_fujifilm_xtrans_or_raf_bytes, decode_heic_avif_jxl_container_fallback,
    decode_openexr_v17_linear_planes, decode_openexr_v17_rgba,
    decode_photo_archive_entry_with_password, encode_animated_webp_rgba_frames,
    encode_apng_rgba_frames, extract_animation_frames_to_dir_v17,
    inspect_camera_raw_or_container_v17, inspect_photo_archive_with_password,
    parse_cad_vector_scene_v17_bytes, parse_cad_vector_scene_v17_file,
    probe_archive_encryption_bytes, probe_archive_encryption_file, render_psd_layers_v17_bytes,
    render_psd_layers_v17_file, AnimatedComposeV17Options, ArchiveEncryptionProbe,
    CadHatchRegion, CadVectorSceneV17, CameraRawInspectV17, PsdDecodedCompositeV17,
    PsdLayerNodeV17,
};

pub use common::{
    apply_exif_orientation, border_menu_labels, build_pixel_color_sample, build_win32_cf_dib_bytes,
    capture_display, capture_display_region, capture_window_by_id, compute_global_region_bounds,
    compute_global_region_center, compute_ocr_downscale_dims, compute_ocr_vertical_bands,
    copy_file_to_dir, copy_file_to_download_dir, copy_rgba_to_clipboard, copy_text_to_clipboard,
    create_color_swatch, crop_rgba, decode_image_bytes_pure_rust, describe_local_device_label,
    detect_common_storage_targets, detect_photo_format_label, encode_photo_bytes,
    encode_rgba_image, encode_rgba_png_fast, get_or_create_device_id, get_window_bounds_by_id,
    hash_hardware_fingerprint, is_cursor_inside_global_rect, is_overwritable_photo_path,
    is_pinshot_internal_chrome_title, is_supported_photo_path, is_svg_photo_path,
    keyring_delete_secret, keyring_get_secret, keyring_set_secret, list_displays,
    list_folder_photo_entries, list_recordable_windows, list_sibling_photo_entries,
    list_visible_window_rects, merge_tiled_ocr_blocks, move_cursor_physical, now_epoch_ms,
    pinshot_download_dir, prefers_native_os_decoder, probe_directory_writable,
    project_window_rect_to_display, read_clipboard_payload, read_exif_orientation,
    render_text_card_rgba, rescale_ocr_bounds, resize_rgba_bilinear_platform,
    resolve_default_exe_storage_root, resolve_unique_file_path, rgb_to_hsl_string,
    sample_rgba_color, save_bytes_to_dir, save_bytes_to_download_dir, save_rgba_to_dir,
    save_rgba_to_download_dir, scale_monitor_origin_and_size_to_physical, scroll_wheel_down,
    select_display_for_cursor, select_display_for_logical_cursor, system_time_to_epoch_ms,
    ClipboardPayload, DecodedPhotoFrame, NativeRecordingBorderAction,
    NativeRecordingBorderMenuLabels, NativeRecordingBorderMenuState, PlatformError, PlatformResult,
    RgbaFrame, MAX_PHOTO_DECODE_DIMENSION, SUPPORTED_PHOTO_EXTENSIONS,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPermissions {
    pub screen_capture_granted: bool,
    pub accessibility_granted: bool,
    pub native_ocr_available: bool,
    pub platform_name: String,
}

pub fn check_permissions() -> PlatformPermissions {
    #[cfg(target_os = "windows")]
    {
        windows::check_permissions()
    }
    #[cfg(target_os = "macos")]
    {
        macos::check_permissions()
    }
    #[cfg(target_os = "linux")]
    {
        linux::check_permissions()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        PlatformPermissions {
            screen_capture_granted: false,
            accessibility_granted: false,
            native_ocr_available: false,
            platform_name: std::env::consts::OS.to_string(),
        }
    }
}

pub fn request_screen_capture_permission() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::request_screen_capture_permission()
    }
    #[cfg(target_os = "macos")]
    {
        macos::request_screen_capture_permission()
    }
    #[cfg(target_os = "linux")]
    {
        linux::request_screen_capture_permission()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Returns the current cursor position in physical desktop coordinates when supported by the OS.
pub fn get_cursor_position_physical() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows::get_cursor_position_physical()
    }
    #[cfg(target_os = "macos")]
    {
        macos::get_cursor_position_physical()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Polls whether the OS primary mouse button is currently depressed without installing a global hook.
pub fn is_primary_mouse_button_down() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::is_primary_mouse_button_down()
    }
    #[cfg(target_os = "macos")]
    {
        macos::is_primary_mouse_button_down()
    }
    #[cfg(target_os = "linux")]
    {
        linux::is_primary_mouse_button_down()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Queries whether a native window currently has OS screen-capture exclusion enabled.
pub fn is_window_excluded_from_capture(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::is_window_excluded_from_capture(hwnd_raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Excludes (or re-includes) a native window from OS screen capture APIs when supported.
/// On Windows this applies `SetWindowDisplayAffinity(..., WDA_EXCLUDEFROMCAPTURE)`.
pub fn set_window_excluded_from_capture(hwnd_raw: isize, excluded: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::set_window_excluded_from_capture(hwnd_raw, excluded)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd_raw, excluded);
        false
    }
}

/// Disables OS DWM show/hide fade transitions on a native window so hiding before screen capture
/// never leaves a semi-transparent ghost shadow in captured frames.
pub fn disable_window_dwm_transitions(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::disable_window_dwm_transitions(hwnd_raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Cloaks or uncloaks a native window (`DWMWA_CLOAK` on Windows) so WebView2 can pre-composite its
/// first frame while completely invisible to the user, eliminating cold-start white flashes.
pub fn set_window_cloaked(hwnd_raw: isize, cloaked: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::set_window_cloaked(hwnd_raw, cloaked)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd_raw, cloaked);
        false
    }
}

#[cfg(target_os = "windows")]
pub use windows::Win32FastScreenCapturer;

/// Reveals a native window without stealing keyboard/mouse focus (`SW_SHOWNOACTIVATE` on Windows).
pub fn show_window_no_activate(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::show_window_no_activate(hwnd_raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Queries the underlying OS visibility of a native window (`IsWindowVisible` on Windows).
pub fn is_window_visible_raw(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::is_window_visible_raw(hwnd_raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Forces a native window hidden at the OS level (`ShowWindow(SW_HIDE)` on Windows).
pub fn hide_window_raw(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::hide_window_raw(hwnd_raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Returns the active OS foreground window handle (Windows HWND as `isize`, `0` on other OSes).
pub fn get_foreground_window_raw() -> isize {
    #[cfg(target_os = "windows")]
    {
        windows::get_foreground_window_raw()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// Restores `prev_fg` when showing `shown_hwnd` momentarily activated it on Windows.
pub fn restore_foreground_window_if_stolen(prev_fg: isize, shown_hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        windows::restore_foreground_window_if_stolen(prev_fg, shown_hwnd);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (prev_fg, shown_hwnd);
    }
}

/// Forces an immediate OS repaint of a window surface so WebView2 never stalls on a white frame.
pub fn force_window_repaint(hwnd_raw: isize) {
    #[cfg(target_os = "windows")]
    {
        windows::force_window_repaint(hwnd_raw);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
    }
}

/// Registers a callback invoked when the user right-clicks the exterior red recording border line.
pub fn set_native_recording_border_menu_handler(
    handler: std::sync::Arc<dyn Fn(NativeRecordingBorderAction) + Send + Sync>,
) {
    #[cfg(target_os = "windows")]
    {
        windows::set_native_recording_border_menu_handler(handler);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = handler;
    }
}

/// Syncs live recording state (paused, bar visibility, mic, camera, teleprompter) to the border menu.
pub fn sync_native_recording_border_menu_state(state: NativeRecordingBorderMenuState) {
    #[cfg(target_os = "windows")]
    {
        windows::sync_native_recording_border_menu_state(state);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = state;
    }
}

/// Shows a pure native hollow exterior recording border (`SetWindowRgn` on Windows, zero WebView2).
/// Returns `true` when handled natively by the OS; `false` instructs callers to use fallback UI.
pub fn show_native_recording_border(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    stroke_px: u32,
    color_rgb: u32,
) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::show_native_recording_border(x, y, width, height, stroke_px, color_rgb)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (x, y, width, height, stroke_px, color_rgb);
        false
    }
}

/// Updates the stroke color of the active native hollow recording border (Windows).
pub fn update_native_recording_border_color(color_rgb: u32) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::update_native_recording_border_color(color_rgb)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = color_rgb;
        false
    }
}

/// Hides the native hollow recording border (Windows).
pub fn hide_native_recording_border() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::hide_native_recording_border()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Destroys the native hollow recording border cleanly on exit (Windows).
pub fn destroy_native_recording_border() {
    #[cfg(target_os = "windows")]
    {
        windows::destroy_native_recording_border();
    }
}

/// Synchronizes with the OS desktop compositor (2× `DwmFlush` on Windows) so recently hidden
/// windows are fully removed from the display backbuffer before capture pixels are sampled.
pub fn flush_dwm_composition() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::flush_dwm_composition()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Activates and brings a native window (or application on macOS) into OS keyboard foreground
/// so inline text editing and IME work reliably after global hotkey capture.
pub fn force_window_foreground(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::force_window_foreground(hwnd_raw)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = hwnd_raw;
        macos::activate_app_foreground()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// Returns an OS-native monotonic clipboard change counter without opening/locking the clipboard,
/// or `None` on platforms that do not expose a cheap sequence counter.
pub fn clipboard_change_token() -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        windows::clipboard_change_token()
    }
    #[cfg(target_os = "macos")]
    {
        macos::clipboard_change_token()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Injects native 2-axis scroll wheel input (`vertical_down_notches` + `horizontal_right_notches`).
pub fn scroll_wheel_2axis(
    vertical_down_notches: i32,
    horizontal_right_notches: i32,
) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::scroll_wheel_2axis(vertical_down_notches, horizontal_right_notches)
    }
    #[cfg(target_os = "macos")]
    {
        macos::scroll_wheel_2axis(vertical_down_notches, horizontal_right_notches)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = horizontal_right_notches;
        if vertical_down_notches != 0 {
            common::scroll_wheel_down(vertical_down_notches)
        } else {
            Ok(())
        }
    }
}

/// Injects horizontal scroll wheel notches (positive scrolls right, negative scrolls left).
pub fn scroll_wheel_horizontal(right_notches: i32) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::scroll_wheel_horizontal(right_notches)
    }
    #[cfg(target_os = "macos")]
    {
        macos::scroll_wheel_horizontal(right_notches)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        scroll_wheel_2axis(0, right_notches)
    }
}

/// Captures a single stitched virtual desktop frame spanning all connected monitors.
pub fn capture_virtual_desktop_all_monitors() -> PlatformResult<(DisplayTargetInfo, RgbaFrame)> {
    #[cfg(target_os = "windows")]
    {
        windows::capture_virtual_desktop_all_monitors()
    }
    #[cfg(target_os = "macos")]
    {
        macos::capture_virtual_desktop_all_monitors()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        common::capture_display(None)
    }
}

/// Returns `true` when the current clipboard content was marked by its writer as concealed /
/// transient (password managers, OTP tools), so clipboard history must not record it.
///
/// - Windows: `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore` formats
///   (KeePass/KeePassXC/1Password and other managers set these, even while another app is in front).
/// - macOS: `org.nspasteboard.ConcealedType` / `TransientType` / `AutoGeneratedType` and the
///   vendor markers used by 1Password and TypeIt4Me (see nspasteboard.org).
///
/// Never opens or locks the clipboard.
pub fn clipboard_content_is_concealed() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::clipboard_content_is_concealed()
    }
    #[cfg(target_os = "macos")]
    {
        macos::clipboard_content_is_concealed()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        false
    }
}

/// Returns `(app_name, window_title)` of the current OS foreground application for clipboard
/// source provenance and password-manager auto-exemption.
pub fn active_foreground_app_info() -> Option<(String, String)> {
    #[cfg(target_os = "windows")]
    {
        windows::active_foreground_app_info()
    }
    #[cfg(target_os = "macos")]
    {
        macos::active_foreground_app_info()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Returns the monitor's usable desktop work area (excluding OS taskbar / macOS Menu Bar & Dock).
pub fn query_display_work_area(display: &DisplayTargetInfo) -> RectArea {
    #[cfg(target_os = "windows")]
    {
        windows::query_display_work_area(display)
    }
    #[cfg(target_os = "macos")]
    {
        macos::query_display_work_area(display)
    }
    #[cfg(target_os = "linux")]
    {
        linux::query_display_work_area(display)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        RectArea {
            x: display.x,
            y: display.y,
            width: display.width_px,
            height: display.height_px,
        }
    }
}

/// Captures the currently focused external application window so single-monitor split-screen can
/// cleanly fit it beside the PinShot Split-Screen Reference Dock.
pub fn record_active_external_window() {
    #[cfg(target_os = "windows")]
    {
        windows::record_active_external_window();
    }
    #[cfg(target_os = "macos")]
    {
        macos::record_active_external_window();
    }
    #[cfg(target_os = "linux")]
    {
        linux::record_active_external_window();
    }
}

/// Reserves OS-level desktop work area for the Split-Screen Reference Dock (Win32 AppBar on
/// Windows). Returns `Some((dock_rect, remaining_work_rect))` when OS reservation succeeded.
pub fn apply_split_dock_work_area(
    hwnd_raw: isize,
    display: &DisplayTargetInfo,
    edge: SplitDockEdge,
    dock_width_px: u32,
) -> Option<(RectArea, RectArea)> {
    #[cfg(target_os = "windows")]
    {
        windows::apply_split_dock_work_area(hwnd_raw, display, edge, dock_width_px)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (hwnd_raw, display, edge, dock_width_px);
        None
    }
    #[cfg(target_os = "linux")]
    {
        linux::apply_split_dock_work_area(hwnd_raw, display, edge, dock_width_px)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (hwnd_raw, display, edge, dock_width_px);
        None
    }
}

/// Releases any active OS-level Split-Screen Reference Dock work-area reservation (idempotent).
pub fn release_split_dock_work_area() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::release_split_dock_work_area()
    }
    #[cfg(target_os = "macos")]
    {
        false
    }
    #[cfg(target_os = "linux")]
    {
        linux::release_split_dock_work_area()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Fits the previously focused external OS window cleanly into `target` beside the Split Dock.
pub fn fit_external_window_to_rect(target: RectArea, scale_factor: f64) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::fit_external_window_to_rect(target, scale_factor)
    }
    #[cfg(target_os = "macos")]
    {
        macos::fit_external_window_to_rect(target, scale_factor)
    }
    #[cfg(target_os = "linux")]
    {
        linux::fit_external_window_to_rect(target, scale_factor)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (target, scale_factor);
        false
    }
}

/// Restores the previously fitted external window frame when closing the Split Dock.
pub fn restore_fitted_external_window() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::restore_fitted_external_window()
    }
    #[cfg(target_os = "macos")]
    {
        macos::restore_fitted_external_window()
    }
    #[cfg(target_os = "linux")]
    {
        linux::restore_fitted_external_window()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Reads the OS-native machine identifier (never stored or transmitted raw).
pub fn raw_os_machine_id() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        windows::raw_os_machine_id()
    }
    #[cfg(target_os = "macos")]
    {
        macos::raw_os_machine_id()
    }
    #[cfg(target_os = "linux")]
    {
        linux::raw_os_machine_id()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Computes a deterministic, irreversible hardware-bound device fingerprint (`hw2-<32hex>`)
/// derived from the current OS machine identifier via salted SHA-256.
pub fn compute_hardware_device_id() -> Option<String> {
    let raw = raw_os_machine_id()?;
    hash_hardware_fingerprint(std::env::consts::OS, &raw)
}

pub fn list_native_ocr_languages() -> Vec<OcrLanguageOption> {
    #[cfg(target_os = "windows")]
    {
        windows::list_native_ocr_languages()
    }
    #[cfg(target_os = "macos")]
    {
        macos::list_native_ocr_languages()
    }
    #[cfg(target_os = "linux")]
    {
        linux::list_native_ocr_languages()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

pub fn recognize_rgba_offline_with_options(
    frame: &RgbaFrame,
    source_frame_id: &str,
    opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    #[cfg(target_os = "windows")]
    {
        windows::recognize_rgba_offline_with_options(frame, source_frame_id, opts)
    }
    #[cfg(target_os = "macos")]
    {
        macos::recognize_rgba_offline_with_options(frame, source_frame_id, opts)
    }
    #[cfg(target_os = "linux")]
    {
        linux::recognize_rgba_offline_with_options(frame, source_frame_id, opts)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (frame, source_frame_id, opts);
        Err(PlatformError::Ocr("unsupported platform".to_string()))
    }
}

pub fn recognize_rgba_offline(
    frame: &RgbaFrame,
    source_frame_id: &str,
) -> PlatformResult<OcrResultData> {
    recognize_rgba_offline_with_options(frame, source_frame_id, &OcrRecognizeOptions::default())
}

/// Unified offline OCR dispatcher supporting Stage 1 (enhanced OS-native OCR) and Stage 2
/// (on-demand in-process PaddleOCR PP-OCRv5 Mobile ONNX engine).
pub fn recognize_rgba_unified(
    app_data_dir: Option<&Path>,
    frame: &RgbaFrame,
    source_frame_id: &str,
    opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    match opts.engine_mode {
        OcrEngineMode::Native => recognize_rgba_offline_with_options(frame, source_frame_id, opts),
        OcrEngineMode::PpOcrV5 => {
            let dir = app_data_dir.ok_or_else(|| {
                PlatformError::Ocr("未配置应用数据目录，无法加载高精度离线 OCR 引擎".to_string())
            })?;
            recognize_rgba_ppocr(dir, frame, source_frame_id)
        }
        OcrEngineMode::Auto => {
            if let Some(dir) = app_data_dir {
                if inspect_ppocr_install(dir).installed {
                    match recognize_rgba_ppocr(dir, frame, source_frame_id) {
                        Ok(res) if !res.blocks.is_empty() => return Ok(res),
                        Ok(empty_res) => {
                            if let Ok(native_res) =
                                recognize_rgba_offline_with_options(frame, source_frame_id, opts)
                            {
                                if !native_res.blocks.is_empty() {
                                    return Ok(native_res);
                                }
                            }
                            return Ok(empty_res);
                        }
                        Err(_) => {
                            // Graceful fallback to enhanced Stage-1 OS native OCR
                            return recognize_rgba_offline_with_options(
                                frame,
                                source_frame_id,
                                opts,
                            );
                        }
                    }
                }
            }
            recognize_rgba_offline_with_options(frame, source_frame_id, opts)
        }
    }
}

/// Decodes encoded photo bytes using OS-native codecs (Windows WinRT WIC / macOS ImageIO)
/// when available — supporting HEIC/HEIF, AVIF, Camera RAW, PSD, JPEG-XR, JP2, EXR, and ICC sRGB.
pub fn decode_image_bytes_native_os(
    bytes: &[u8],
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32, u32)> {
    #[cfg(target_os = "windows")]
    {
        windows::decode_image_bytes_native(bytes, max_dim)
    }
    #[cfg(target_os = "macos")]
    {
        macos::decode_image_bytes_native(bytes, max_dim)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (bytes, max_dim);
        Err(PlatformError::Image(
            "OS native image decoder is only available on Windows and macOS".to_string(),
        ))
    }
}

/// Universal photo decoder with automatic EXIF orientation, giant-photo downscale protection,
/// pure-Rust multi-codec decoding (PNG/JPEG/WebP/BMP/GIF/TIFF/ICO/TGA/PNM/QOI/DDS/HDR/FF),
/// and transparent OS-native codec fallback (HEIC/HEIF/AVIF/RAW/PSD/JXR/JP2/EXR/ICNS).
pub fn decode_photo_bytes_universal(
    bytes: &[u8],
    ext_hint: Option<&str>,
    max_dim: u32,
) -> PlatformResult<DecodedPhotoFrame> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("图片文件为空，无法解码".to_string()));
    }
    let safe_max = max_dim.max(256);
    let path_hint =
        ext_hint.map(|e| std::path::PathBuf::from(format!("file.{}", e.trim_start_matches('.'))));
    let format_label = detect_photo_format_label(bytes, path_hint.as_deref());
    if format_label == "DWG"
        || ext_hint.is_some_and(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case("dwg"))
    {
        let frame = photo_pro::decode_dwg_preview_bytes_rgba(bytes, safe_max)?;
        let (ow, oh) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: ow,
            original_height: oh,
            format_label: "DWG".to_string(),
            exif_orientation: 1,
        });
    }
    let exif_ori = read_exif_orientation(bytes);

    if prefers_native_os_decoder(bytes, ext_hint) {
        if let Ok((frame, orig_w, orig_h)) = decode_image_bytes_native_os(bytes, safe_max) {
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: orig_w,
                original_height: orig_h,
                format_label,
                exif_orientation: exif_ori,
            });
        }
        if let Ok(decoded) = decode_image_bytes_pure_rust(bytes, ext_hint, safe_max) {
            return Ok(decoded);
        }
        let extra_hint = if matches!(format_label.as_str(), "HEIC" | "HEIF" | "HIF" | "AVIF")
            && cfg!(target_os = "windows")
        {
            "（若为 Windows 系统，请先在 Microsoft Store 免费安装「HEIF 图像扩展 / AV1 视频扩展」后重试）"
        } else {
            ""
        };
        return Err(PlatformError::Image(format!(
            "暂无法解码 {format_label} 照片{extra_hint}"
        )));
    }

    match decode_image_bytes_pure_rust(bytes, ext_hint, safe_max) {
        Ok(decoded) => Ok(decoded),
        Err(pure_err) => {
            if let Ok((frame, orig_w, orig_h)) = decode_image_bytes_native_os(bytes, safe_max) {
                return Ok(DecodedPhotoFrame {
                    frame,
                    original_width: orig_w,
                    original_height: orig_h,
                    format_label,
                    exif_orientation: exif_ori,
                });
            }
            Err(pure_err)
        }
    }
}

/// Decodes any common local photo file with full metadata, EXIF orientation, and OS codec fallback.
pub fn decode_photo_file_universal(
    path: &Path,
    max_dim: u32,
) -> PlatformResult<DecodedPhotoFrame> {
    const MAX_PHOTO_FILE_BYTES: u64 = 128 * 1024 * 1024;
    let meta = std::fs::metadata(path).map_err(|e| {
        PlatformError::Image(format!("读取图片文件信息 '{}' 失败: {e}", path.display()))
    })?;
    if meta.len() > MAX_PHOTO_FILE_BYTES {
        return Err(PlatformError::Image(format!(
            "图片文件过大（{:.1} MB，单文件上限 128 MB），已中止读取以保护内存",
            (meta.len() as f64) / (1024.0 * 1024.0)
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| {
        PlatformError::Image(format!("读取图片文件 '{}' 失败: {e}", path.display()))
    })?;
    let ext = path.extension().and_then(|e| e.to_str());
    let ext_lower = ext.unwrap_or("").trim().to_ascii_lowercase();
    if ext_lower == "dxf" {
        let frame = photo_pro::render_dxf_preview_rgba(path, max_dim)?;
        let (ow, oh) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: ow,
            original_height: oh,
            format_label: "DXF".to_string(),
            exif_orientation: 1,
        });
    }
    if ext_lower == "dwg" {
        let frame = photo_pro::decode_dwg_preview_bytes_rgba(&bytes, max_dim)?;
        let (ow, oh) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: ow,
            original_height: oh,
            format_label: "DWG".to_string(),
            exif_orientation: 1,
        });
    }
    if ext_lower == "eps" || ext_lower == "ai" {
        if let Ok(frame) = photo_pro::extract_eps_or_ai_preview_rgba(path) {
            let (ow, oh) = (frame.width, frame.height);
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: ow,
                original_height: oh,
                format_label: ext_lower.to_ascii_uppercase(),
                exif_orientation: 1,
            });
        }
    }
    let mut decoded = decode_photo_bytes_universal(&bytes, ext, max_dim)?;
    let icc = photo_pro::inspect_icc_color_profile(&bytes);
    if icc.is_wide_gamut {
        photo_pro::convert_wide_gamut_to_srgb_rgba(&mut decoded.frame.rgba, &icc.profile_name);
    }
    decoded.format_label = detect_photo_format_label(&bytes, Some(path));
    Ok(decoded)
}

/// Decodes any supported local image/photo file into an upright `RgbaFrame`.
pub fn decode_image_file(path: &Path) -> PlatformResult<RgbaFrame> {
    decode_photo_file_universal(path, MAX_PHOTO_DECODE_DIMENSION).map(|d| d.frame)
}

/// Decodes any supported in-memory encoded image/photo bytes into an upright `RgbaFrame`.
pub fn decode_image_bytes(bytes: &[u8]) -> PlatformResult<RgbaFrame> {
    decode_photo_bytes_universal(bytes, None, MAX_PHOTO_DECODE_DIMENSION).map(|d| d.frame)
}

/// Sets the OS desktop wallpaper to the given image file path.
pub fn set_desktop_wallpaper(path: &Path) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::set_desktop_wallpaper(path)
    }
    #[cfg(target_os = "macos")]
    {
        macos::set_desktop_wallpaper(path)
    }
    #[cfg(target_os = "linux")]
    {
        linux::set_desktop_wallpaper(path)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
        Err(PlatformError::Image(
            "unsupported platform for wallpaper".to_string(),
        ))
    }
}

static PINSHOT_HID_DESKTOP_ICONS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Returns whether OS desktop icons are currently hidden.
pub fn are_desktop_icons_hidden() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::are_desktop_icons_hidden()
    }
    #[cfg(target_os = "macos")]
    {
        macos::are_desktop_icons_hidden()
    }
    #[cfg(target_os = "linux")]
    {
        linux::are_desktop_icons_hidden()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Hides or restores OS desktop icons, tracking whether PinShot initiated the hide so graceful
/// shutdown can safely restore the user's desktop automatically.
pub fn set_desktop_icons_hidden(hidden: bool) -> PlatformResult<bool> {
    #[cfg(target_os = "windows")]
    let res = windows::set_desktop_icons_hidden(hidden);
    #[cfg(target_os = "macos")]
    let res = macos::set_desktop_icons_hidden(hidden);
    #[cfg(target_os = "linux")]
    let res = linux::set_desktop_icons_hidden(hidden);
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let res: PlatformResult<bool> = Err(PlatformError::Image("unsupported platform".to_string()));

    if let Ok(actual_hidden) = res {
        PINSHOT_HID_DESKTOP_ICONS.store(actual_hidden, std::sync::atomic::Ordering::SeqCst);
    }
    res
}

/// Restores OS desktop icons during app exit if PinShot was the one that hid them.
pub fn restore_desktop_icons_if_hidden_by_app() {
    if PINSHOT_HID_DESKTOP_ICONS.swap(false, std::sync::atomic::Ordering::SeqCst) {
        let _ = set_desktop_icons_hidden(false);
    }
}

/// Safely moves a local file to the OS Recycle Bin / Trash instead of permanently unlinking.
pub fn move_file_to_trash(path: &Path) -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::move_file_to_trash(path)
    }
    #[cfg(target_os = "macos")]
    {
        macos::move_file_to_trash(path)
    }
    #[cfg(target_os = "linux")]
    {
        linux::move_file_to_trash(path)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
        Err(PlatformError::Image("unsupported platform for trash".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinshot_core::types::{ImageExportFormat, RectArea};

    #[test]
    fn crop_and_sample_rgba_handle_bounds_safely() {
        let mut rgba = vec![0u8; 4 * 4 * 4];
        // Pixel (2, 1) in a 4px-wide image -> row 1, col 2
        let idx = (4 + 2) * 4;
        rgba[idx..idx + 4].copy_from_slice(&[255, 0, 0, 255]);
        let frame = RgbaFrame::new(4, 4, rgba).expect("frame");

        let cropped = crop_rgba(
            &frame,
            RectArea {
                x: 2,
                y: 1,
                width: 2,
                height: 2,
            },
        )
        .expect("crop");
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.height, 2);

        let sample = sample_rgba_color(&cropped, 0, 0);
        assert_eq!(sample.hex, "#FF0000");
        assert_eq!(sample.rgb_text, "RGB(255, 0, 0)");
        assert_eq!(sample.hsl_text, "HSL(0°, 100%, 50%)");
    }

    #[test]
    fn encode_and_decode_png_jpeg_webp_roundtrip() {
        let rgba = [64u8, 128, 240, 255].repeat(16);
        let frame = RgbaFrame::new(4, 4, rgba).expect("frame");

        for fmt in [
            ImageExportFormat::Png,
            ImageExportFormat::Jpeg,
            ImageExportFormat::Webp,
        ] {
            let encoded = encode_rgba_image(&frame, fmt, 90).expect("encode");
            assert!(!encoded.is_empty());
            let decoded = decode_image_bytes(&encoded).expect("decode");
            assert_eq!(decoded.width, 4);
            assert_eq!(decoded.height, 4);
        }
    }

    #[test]
    fn resolve_unique_file_path_appends_suffix_on_collision() {
        let tmp = std::env::temp_dir().join(format!("pinshot_plat_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let p1 = resolve_unique_file_path(&tmp, "Shot.png");
        assert_eq!(p1.file_name().and_then(|s| s.to_str()), Some("Shot.png"));
        std::fs::write(&p1, b"x").expect("write");

        let p2 = resolve_unique_file_path(&tmp, "Shot.png");
        assert_eq!(p2.file_name().and_then(|s| s.to_str()), Some("Shot_1.png"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn retina_and_negative_secondary_monitor_projection_aligns_physical_pixels() {
        // macOS 2x Retina secondary monitor positioned to the left of primary at logical (-1440, 0)
        let (dx, dy, dw, dh) =
            scale_monitor_origin_and_size_to_physical(-1440, 0, 1440, 900, 2.0, true);
        assert_eq!((dx, dy, dw, dh), (-2880, 0, 2880, 1800));

        // Window on that macOS secondary monitor in logical coords (-1300, 100, 800, 500)
        let win_rect =
            project_window_rect_to_display(-1300, 100, 800, 500, dx, dy, dw, dh, 2.0, true)
                .expect("visible window on Retina secondary monitor");
        assert_eq!(
            win_rect,
            RectArea {
                x: 280,
                y: 200,
                width: 1600,
                height: 1000
            }
        );

        // Windows/Linux negative secondary monitor already in physical pixels (no double scaling)
        let win_phys =
            project_window_rect_to_display(-1800, -900, 900, 600, -1920, -1080, 1920, 1080, 1.5, false)
                .expect("visible window on Windows negative secondary monitor");
        assert_eq!(
            win_phys,
            RectArea {
                x: 120,
                y: 180,
                width: 900,
                height: 600
            }
        );
    }

    #[test]
    fn text_card_rgba_renders_non_uniform_ink_pixels_in_body() {
        let frame = render_text_card_rgba("Hello PinShot 123\n中文测试行");
        assert!(frame.width >= 400);
        assert!(frame.height >= 140);

        let mut dark_ink_pixels = 0usize;
        for y in 42..(frame.height - 4) {
            for x in 10..(frame.width - 10) {
                let idx = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
                if frame.rgba[idx] < 80 && frame.rgba[idx + 1] < 80 && frame.rgba[idx + 2] < 80 {
                    dark_ink_pixels += 1;
                }
            }
        }
        assert!(
            dark_ink_pixels > 150,
            "expected rendered text ink pixels in card body, got {dark_ink_pixels}"
        );
    }

    #[test]
    fn ocr_downscale_and_bounds_rescale_preserve_4k_coordinates() {
        let (ocr_w, ocr_h) = compute_ocr_downscale_dims(3840, 2160, 2600);
        assert!(ocr_w <= 2600 && ocr_h <= 2600);
        assert_eq!(ocr_w, 2600);
        assert_eq!(ocr_h, 1462);

        let scaled_box = RectArea {
            x: 1300,
            y: 731,
            width: 260,
            height: 73,
        };
        let restored = rescale_ocr_bounds(scaled_box, ocr_w, ocr_h, 3840, 2160);
        assert!((restored.x - 1920).abs() <= 2);
        assert!((restored.y - 1080).abs() <= 2);
        assert!((restored.width as i32 - 384).abs() <= 3);
        assert!((restored.height as i32 - 108).abs() <= 3);
    }

    #[test]
    fn win32_cf_dib_bytes_encodes_bottom_up_bgra_and_alpha_over_white() {
        // 2x2 RGBA frame:
        // Row 0 (top):    (0,0)=opaque red [255,0,0,255], (1,0)=half-alpha blue [0,0,255,128]
        // Row 1 (bottom): (0,1)=opaque green [0,255,0,255], (1,1)=transparent [0,0,0,0]
        let rgba = vec![
            255, 0, 0, 255, 0, 0, 255, 128,
            0, 255, 0, 255, 0, 0, 0, 0,
        ];
        let frame = RgbaFrame::new(2, 2, rgba).expect("2x2 frame");
        let dib = build_win32_cf_dib_bytes(&frame).expect("build CF_DIB");

        assert_eq!(dib.len(), 40 + 2 * 2 * 4);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40); // biSize
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2); // biWidth
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2); // biHeight (+bottom-up)
        assert_eq!(u16::from_le_bytes(dib[12..14].try_into().unwrap()), 1); // biPlanes
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32); // biBitCount
        assert_eq!(u32::from_le_bytes(dib[16..20].try_into().unwrap()), 0); // BI_RGB
        assert_eq!(u32::from_le_bytes(dib[20..24].try_into().unwrap()), 16); // biSizeImage

        // Bottom-up row 0 in DIB = image row 1: opaque green (BGRA 0,255,0,255) + transparent->white
        assert_eq!(&dib[40..44], &[0, 255, 0, 255]);
        assert_eq!(&dib[44..48], &[255, 255, 255, 255]);
        // Bottom-up row 1 in DIB = image row 0: opaque red (BGRA 0,0,255,255) + 50% blue over white
        assert_eq!(&dib[48..52], &[0, 0, 255, 255]);
        assert_eq!(&dib[52..56], &[255, 127, 127, 255]);
    }

    #[test]
    fn encode_rgba_png_fast_produces_valid_png_roundtrip() {
        let mut rgba = Vec::with_capacity(8 * 6 * 4);
        for y in 0..6u8 {
            for x in 0..8u8 {
                rgba.extend_from_slice(&[x * 30, y * 40, 200, if x == 0 { 128 } else { 255 }]);
            }
        }
        let frame = RgbaFrame::new(8, 6, rgba.clone()).expect("8x6 frame");
        let png = encode_rgba_png_fast(&frame).expect("fast PNG encode");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        let decoded = decode_image_bytes(&png).expect("decode fast PNG");
        assert_eq!(decoded.width, 8);
        assert_eq!(decoded.height, 6);
        assert_eq!(decoded.rgba, rgba);
    }

    #[test]
    fn select_display_for_cursor_matches_primary_right_negative_left_and_fallback() {
        use pinshot_core::types::DisplayTargetInfo;
        let displays = vec![
            DisplayTargetInfo {
                display_id: 1,
                name: "Primary".to_string(),
                x: 0,
                y: 0,
                width_px: 1920,
                height_px: 1080,
                scale_factor: 1.0,
                is_default: true,
            },
            DisplayTargetInfo {
                display_id: 2,
                name: "Right".to_string(),
                x: 1920,
                y: 0,
                width_px: 2560,
                height_px: 1440,
                scale_factor: 1.25,
                is_default: false,
            },
            DisplayTargetInfo {
                display_id: 3,
                name: "Left Negative".to_string(),
                x: -1920,
                y: 0,
                width_px: 1920,
                height_px: 1080,
                scale_factor: 1.0,
                is_default: false,
            },
        ];

        assert_eq!(select_display_for_cursor(&displays, Some((960, 540))), Some(1));
        assert_eq!(select_display_for_cursor(&displays, Some((2400, 700))), Some(2));
        assert_eq!(select_display_for_cursor(&displays, Some((-500, 300))), Some(3));
        assert_eq!(select_display_for_cursor(&displays, Some((99999, 99999))), Some(1));
        assert_eq!(select_display_for_cursor(&displays, None), Some(1));
        assert_eq!(select_display_for_cursor(&[], Some((0, 0))), None);
    }

    #[test]
    fn hash_hardware_fingerprint_is_deterministic_irreversible_salted_and_rejects_dummies() {
        let raw_upper = "  A1B2C3D4-E5F6-7890-ABCD-EF1234567890  ";
        let raw_lower = "a1b2c3d4-e5f6-7890-abcd-ef1234567890";

        let win_a = hash_hardware_fingerprint("windows", raw_upper).expect("windows hash");
        let win_b = hash_hardware_fingerprint("windows", raw_lower).expect("windows normalized");
        assert_eq!(win_a, win_b);
        assert!(win_a.starts_with("hw2-"));
        assert_eq!(win_a.len(), 36);
        assert!(win_a[4..]
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));

        // Irreversibility: raw machine ID segments must never leak into the fingerprint.
        assert!(!win_a.contains("a1b2c3d4"));
        assert!(!win_a.contains("ef123456"));

        // OS salting: identical raw machine IDs across different OS tags must diverge.
        let mac_h = hash_hardware_fingerprint("macos", raw_lower).expect("macos hash");
        let lin_h = hash_hardware_fingerprint("linux", raw_lower).expect("linux hash");
        assert_ne!(win_a, mac_h);
        assert_ne!(win_a, lin_h);
        assert_ne!(mac_h, lin_h);

        // Empty, short, and dummy all-zero strings must be rejected.
        for bad in [
            "",
            "   ",
            "12345",
            "000000",
            "00000000-0000-0000-0000-000000000000",
            "00000000000000000000000000000000",
            "---000000---",
        ] {
            assert_eq!(
                hash_hardware_fingerprint("windows", bad),
                None,
                "expected invalid machine id {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn describe_local_device_label_and_macos_ioreg_parser_work_cleanly() {
        let label = describe_local_device_label();
        assert!(!label.trim().is_empty());

        assert_eq!(
            common::format_device_label("windows", "x86_64", Some("DEV-PC01")),
            "Windows x64 (DEV-PC01)"
        );
        assert_eq!(
            common::format_device_label("macos", "aarch64", Some("studio-mac")),
            "macOS arm64 (studio-mac)"
        );
        assert_eq!(
            common::format_device_label("linux", "x86_64", None),
            "linux-x86_64"
        );
        let long_host = "主机".repeat(30);
        let truncated = common::format_device_label("windows", "x86_64", Some(&long_host));
        assert!(truncated.starts_with("Windows x64 ("));
        assert!(truncated.ends_with(')'));
        let inner = &truncated["Windows x64 (".len()..truncated.len() - 1];
        assert_eq!(inner.chars().count(), 36);

        let sample_ioreg = r#"
+-o J414sAP  <class IOPlatformExpertDevice, id 0x100000249, registered, matched, active>
    {
      "IOPlatformSerialNumber" = "C02TEST12345"
      "IOPlatformUUID" = "12345678-9ABC-DEF0-1234-56789ABCDEF0"
      "model" = <"Mac14,9">
    }
"#;
        assert_eq!(
            common::parse_macos_ioreg_platform_uuid(sample_ioreg).as_deref(),
            Some("12345678-9ABC-DEF0-1234-56789ABCDEF0")
        );
        assert_eq!(common::parse_macos_ioreg_platform_uuid("no uuid here"), None);
    }

    #[test]
    fn global_region_bounds_center_and_cursor_hit_handle_primary_and_negative_monitors() {
        // Primary monitor at (0, 0)
        let primary_region = RectArea {
            x: 120,
            y: 80,
            width: 600,
            height: 400,
        };
        let p_bounds = compute_global_region_bounds(0, 0, primary_region);
        assert_eq!(p_bounds, (120, 80, 720, 480));
        let p_center = compute_global_region_center(0, 0, primary_region);
        assert_eq!(p_center, (420, 280));
        assert!(is_cursor_inside_global_rect(p_center, p_bounds));
        // Inclusive top-left, exclusive right/bottom
        assert!(is_cursor_inside_global_rect((120, 80), p_bounds));
        assert!(is_cursor_inside_global_rect((719, 479), p_bounds));
        assert!(!is_cursor_inside_global_rect((720, 280), p_bounds));
        assert!(!is_cursor_inside_global_rect((420, 480), p_bounds));
        assert!(!is_cursor_inside_global_rect((119, 80), p_bounds));

        // Negative left/above secondary monitor at (-1920, -240)
        let neg_region = RectArea {
            x: 200,
            y: 100,
            width: 500,
            height: 300,
        };
        let n_bounds = compute_global_region_bounds(-1920, -240, neg_region);
        assert_eq!(n_bounds, (-1720, -140, -1220, 160));
        let n_center = compute_global_region_center(-1920, -240, neg_region);
        assert_eq!(n_center, (-1470, 10));
        assert!(is_cursor_inside_global_rect(n_center, n_bounds));
        assert!(is_cursor_inside_global_rect((-1720, -140), n_bounds));
        assert!(is_cursor_inside_global_rect((-1221, 159), n_bounds));
        assert!(!is_cursor_inside_global_rect((-1220, 10), n_bounds));
        // Cursor sitting on primary monitor must be strictly outside secondary region
        assert!(!is_cursor_inside_global_rect((500, 300), n_bounds));

        // Right secondary monitor + 1x1 and 0x0 edge cases
        let one_px = RectArea {
            x: 10,
            y: 20,
            width: 1,
            height: 1,
        };
        let one_bounds = compute_global_region_bounds(1920, 0, one_px);
        assert_eq!(one_bounds, (1930, 20, 1931, 21));
        let one_center = compute_global_region_center(1920, 0, one_px);
        assert_eq!(one_center, (1930, 20));
        assert!(is_cursor_inside_global_rect(one_center, one_bounds));

        let empty_px = RectArea {
            x: 50,
            y: 50,
            width: 0,
            height: 0,
        };
        let empty_bounds = compute_global_region_bounds(0, 0, empty_px);
        assert_eq!(empty_bounds, (50, 50, 50, 50));
        assert!(!is_cursor_inside_global_rect((50, 50), empty_bounds));
    }

    #[test]
    fn set_window_excluded_from_capture_rejects_null_hwnd_safely() {
        assert!(!set_window_excluded_from_capture(0, true));
        assert!(!set_window_excluded_from_capture(0, false));
    }

    #[test]
    fn logical_cursor_selection_resolves_macos_mixed_dpi_without_overlap() {
        use pinshot_core::types::DisplayTargetInfo;
        // Built-in 2x Retina at logical (0,0,1440x900) -> scaled (0,0,2880x1800)
        // External 1x 1080p right of built-in at logical (1440,0,1920x1080) -> scaled (1440,0,1920x1080)
        // External 2x 4K left of built-in at logical (-1920,0,1920x1080) -> scaled (-3840,0,3840x2160)
        let displays = vec![
            DisplayTargetInfo {
                display_id: 1,
                name: "Retina".to_string(),
                x: 0,
                y: 0,
                width_px: 2880,
                height_px: 1800,
                scale_factor: 2.0,
                is_default: true,
            },
            DisplayTargetInfo {
                display_id: 2,
                name: "External 1080p".to_string(),
                x: 1440,
                y: 0,
                width_px: 1920,
                height_px: 1080,
                scale_factor: 1.0,
                is_default: false,
            },
            DisplayTargetInfo {
                display_id: 3,
                name: "Left 4K".to_string(),
                x: -3840,
                y: 0,
                width_px: 3840,
                height_px: 2160,
                scale_factor: 2.0,
                is_default: false,
            },
        ];
        // Cursor at logical (1900, 400) is strictly on Display 2 even though 1900 < 2880
        assert_eq!(
            select_display_for_logical_cursor(&displays, Some((1900.0, 400.0))),
            Some(2)
        );
        assert_eq!(
            select_display_for_logical_cursor(&displays, Some((700.0, 400.0))),
            Some(1)
        );
        assert_eq!(
            select_display_for_logical_cursor(&displays, Some((-500.0, 400.0))),
            Some(3)
        );
        assert_eq!(select_display_for_logical_cursor(&displays, None), Some(1));
    }

    #[test]
    fn ocr_vertical_tiling_and_dedup_preserve_long_screenshot_lines() {
        use pinshot_core::types::OcrTextBlock;

        // Normal 1080p image stays single-pass
        assert_eq!(compute_ocr_vertical_bands(1920, 1080, 2600), vec![(0, 1080)]);

        // Tall 1000x12000 stitched scroll capture tiles into overlapping <=2600px bands covering 0..12000
        let bands = compute_ocr_vertical_bands(1000, 12_000, 2600);
        assert!(bands.len() >= 5);
        assert_eq!(bands[0].0, 0);
        for &(_, h) in &bands {
            assert!(h <= 2600 && h > 0);
        }
        let last = bands.last().copied().expect("last band");
        assert_eq!(last.0 + last.1, 12_000);
        assert!(bands[1].0 < bands[0].0 + bands[0].1, "consecutive bands must overlap");

        // Overlapping duplicate line at y=2450 vs y=2456 is deduplicated, while distant same text is kept
        let merged = merge_tiled_ocr_blocks(vec![
            OcrTextBlock {
                id: "b0".to_string(),
                text: "Hello Line".to_string(),
                bounds: RectArea { x: 40, y: 2450, width: 120, height: 24 },
                confidence: 0.96,
            },
            OcrTextBlock {
                id: "b1".to_string(),
                text: "Hello Line".to_string(),
                bounds: RectArea { x: 44, y: 2456, width: 118, height: 24 },
                confidence: 0.96,
            },
            OcrTextBlock {
                id: "b2".to_string(),
                text: "Hello Line".to_string(),
                bounds: RectArea { x: 40, y: 5200, width: 120, height: 24 },
                confidence: 0.96,
            },
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].bounds.y, 2450);
        assert_eq!(merged[1].bounds.y, 5200);
        assert_eq!(merged[0].id, "win_ocr_0");
        assert_eq!(merged[1].id, "win_ocr_1");
    }

    #[test]
    fn internal_chrome_window_filter_skips_toast_border_and_hud_but_keeps_user_apps() {
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot Capture Overlay"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot Toast"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot 录制区域边框"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot 录屏控制栏"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot 滚动长截图"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot GIF 录制栏"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot SOP 录制栏"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot 分屏参考停靠栏"));
        assert!(is_pinshot_internal_chrome_title("瞬贴 PinShot 双图分屏对比"));
        assert!(!is_pinshot_internal_chrome_title("Visual Studio Code"));
        assert!(!is_pinshot_internal_chrome_title("瞬贴 PinShot"));
        assert!(!is_pinshot_internal_chrome_title("瞬贴 PinShot · pin_abc123"));
    }

    #[test]
    fn exif_orientation_parser_and_transformer_handle_all_common_rotations() {
        // Minimal little-endian TIFF with tag 0x0112 = 6 (Rotate 90 CW)
        let mut tiff_le = Vec::new();
        tiff_le.extend_from_slice(b"II");
        tiff_le.extend_from_slice(&42u16.to_le_bytes());
        tiff_le.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        tiff_le.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
        tiff_le.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        tiff_le.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        tiff_le.extend_from_slice(&1u32.to_le_bytes()); // count = 1
        tiff_le.extend_from_slice(&6u16.to_le_bytes()); // value = 6
        tiff_le.extend_from_slice(&0u16.to_le_bytes());
        assert_eq!(read_exif_orientation(&tiff_le), 6);

        // Wrap inside JPEG APP1 Exif header
        let mut jpeg_app1 = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let seg_len = (2 + 6 + tiff_le.len()) as u16;
        jpeg_app1.extend_from_slice(&seg_len.to_be_bytes());
        jpeg_app1.extend_from_slice(b"Exif\0\0");
        jpeg_app1.extend_from_slice(&tiff_le);
        assert_eq!(read_exif_orientation(&jpeg_app1), 6);

        // 2x1 frame: (0,0)=Red, (1,0)=Blue -> Orientation 6 (90 CW) yields 1x2: (0,0)=Red, (0,1)=Blue
        let frame = RgbaFrame::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).expect("2x1");
        let rot6 = apply_exif_orientation(frame.clone(), 6);
        assert_eq!((rot6.width, rot6.height), (1, 2));
        assert_eq!(&rot6.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&rot6.rgba[4..8], &[0, 0, 255, 255]);

        // Orientation 3 (180 deg) yields 2x1: (0,0)=Blue, (1,0)=Red
        let rot3 = apply_exif_orientation(frame.clone(), 3);
        assert_eq!((rot3.width, rot3.height), (2, 1));
        assert_eq!(&rot3.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&rot3.rgba[4..8], &[255, 0, 0, 255]);

        // Orientation 8 (270 CW) yields 1x2: (0,0)=Blue, (0,1)=Red
        let rot8 = apply_exif_orientation(frame, 8);
        assert_eq!((rot8.width, rot8.height), (1, 2));
        assert_eq!(&rot8.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&rot8.rgba[4..8], &[255, 0, 0, 255]);
    }

    #[test]
    fn universal_photo_codec_encodes_and_decodes_all_standard_formats() {
        use pinshot_core::types::PhotoExportFormat;
        let frame = RgbaFrame::new(
            4,
            4,
            vec![
                220, 40, 40, 255, 40, 220, 40, 255, 40, 40, 220, 255, 250, 250, 250, 128,
                220, 40, 40, 255, 40, 220, 40, 255, 40, 40, 220, 255, 250, 250, 250, 255,
                220, 40, 40, 255, 40, 220, 40, 255, 40, 40, 220, 255, 250, 250, 250, 255,
                220, 40, 40, 255, 40, 220, 40, 255, 40, 40, 220, 255, 250, 250, 250, 255,
            ],
        )
        .expect("4x4");

        for fmt in [
            PhotoExportFormat::Png,
            PhotoExportFormat::Jpeg,
            PhotoExportFormat::Webp,
            PhotoExportFormat::Bmp,
            PhotoExportFormat::Tiff,
            PhotoExportFormat::Ico,
        ] {
            let encoded = encode_photo_bytes(&frame, fmt, 92).expect("encode photo format");
            let decoded =
                decode_photo_bytes_universal(&encoded, Some(fmt.extension()), 2048).expect("decode");
            assert_eq!((decoded.frame.width, decoded.frame.height), (4, 4));
        }

        let pdf = encode_photo_bytes(&frame, PhotoExportFormat::Pdf, 90).expect("encode pdf");
        assert!(pdf.starts_with(b"%PDF-1.4"));

        assert!(is_supported_photo_path(Path::new("IMG_2026.HEIC")));
        assert!(is_supported_photo_path(Path::new("shot.avif")));
        assert!(is_supported_photo_path(Path::new("raw.CR3")));
        assert!(is_supported_photo_path(Path::new("logo.svg")));
        assert!(is_supported_photo_path(Path::new("floorplan.dwg")));
        assert!(is_supported_photo_path(Path::new("BLUEPRINT.DWG")));
        assert!(!is_supported_photo_path(Path::new("notes.txt")));
        assert!(prefers_native_os_decoder(b"\x00\x00\x00\x18ftypheic", Some("jpg")));
        assert!(is_overwritable_photo_path(Path::new("photo.jpg")));
        assert!(!is_overwritable_photo_path(Path::new("photo.heic")));
    }
}
