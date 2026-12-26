use crate::common::{
    build_win32_cf_dib_bytes, copy_rgba_to_clipboard_arboard, copy_text_to_clipboard_arboard,
    crop_rgba, encode_rgba_png_fast, merge_tiled_ocr_blocks, now_epoch_ms, PlatformError,
    PlatformResult, RgbaFrame,
};
use crate::ocr_preprocess::{
    build_high_contrast_light_ocr_frame, compute_ocr_2d_tiles, prepare_frame_for_native_ocr,
    PreparedOcrFrame,
};
use crate::PlatformPermissions;
use pinshot_core::{
    clean_cjk_ocr_spaces, score_ocr_blocks_quality,
    types::{
        DisplayTargetInfo, OcrLanguageOption, OcrRecognizeOptions, OcrResultData, OcrTextBlock,
        RectArea,
    },
    SplitDockEdge,
};
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, HSTRING, PWSTR},
    Globalization::Language,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
    },
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, POINT},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::{
            BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowDisplayAffinity,
            GetWindowTextW, GetWindowThreadProcessId, SetCursorPos, SetForegroundWindow,
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        },
    },
};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CLIPBOARD_OPEN_RETRIES: usize = 15;
const CLIPBOARD_RETRY_DELAY_MS: u64 = 15;

struct ClipboardOpenGuard;

impl ClipboardOpenGuard {
    fn open_with_retry() -> PlatformResult<Self> {
        let mut last_err = String::new();
        for attempt in 0..CLIPBOARD_OPEN_RETRIES {
            match unsafe { OpenClipboard(HWND::default()) } {
                Ok(()) => return Ok(Self),
                Err(e) => {
                    last_err = e.to_string();
                    if attempt + 1 < CLIPBOARD_OPEN_RETRIES {
                        thread::sleep(Duration::from_millis(CLIPBOARD_RETRY_DELAY_MS));
                    }
                }
            }
        }
        Err(PlatformError::Clipboard(format!(
            "OpenClipboard failed after {CLIPBOARD_OPEN_RETRIES} retries: {last_err}"
        )))
    }
}

impl Drop for ClipboardOpenGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

unsafe fn alloc_hglobal_bytes(data: &[u8]) -> PlatformResult<HGLOBAL> {
    let size = data.len().max(1);
    let hglobal = GlobalAlloc(GMEM_MOVEABLE, size)
        .map_err(|e| PlatformError::Clipboard(format!("GlobalAlloc({size}) failed: {e}")))?;
    let dst = GlobalLock(hglobal);
    if dst.is_null() {
        let _ = GlobalFree(hglobal);
        return Err(PlatformError::Clipboard("GlobalLock returned null".to_string()));
    }
    if !data.is_empty() {
        ptr::copy_nonoverlapping(data.as_ptr(), dst.cast::<u8>(), data.len());
    }
    let _ = GlobalUnlock(hglobal);
    Ok(hglobal)
}

unsafe fn set_clipboard_bytes(format_id: u32, data: &[u8]) -> PlatformResult<()> {
    let hglobal = alloc_hglobal_bytes(data)?;
    if let Err(e) = SetClipboardData(format_id, HANDLE(hglobal.0)) {
        // Free ONLY on SetClipboardData failure; after success Windows owns the HGLOBAL.
        let _ = GlobalFree(hglobal);
        return Err(PlatformError::Clipboard(format!(
            "SetClipboardData(format={format_id}) failed: {e}"
        )));
    }
    Ok(())
}

/// Reads the Windows OS installation `MachineGuid` from `HKLM\SOFTWARE\Microsoft\Cryptography`.
/// Raw machine IDs are never stored or transmitted; callers hash them via `hash_hardware_fingerprint`.
pub fn raw_os_machine_id() -> Option<String> {
    let mut buf = [0u16; 128];
    let mut cb_data = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Cryptography"),
            w!("MachineGuid"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(ptr::from_mut(&mut cb_data)),
        )
    };
    if status.is_ok() && cb_data > 0 {
        let unit_len = ((cb_data as usize) / 2).min(buf.len());
        let raw = String::from_utf16_lossy(&buf[..unit_len]);
        let trimmed = raw.trim_end_matches('\0').trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Returns the current physical desktop cursor position via Win32 `GetCursorPos`.
pub fn get_cursor_position_physical() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok()? };
    Some((pt.x, pt.y))
}

/// Moves the OS mouse pointer to physical desktop coordinates `(x, y)` via Win32 `SetCursorPos`.
pub fn move_cursor_physical(x: i32, y: i32) -> PlatformResult<()> {
    unsafe { SetCursorPos(x, y) }
        .map_err(|e| PlatformError::Input(format!("SetCursorPos({x}, {y}) failed: {e}")))
}

/// Excludes (or re-includes) a Win32 window from OS screen capture / recording APIs using
/// `WDA_EXCLUDEFROMCAPTURE` (Windows 10 2004+). Never falls back to `WDA_MONITOR`, which
/// renders an opaque black box in recordings.
pub fn is_window_excluded_from_capture(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe {
        if IsWindow(hwnd_raw) == 0 {
            return false;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let mut current: u32 = 0;
        GetWindowDisplayAffinity(hwnd, &mut current).is_ok() && current != WDA_NONE.0
    }
}

pub fn set_window_excluded_from_capture(hwnd_raw: isize, excluded: bool) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let affinity = if excluded {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe {
        if IsWindow(hwnd_raw) == 0 {
            return false;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        // Skip redundant SetWindowDisplayAffinity syscalls: repeated affinity toggles on WebView2
        // HWNDs can detach Chromium's DirectComposition swapchain and paint solid white.
        let mut current: u32 = 0;
        if GetWindowDisplayAffinity(hwnd, &mut current).is_ok() && current == affinity.0 {
            return true;
        }
        let ok = SetWindowDisplayAffinity(hwnd, affinity).is_ok();
        if ok && IsWindowVisible(hwnd_raw) != 0 {
            let _ = SetWindowPos(
                hwnd_raw,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        ok
    }
}

/// Disables Windows DWM show/hide/minimize transition animations (`DWMWA_TRANSITIONS_FORCEDISABLED`)
/// on a PinShot window so hiding the main workbench or overlay before screen capture completes
/// instantaneously with zero semi-transparent fade-out ghosting.
pub fn disable_window_dwm_transitions(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
    let disabled: u32 = 1;
    unsafe {
        DwmSetWindowAttribute(
            hwnd_raw,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        ) == 0
    }
}

/// Cloaks or uncloaks a Win32 window via `DWMWA_CLOAK` (`13`).
/// A cloaked visible window is 100% invisible on screen while Chromium WebView2 still treats it
/// as visible (`IsVisible = TRUE`, `document.hidden = false`, full-rate `requestAnimationFrame`),
/// allowing the first GPU-composited frame (sidebar + tabs) to finish painting offscreen before
/// atomic uncloak presentation with zero white-screen flash.
pub fn set_window_cloaked(hwnd_raw: isize, cloaked: bool) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const DWMWA_CLOAK: u32 = 13;
    let value: u32 = if cloaked { 1 } else { 0 };
    unsafe {
        DwmSetWindowAttribute(
            hwnd_raw,
            DWMWA_CLOAK,
            (&value as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        ) == 0
    }
}

/// Waits for two DWM composition frames (`DwmFlush`) so recently hidden or capture-excluded
/// windows are guaranteed to be evicted from the desktop backbuffer before screen pixels are read.
pub fn flush_dwm_composition() -> bool {
    unsafe {
        let r1 = DwmFlush();
        let r2 = DwmFlush();
        r1 == 0 && r2 == 0
    }
}

/// Activates and brings a Win32 top-level window into foreground focus WITHOUT using cross-process
/// `AttachThreadInput`, avoiding input-queue deadlocks when external apps are hung, UWP, or elevated.
pub fn force_window_foreground(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const ASFW_ANY: u32 = u32::MAX;
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if SetForegroundWindow(hwnd).as_bool() {
            let _ = BringWindowToTop(hwnd);
            return true;
        }
        // Safe shell-level fallback when Windows foreground lock blocks direct SetForegroundWindow
        // after a global hotkey: never attaches foreign thread input queues and never deadlocks.
        SwitchToThisWindow(hwnd_raw, 1);
        let _ = BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd).as_bool()
    }
}

/// Returns Windows's monotonic clipboard sequence number without opening/locking the clipboard.
pub fn clipboard_change_token() -> Option<u64> {
    let seq = unsafe { GetClipboardSequenceNumber() };
    Some(u64::from(seq))
}

/// Returns `true` when the clipboard carries a "do not record" marker format set by password
/// managers. Only checks format availability, so the clipboard is never opened or locked.
pub fn clipboard_content_is_concealed() -> bool {
    #[link(name = "user32")]
    extern "system" {
        #[link_name = "IsClipboardFormatAvailable"]
        fn pinshot_is_clipboard_format_available(format: u32) -> i32;
    }
    let markers = [
        w!("ExcludeClipboardContentFromMonitorProcessing"),
        w!("Clipboard Viewer Ignore"),
    ];
    markers.iter().any(|name| {
        let fmt = unsafe { RegisterClipboardFormatW(*name) };
        fmt != 0 && unsafe { pinshot_is_clipboard_format_available(fmt) } != 0
    })
}

/// Polls whether the primary mouse button (`VK_LBUTTON`) is currently depressed without
/// installing a global WH_MOUSE_LL hook.
pub fn is_primary_mouse_button_down() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    const VK_LBUTTON: i32 = 0x01;
    unsafe { (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 }
}

/// Returns `(process_basename, window_title)` of the current Windows foreground window for
/// clipboard source provenance and password-manager auto-exemption.
pub fn active_foreground_app_info() -> Option<(String, String)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut app_name = String::new();
        if pid != 0 {
            if let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path_buf = [0u16; 512];
                let mut path_len = path_buf.len() as u32;
                if QueryFullProcessImageNameW(
                    proc_handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut path_len,
                )
                .is_ok()
                    && path_len > 0
                {
                    let full = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                    app_name = std::path::Path::new(&full)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&full)
                        .to_string();
                }
                let _ = CloseHandle(proc_handle);
            }
        }

        if app_name.is_empty() && title.is_empty() {
            None
        } else {
            Some((app_name, title))
        }
    }
}

/// Writes both standard Win32 `CF_DIB` (universal compatibility with WeChat/QQ/Office/Paint/Chrome)
/// and registered `"PNG"` (preserving full RGBA transparency) with 15× clipboard lock retry,
/// falling back to `arboard` if native Win32 clipboard APIs fail.
pub fn copy_rgba_to_clipboard(frame: &RgbaFrame) -> PlatformResult<()> {
    let dib = build_win32_cf_dib_bytes(frame)?;
    let png_opt = encode_rgba_png_fast(frame).ok();

    let win32_res: PlatformResult<()> = (|| {
        let _guard = ClipboardOpenGuard::open_with_retry()?;
        unsafe {
            EmptyClipboard()
                .map_err(|e| PlatformError::Clipboard(format!("EmptyClipboard failed: {e}")))?;
            set_clipboard_bytes(CF_DIB, &dib)?;
            if let Some(png_bytes) = png_opt.as_deref() {
                let png_fmt = RegisterClipboardFormatW(w!("PNG"));
                if png_fmt != 0 {
                    let _ = set_clipboard_bytes(png_fmt, png_bytes);
                }
            }
        }
        Ok(())
    })();

    if win32_res.is_ok() {
        return Ok(());
    }
    copy_rgba_to_clipboard_arboard(frame).or(win32_res)
}

/// Writes UTF-16LE + NUL `CF_UNICODETEXT` to the Windows clipboard with 15× lock retry,
/// falling back to `arboard` if native Win32 clipboard APIs fail.
pub fn copy_text_to_clipboard(text: &str) -> PlatformResult<()> {
    let mut utf16_bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    utf16_bytes.extend_from_slice(&0u16.to_le_bytes());

    let win32_res: PlatformResult<()> = (|| {
        let _guard = ClipboardOpenGuard::open_with_retry()?;
        unsafe {
            EmptyClipboard()
                .map_err(|e| PlatformError::Clipboard(format!("EmptyClipboard failed: {e}")))?;
            set_clipboard_bytes(CF_UNICODETEXT, &utf16_bytes)?;
        }
        Ok(())
    })();

    if win32_res.is_ok() {
        return Ok(());
    }
    copy_text_to_clipboard_arboard(text).or(win32_res)
}

struct ComMtaGuard {
    initialized: bool,
}

impl ComMtaGuard {
    fn enter() -> Self {
        let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        Self { initialized }
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub fn check_permissions() -> PlatformPermissions {
    let _com = ComMtaGuard::enter();
    PlatformPermissions {
        screen_capture_granted: true,
        accessibility_granted: true,
        native_ocr_available: create_windows_ocr_engine().is_ok(),
        platform_name: "windows".to_string(),
    }
}

pub fn request_screen_capture_permission() -> bool {
    true
}

fn run_winrt_ocr_raw(
    engine: &OcrEngine,
    ocr_frame: &RgbaFrame,
    prep: &PreparedOcrFrame,
    src_w: u32,
    src_h: u32,
    x_offset: i32,
    y_offset: i32,
) -> PlatformResult<(Vec<OcrTextBlock>, String)> {
    // Convert RGBA8 -> BGRA8 expected by WinRT SoftwareBitmap::Bgra8
    let mut bgra = vec![0u8; ocr_frame.rgba.len()];
    for (src, dst) in ocr_frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }

    let writer = DataWriter::new()
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::new failed: {e}")))?;
    writer
        .WriteBytes(&bgra)
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::WriteBytes failed: {e}")))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::DetachBuffer failed: {e}")))?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        ocr_frame.width as i32,
        ocr_frame.height as i32,
    )
    .map_err(|e| PlatformError::Ocr(format!("SoftwareBitmap creation failed: {e}")))?;

    let ocr_op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| PlatformError::Ocr(format!("RecognizeAsync failed: {e}")))?;
    let ocr_res = ocr_op
        .get()
        .map_err(|e| PlatformError::Ocr(format!("RecognizeAsync::get failed: {e}")))?;

    let mut blocks = Vec::new();
    if let Ok(lines) = ocr_res.Lines() {
        for (idx, line) in lines.into_iter().enumerate() {
            let raw_text = line.Text().map(|h| h.to_string()).unwrap_or_default();
            let cleaned = clean_cjk_ocr_spaces(&raw_text);
            if cleaned.trim().is_empty() {
                continue;
            }
            let raw_bounds = compute_line_bounds(&line, ocr_frame.width, ocr_frame.height);
            let mut bounds = prep.unmap_bounds(raw_bounds, src_w, src_h);
            bounds.x = bounds.x.saturating_add(x_offset);
            bounds.y = bounds.y.saturating_add(y_offset);
            blocks.push(OcrTextBlock {
                id: format!("win_ocr_{idx}"),
                text: cleaned,
                bounds,
                confidence: 0.94,
            });
        }
    }

    let fallback_text = clean_cjk_ocr_spaces(
        &ocr_res.Text().map(|h| h.to_string()).unwrap_or_default(),
    );
    Ok((blocks, fallback_text))
}

fn recognize_single_rgba_tile(
    engine: &OcrEngine,
    tile: &RgbaFrame,
    max_dim: u32,
    x_offset: i32,
    y_offset: i32,
    enhance: bool,
) -> PlatformResult<(Vec<OcrTextBlock>, String, bool)> {
    let prep = prepare_frame_for_native_ocr(tile, max_dim, enhance);
    let (primary_blocks, primary_fallback) = run_winrt_ocr_raw(
        engine,
        &prep.frame,
        &prep,
        tile.width,
        tile.height,
        x_offset,
        y_offset,
    )?;

    if !enhance {
        return Ok((primary_blocks, primary_fallback, false));
    }

    let primary_chars: usize = primary_blocks
        .iter()
        .map(|b| b.text.chars().filter(|c| !c.is_whitespace()).count())
        .sum();
    let should_try_contrast_pass = prep.is_dark_background || primary_chars <= 3;

    if should_try_contrast_pass {
        let alt_frame = build_high_contrast_light_ocr_frame(&prep.frame, prep.is_dark_background);
        if let Ok((alt_blocks, alt_fallback)) = run_winrt_ocr_raw(
            engine,
            &alt_frame,
            &prep,
            tile.width,
            tile.height,
            x_offset,
            y_offset,
        ) {
            let score_primary = score_ocr_blocks_quality(&primary_blocks);
            let score_alt = score_ocr_blocks_quality(&alt_blocks);
            if score_alt > score_primary * 1.04 {
                return Ok((alt_blocks, alt_fallback, true));
            }
        }
    }

    Ok((primary_blocks, primary_fallback, prep.was_upscaled || prep.pad_px > 0))
}

/// Lists all Windows OCR recognizer language packs installed on this machine.
pub fn list_native_ocr_languages() -> Vec<OcrLanguageOption> {
    let _com = ComMtaGuard::enter();
    let mut out = vec![OcrLanguageOption {
        code: "auto".to_string(),
        label: "自动（系统首选语言）".to_string(),
    }];
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in langs {
            let tag = lang.LanguageTag().map(|h| h.to_string()).unwrap_or_default();
            if tag.trim().is_empty() {
                continue;
            }
            let display = lang
                .DisplayName()
                .ok()
                .map(|h| h.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| tag.clone());
            let suffix = if tag.to_ascii_lowercase().starts_with("en") {
                " · 纯代码推荐"
            } else {
                ""
            };
            out.push(OcrLanguageOption {
                code: tag.clone(),
                label: format!("{display} ({tag}){suffix}"),
            });
        }
    }
    out
}

/// Runs 0-MB native offline Windows OCR (`Windows.Media.Ocr.OcrEngine`) with Stage 1 preprocessing:
/// adaptive edge padding, 2x/3x CatmullRom upscaling + mild sharpening for small crops, automatic
/// dark-mode dual-pass inversion, 2D overlapping tiling, and CJK spurious-space cleanup.
pub fn recognize_rgba_offline_with_options(
    frame: &RgbaFrame,
    source_frame_id: &str,
    opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    let _com = ComMtaGuard::enter();
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr(
            "empty RGBA frame for Windows OCR".to_string(),
        ));
    }

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).max(256);
    let (engine, lang_used) = create_windows_ocr_engine_for_lang(&opts.language)?;
    let tiles = compute_ocr_2d_tiles(frame.width, frame.height, max_dim);

    let (blocks, fallback_text, enhanced_applied) = if tiles.len() <= 1 {
        recognize_single_rgba_tile(&engine, frame, max_dim, 0, 0, opts.enhance_preprocessing)?
    } else {
        let mut all_blocks = Vec::new();
        let mut fallback_parts = Vec::new();
        let mut any_enhanced = false;
        for tile_rect in tiles {
            let tile_frame = crop_rgba(frame, tile_rect)?;
            if let Ok((mut tile_blocks, tile_text, enh)) = recognize_single_rgba_tile(
                &engine,
                &tile_frame,
                max_dim,
                tile_rect.x,
                tile_rect.y,
                opts.enhance_preprocessing,
            ) {
                any_enhanced |= enh;
                all_blocks.append(&mut tile_blocks);
                if !tile_text.trim().is_empty() {
                    fallback_parts.push(tile_text);
                }
            }
        }
        (
            merge_tiled_ocr_blocks(all_blocks),
            fallback_parts.join("\n"),
            any_enhanced,
        )
    };

    let full_text = if blocks.is_empty() {
        fallback_text
    } else {
        blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
    let line_count = blocks.len();
    let engine_label = if enhanced_applied {
        format!("Windows 原生离线 OCR · 图像增强 ({lang_used})")
    } else {
        format!("Windows 原生离线 OCR ({lang_used})")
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
        engine_name: engine_label,
        language_used: lang_used,
        enhanced_applied,
        created_at: now_epoch_ms(),
    })
}

fn create_windows_ocr_engine() -> PlatformResult<OcrEngine> {
    create_windows_ocr_engine_for_lang("auto").map(|(e, _)| e)
}

fn create_windows_ocr_engine_for_lang(preferred_lang: &str) -> PlatformResult<(OcrEngine, String)> {
    let trimmed = preferred_lang.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        if let Ok(lang) = Language::CreateLanguage(&HSTRING::from(trimmed)) {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                let tag = engine
                    .RecognizerLanguage()
                    .and_then(|l| l.LanguageTag())
                    .map(|h| h.to_string())
                    .unwrap_or_else(|_| trimmed.to_string());
                return Ok((engine, tag));
            }
        }
    }
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        let tag = engine
            .RecognizerLanguage()
            .and_then(|l| l.LanguageTag())
            .map(|h| h.to_string())
            .unwrap_or_else(|_| "auto".to_string());
        return Ok((engine, tag));
    }
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in langs {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                let tag = lang
                    .LanguageTag()
                    .map(|h| h.to_string())
                    .unwrap_or_else(|_| "auto".to_string());
                return Ok((engine, tag));
            }
        }
    }
    Err(PlatformError::Ocr(
        "未检测到可用的 Windows 系统 OCR 语言包，请在系统设置中安装中文或英文语言包".to_string(),
    ))
}

fn compute_line_bounds(
    line: &windows::Media::Ocr::OcrLine,
    img_w: u32,
    img_h: u32,
) -> RectArea {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    let mut any = false;

    if let Ok(words) = line.Words() {
        for word in words {
            if let Ok(r) = word.BoundingRect() {
                any = true;
                min_x = min_x.min(r.X);
                min_y = min_y.min(r.Y);
                max_x = max_x.max(r.X + r.Width);
                max_y = max_y.max(r.Y + r.Height);
            }
        }
    }

    if !any {
        return RectArea {
            x: 0,
            y: 0,
            width: img_w.max(1),
            height: 20.min(img_h.max(1)),
        };
    }

    let x = min_x.max(0.0).round() as i32;
    let y = min_y.max(0.0).round() as i32;
    let width = ((max_x - min_x).round().max(1.0) as u32).min(img_w.max(1));
    let height = ((max_y - min_y).round().max(1.0) as u32).min(img_h.max(1));
    RectArea {
        x,
        y,
        width,
        height,
    }
}

// ============================================================================
// Single-Monitor Split-Screen Reference Dock (Win32 AppBar + DWM Window Fit)
// ============================================================================

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct RawRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct RawMonitorInfo {
    cb_size: u32,
    rc_monitor: RawRect,
    rc_work: RawRect,
    dw_flags: u32,
}

#[repr(C)]
struct RawAppBarData {
    cb_size: u32,
    hwnd: isize,
    u_callback_message: u32,
    u_edge: u32,
    rc: RawRect,
    l_param: isize,
}

#[derive(Debug, Clone, Copy)]
struct ActiveWinAppBar {
    hwnd: isize,
    callback_msg: u32,
    h_monitor: isize,
    u_edge: u32,
    base_work_rect: RectArea,
}

static ACTIVE_SPLIT_APPBAR: Mutex<Option<ActiveWinAppBar>> = Mutex::new(None);
static LAST_EXTERNAL_HWND: AtomicIsize = AtomicIsize::new(0);
static SAVED_EXTERNAL_RECT: Mutex<Option<(isize, RawRect)>> = Mutex::new(None);

const ABM_NEW: u32 = 0x0000_0000;
const ABM_REMOVE: u32 = 0x0000_0001;
const ABM_QUERYPOS: u32 = 0x0000_0002;
const ABM_SETPOS: u32 = 0x0000_0003;
const ABE_LEFT: u32 = 0;
const ABE_RIGHT: u32 = 2;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const HWND_TOPMOST_RAW: isize = -1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SW_RESTORE: i32 = 9;
const SW_SHOWMAXIMIZED: i32 = 3;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;

#[link(name = "shell32")]
extern "system" {
    fn SHAppBarMessage(dw_message: u32, p_data: *mut RawAppBarData) -> usize;
}

#[link(name = "user32")]
extern "system" {
    fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> isize;
    fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut RawMonitorInfo) -> i32;
    fn RegisterWindowMessageW(lp_string: *const u16) -> u32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn IsWindow(hwnd: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn GetWindowRect(hwnd: isize, lp_rect: *mut RawRect) -> i32;
    fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    fn SwitchToThisWindow(hwnd: isize, f_unknown: i32);
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *mut std::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const std::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;
    fn DwmFlush() -> i32;
}

fn raw_rect_to_area(r: RawRect) -> RectArea {
    RectArea {
        x: r.left,
        y: r.top,
        width: r.right.saturating_sub(r.left).max(0) as u32,
        height: r.bottom.saturating_sub(r.top).max(0) as u32,
    }
}

fn monitor_info_for_display(display: &DisplayTargetInfo) -> Option<(isize, RawMonitorInfo)> {
    let center = POINT {
        x: display.x.saturating_add((display.width_px / 2) as i32),
        y: display.y.saturating_add((display.height_px / 2) as i32),
    };
    unsafe {
        let hmon = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
        if hmon == 0 {
            return None;
        }
        let mut info = RawMonitorInfo {
            cb_size: std::mem::size_of::<RawMonitorInfo>() as u32,
            rc_monitor: RawRect::default(),
            rc_work: RawRect::default(),
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            Some((hmon, info))
        } else {
            None
        }
    }
}

fn is_shell_or_desktop_class(hwnd_raw: isize) -> bool {
    let mut cls = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd_raw, cls.as_mut_ptr(), cls.len() as i32) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&cls[..len as usize]);
    matches!(
        name.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" | "DV2ControlHost"
    )
}

/// Captures the currently focused external top-level window HWND so the Split-Screen Reference
/// Dock can cleanly fit that application beside the dock on user request.
pub fn record_active_external_window() {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return;
        }
        let raw = hwnd.0 as isize;
        if IsWindowVisible(raw) == 0 || IsIconic(raw) != 0 || is_shell_or_desktop_class(raw) {
            return;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return;
        }
        LAST_EXTERNAL_HWND.store(raw, Ordering::SeqCst);
    }
}

/// Returns the monitor's real OS work area (`rcWork`, excluding the Windows Taskbar, and never
/// double-shrunk by PinShot's own active Split-Dock AppBar reservation).
pub fn query_display_work_area(display: &DisplayTargetInfo) -> RectArea {
    if let Some((hmon, info)) = monitor_info_for_display(display) {
        if let Some(active) = ACTIVE_SPLIT_APPBAR
            .lock()
            .ok()
            .and_then(|g| *g)
            .filter(|a| {
                a.h_monitor == hmon
                    && a.base_work_rect.width > 0
                    && a.base_work_rect.height > 0
            })
        {
            return active.base_work_rect;
        }
        let live = raw_rect_to_area(info.rc_work);
        if live.width > 0 && live.height > 0 {
            return live;
        }
    }
    RectArea {
        x: display.x,
        y: display.y,
        width: display.width_px,
        height: display.height_px,
    }
}

/// Reserves a genuine OS Desktop AppBar strip via Win32 `SHAppBarMessage` on `display` so
/// maximized applications never slide behind the PinShot Split-Screen Reference Dock.
/// Returns `Some((dock_rect, remaining_work_rect))` in physical pixels on success.
pub fn apply_split_dock_work_area(
    hwnd_raw: isize,
    display: &DisplayTargetInfo,
    edge: SplitDockEdge,
    dock_width_px: u32,
) -> Option<(RectArea, RectArea)> {
    if hwnd_raw == 0 || dock_width_px == 0 {
        return None;
    }
    let u_edge = match edge {
        SplitDockEdge::Left => ABE_LEFT,
        SplitDockEdge::Right => ABE_RIGHT,
    };
    let (mut hmon, mut info) = monitor_info_for_display(display)?;

    let mut guard = ACTIVE_SPLIT_APPBAR
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // Unregister and re-read clean work area if HWND, monitor, or docked edge changed so Windows
    // Explorer immediately clears the old edge inset without leaving ghost gaps.
    if let Some(prev) =
        (*guard).filter(|p| p.hwnd != hwnd_raw || p.h_monitor != hmon || p.u_edge != u_edge)
    {
        let mut rem = RawAppBarData {
            cb_size: std::mem::size_of::<RawAppBarData>() as u32,
            hwnd: prev.hwnd,
            u_callback_message: prev.callback_msg,
            u_edge: prev.u_edge,
            rc: RawRect::default(),
            l_param: 0,
        };
        unsafe {
            let _ = SHAppBarMessage(ABM_REMOVE, &mut rem);
        }
        *guard = None;
        if let Some(refreshed) = monitor_info_for_display(display) {
            hmon = refreshed.0;
            info = refreshed.1;
        }
    }

    let (callback_msg, base_work_rect) = match *guard {
        Some(active) => (active.callback_msg, active.base_work_rect),
        None => {
            let clean_work = raw_rect_to_area(info.rc_work);
            let mut wide_name: Vec<u16> = "PinShotSplitDockAppBarMsg"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let msg_id = unsafe { RegisterWindowMessageW(wide_name.as_mut_ptr()) };
            let mut reg = RawAppBarData {
                cb_size: std::mem::size_of::<RawAppBarData>() as u32,
                hwnd: hwnd_raw,
                u_callback_message: msg_id,
                u_edge,
                rc: RawRect::default(),
                l_param: 0,
            };
            let registered = unsafe { SHAppBarMessage(ABM_NEW, &mut reg) != 0 };
            if !registered {
                return None;
            }
            *guard = Some(ActiveWinAppBar {
                hwnd: hwnd_raw,
                callback_msg: msg_id,
                h_monitor: hmon,
                u_edge,
                base_work_rect: clean_work,
            });
            (msg_id, clean_work)
        }
    };

    let mon_rc = info.rc_monitor;
    let mon_w = mon_rc.right.saturating_sub(mon_rc.left).max(1) as u32;
    let max_basis_w = if base_work_rect.width > 0 {
        base_work_rect.width
    } else {
        mon_w
    };
    let clamped_w = dock_width_px.min((max_basis_w / 2).max(96)) as i32;

    let mut abd = RawAppBarData {
        cb_size: std::mem::size_of::<RawAppBarData>() as u32,
        hwnd: hwnd_raw,
        u_callback_message: callback_msg,
        u_edge,
        rc: mon_rc,
        l_param: 0,
    };

    unsafe {
        let _ = SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        match edge {
            SplitDockEdge::Left => {
                abd.rc.right = abd.rc.left.saturating_add(clamped_w);
            }
            SplitDockEdge::Right => {
                abd.rc.left = abd.rc.right.saturating_sub(clamped_w);
            }
        }
        let _ = SHAppBarMessage(ABM_SETPOS, &mut abd);
    }

    let dock_rect = raw_rect_to_area(abd.rc);
    if dock_rect.width == 0 || dock_rect.height == 0 {
        if let Some(active) = guard.take() {
            let mut rem = RawAppBarData {
                cb_size: std::mem::size_of::<RawAppBarData>() as u32,
                hwnd: active.hwnd,
                u_callback_message: active.callback_msg,
                u_edge: active.u_edge,
                rc: RawRect::default(),
                l_param: 0,
            };
            unsafe {
                let _ = SHAppBarMessage(ABM_REMOVE, &mut rem);
            }
        }
        return None;
    }

    unsafe {
        let _ = SetWindowPos(
            hwnd_raw,
            HWND_TOPMOST_RAW,
            dock_rect.x,
            dock_rect.y,
            dock_rect.width as i32,
            dock_rect.height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    let remaining = monitor_info_for_display(display)
        .map(|(_, updated)| raw_rect_to_area(updated.rc_work))
        .filter(|r| r.width > 0 && r.height > 0)
        .unwrap_or_else(|| match edge {
            SplitDockEdge::Left => RectArea {
                x: dock_rect.x.saturating_add(dock_rect.width as i32),
                y: dock_rect.y,
                width: max_basis_w.saturating_sub(dock_rect.width),
                height: dock_rect.height,
            },
            SplitDockEdge::Right => RectArea {
                x: mon_rc.left,
                y: dock_rect.y,
                width: max_basis_w.saturating_sub(dock_rect.width),
                height: dock_rect.height,
            },
        });

    Some((dock_rect, remaining))
}

/// Unregisters any active PinShot Win32 AppBar so Windows immediately restores 100% desktop work area.
pub fn release_split_dock_work_area() -> bool {
    let prev = ACTIVE_SPLIT_APPBAR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(active) = prev else {
        return false;
    };
    let mut abd = RawAppBarData {
        cb_size: std::mem::size_of::<RawAppBarData>() as u32,
        hwnd: active.hwnd,
        u_callback_message: active.callback_msg,
        u_edge: active.u_edge,
        rc: RawRect::default(),
        l_param: 0,
    };
    unsafe {
        let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
    true
}

/// Fits the last focused external application window neatly into `target` with DWM invisible-border
/// compensation so single-monitor split-screen has 0-pixel seam gaps.
pub fn fit_external_window_to_rect(target: RectArea, _scale_factor: f64) -> bool {
    if target.width < 200 || target.height < 160 {
        return false;
    }
    let hwnd_raw = LAST_EXTERNAL_HWND.load(Ordering::SeqCst);
    if hwnd_raw == 0 {
        return false;
    }
    unsafe {
        if IsWindow(hwnd_raw) == 0 || IsWindowVisible(hwnd_raw) == 0 {
            return false;
        }
        if IsIconic(hwnd_raw) != 0 {
            let _ = ShowWindow(hwnd_raw, SW_RESTORE);
        }
        // Only use the maximize-reflow fast path when a Win32 AppBar work-area reservation is
        // actually active; otherwise unmaximize and size the window explicitly to `target` so it
        // does not re-maximize behind the dock.
        let appbar_active = ACTIVE_SPLIT_APPBAR
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false);
        if IsZoomed(hwnd_raw) != 0 {
            let _ = ShowWindow(hwnd_raw, SW_RESTORE);
            if appbar_active {
                let _ = ShowWindow(hwnd_raw, SW_SHOWMAXIMIZED);
                return true;
            }
        }

        let mut win_rc = RawRect::default();
        if GetWindowRect(hwnd_raw, &mut win_rc) == 0 {
            return false;
        }

        if let Ok(mut saved) = SAVED_EXTERNAL_RECT.lock() {
            if saved.is_none_or(|(h, _)| h != hwnd_raw) {
                *saved = Some((hwnd_raw, win_rc));
            }
        }

        let mut ext_rc = win_rc;
        let dwm_ok = DwmGetWindowAttribute(
            hwnd_raw,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut ext_rc as *mut RawRect).cast(),
            std::mem::size_of::<RawRect>() as u32,
        ) == 0;

        let (pad_l, pad_t, pad_r, pad_b) = if dwm_ok {
            (
                ext_rc.left.saturating_sub(win_rc.left).clamp(0, 24),
                ext_rc.top.saturating_sub(win_rc.top).clamp(0, 24),
                win_rc.right.saturating_sub(ext_rc.right).clamp(0, 24),
                win_rc.bottom.saturating_sub(ext_rc.bottom).clamp(0, 24),
            )
        } else {
            (0, 0, 0, 0)
        };

        let adj_x = target.x.saturating_sub(pad_l);
        let adj_y = target.y.saturating_sub(pad_t);
        let adj_w = (target.width as i32)
            .saturating_add(pad_l)
            .saturating_add(pad_r);
        let adj_h = (target.height as i32)
            .saturating_add(pad_t)
            .saturating_add(pad_b);

        SetWindowPos(hwnd_raw, 0, adj_x, adj_y, adj_w, adj_h, SWP_NOZORDER | SWP_NOACTIVATE) != 0
    }
}

/// Restores the previously fitted non-maximized external window when the Split Dock closes.
pub fn restore_fitted_external_window() -> bool {
    let saved = SAVED_EXTERNAL_RECT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some((hwnd_raw, rc)) = saved else {
        return false;
    };
    unsafe {
        if IsWindow(hwnd_raw) == 0 || IsZoomed(hwnd_raw) != 0 || IsIconic(hwnd_raw) != 0 {
            return false;
        }
        let w = rc.right.saturating_sub(rc.left);
        let h = rc.bottom.saturating_sub(rc.top);
        if w < 100 || h < 80 {
            return false;
        }
        SetWindowPos(hwnd_raw, 0, rc.left, rc.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE) != 0
    }
}

/// Reveals a Win32 window with `SW_SHOWNOACTIVATE` so recording HUD bars never steal keyboard or
/// mouse focus from the user's active desktop window.
pub fn show_window_no_activate(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const SW_SHOWNOACTIVATE_RAW: i32 = 4;
    unsafe {
        if IsWindow(hwnd_raw) == 0 {
            return false;
        }
        let _ = ShowWindow(hwnd_raw, SW_SHOWNOACTIVATE_RAW);
        true
    }
}

/// Returns `true` when the underlying Win32 HWND currently has the `WS_VISIBLE` style bit set.
pub fn is_window_visible_raw(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe { IsWindow(hwnd_raw) != 0 && IsWindowVisible(hwnd_raw) != 0 }
}

/// Forces a Win32 window hidden via `ShowWindow(hwnd, SW_HIDE)` even if a wrapper framework's
/// cached visibility flag was desynchronized from the OS HWND state.
pub fn hide_window_raw(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const SW_HIDE_RAW: i32 = 0;
    unsafe {
        if IsWindow(hwnd_raw) == 0 {
            return false;
        }
        let _ = ShowWindow(hwnd_raw, SW_HIDE_RAW);
        true
    }
}

/// Returns the current Win32 foreground window HWND as raw `isize` (or `0` if none).
pub fn get_foreground_window_raw() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Restores `prev_fg` as the foreground window if revealing `shown_hwnd` momentarily took focus,
/// allowing Tauri's `win.show()` to wake WebView2's Chromium compositor (preventing white frames)
/// without leaving focus stolen from the user's active desktop app.
pub fn restore_foreground_window_if_stolen(prev_fg: isize, shown_hwnd: isize) {
    if prev_fg == 0 || prev_fg == shown_hwnd {
        return;
    }
    unsafe {
        if IsWindow(prev_fg) == 0 || IsWindowVisible(prev_fg) == 0 {
            return;
        }
        let current = GetForegroundWindow().0 as isize;
        if current == shown_hwnd {
            let _ = SetForegroundWindow(HWND(prev_fg as *mut std::ffi::c_void));
        }
    }
}

/// Forces an immediate GDI/WebView2 repaint of `hwnd_raw` after visibility changes so pre-warmed
/// windows never remain stuck on an unpainted white surface.
pub fn force_window_repaint(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    unsafe {
        if IsWindow(hwnd_raw) == 0 {
            return;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let _ = SetWindowPos(
            hwnd_raw,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let _ = windows::Win32::Graphics::Gdi::RedrawWindow(
            hwnd,
            None,
            windows::Win32::Graphics::Gdi::HRGN::default(),
            windows::Win32::Graphics::Gdi::RDW_INVALIDATE
                | windows::Win32::Graphics::Gdi::RDW_UPDATENOW
                | windows::Win32::Graphics::Gdi::RDW_ALLCHILDREN
                | windows::Win32::Graphics::Gdi::RDW_FRAME,
        );
    }
}

pub use native_border_and_capture::{
    destroy_native_recording_border, hide_native_recording_border,
    set_native_recording_border_menu_handler, show_native_recording_border,
    sync_native_recording_border_menu_state, update_native_recording_border_color,
    Win32FastScreenCapturer,
};

mod native_border_and_capture {
    use crate::common::{
        NativeRecordingBorderAction, NativeRecordingBorderMenuState, PlatformError, PlatformResult,
        RgbaFrame,
    };
    use std::ffi::c_void;
    use std::mem;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
            Graphics::Gdi::{
                BeginPaint, BitBlt, CombineRgn, CreateCompatibleDC, CreateDIBSection,
                CreateRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect,
                GdiFlush, GetDC, InvalidateRect, ReleaseDC, SelectObject, SetWindowRgn,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HBRUSH, HDC,
                HGDIOBJ, PAINTSTRUCT, RGN_DIFF, SRCCOPY,
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, DispatchMessageW, DrawIconEx, GetCursorInfo, GetCursorPos,
                GetIconInfo, GetMessageW, LoadCursorW, PostMessageW, RegisterClassExW, SetCursor,
                SetForegroundWindow, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
                SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, CURSORINFO,
                CURSOR_SHOWING, DI_NORMAL, HICON, HMENU, HTCLIENT, HWND_TOPMOST, ICONINFO,
                IDC_HAND, LWA_ALPHA, MA_NOACTIVATE, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
                SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, TPM_NONOTIFY,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_ERASEBKGND,
                WM_MOUSEACTIVATE, WM_NCHITTEST, WM_NULL, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
                WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            },
        },
    };

    const WM_APP_SYNC_BORDER: u32 = WM_APP + 1;
    const WM_APP_DESTROY_BORDER: u32 = WM_APP + 2;

    const CMD_STOP: usize = 1001;
    const CMD_TOGGLE_PAUSE: usize = 1002;
    const CMD_RESTART: usize = 1003;
    const CMD_ADD_MARKER: usize = 1004;
    const CMD_TOGGLE_MIC: usize = 1005;
    const CMD_TOGGLE_BAR: usize = 1006;
    const CMD_TOGGLE_CAMERA: usize = 1007;
    const CMD_TOGGLE_TELEPROMPTER: usize = 1008;
    const CMD_CANCEL: usize = 1009;

    type BorderActionHandler = Arc<dyn Fn(NativeRecordingBorderAction) + Send + Sync>;

    #[derive(Debug, Clone, Copy)]
    struct NativeBorderDesired {
        visible: bool,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        stroke_px: i32,
        color_rgb: u32,
    }

    static BORDER_STATE: Mutex<NativeBorderDesired> = Mutex::new(NativeBorderDesired {
        visible: false,
        x: 0,
        y: 0,
        width: 320,
        height: 200,
        stroke_px: 4,
        color_rgb: 0xEF4444,
    });
    static BORDER_MENU_STATE: Mutex<Option<NativeRecordingBorderMenuState>> = Mutex::new(None);
    static BORDER_ACTION_HANDLER: Mutex<Option<BorderActionHandler>> = Mutex::new(None);
    static BORDER_HWND: AtomicIsize = AtomicIsize::new(0);
    static BORDER_INIT_LOCK: Mutex<()> = Mutex::new(());

    /// Registers a callback executed whenever the user selects an action from the red border
    /// right-click context menu during region recording.
    pub fn set_native_recording_border_menu_handler(handler: BorderActionHandler) {
        if let Ok(mut guard) = BORDER_ACTION_HANDLER.lock() {
            *guard = Some(handler);
        }
    }

    /// Updates dynamic menu labels (Pause/Resume, Show/Hide bar, Mic mute, etc.) for the red border.
    pub fn sync_native_recording_border_menu_state(state: NativeRecordingBorderMenuState) {
        if let Ok(mut guard) = BORDER_MENU_STATE.lock() {
            *guard = Some(state);
        }
    }

    fn to_wide_null(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn append_menu_label(hmenu: HMENU, cmd_id: usize, text: &str, disabled: bool) {
        let wide = to_wide_null(text);
        let flags = if disabled {
            MF_STRING | MF_GRAYED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(hmenu, flags, cmd_id, PCWSTR(wide.as_ptr()));
    }

    unsafe fn show_border_context_menu(hwnd: HWND) {
        let menu_state = BORDER_MENU_STATE
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_default();

        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };

        let labels = crate::common::border_menu_labels(&menu_state);
        let mode = menu_state.mode.as_str();
        if mode == "gif" {
            append_menu_label(hmenu, CMD_STOP, &labels.gif_stop, false);
            append_menu_label(hmenu, CMD_TOGGLE_PAUSE, &labels.gif_toggle_pause, false);
            append_menu_label(hmenu, CMD_TOGGLE_BAR, &labels.gif_toggle_bar, false);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            append_menu_label(hmenu, CMD_CANCEL, &labels.gif_cancel, false);
        } else if mode == "scroll" {
            append_menu_label(hmenu, CMD_STOP, &labels.scroll_stop, false);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            append_menu_label(hmenu, CMD_CANCEL, &labels.scroll_cancel, false);
        } else {
            append_menu_label(hmenu, CMD_STOP, &labels.video_stop, false);
            append_menu_label(hmenu, CMD_TOGGLE_PAUSE, &labels.video_toggle_pause, false);
            append_menu_label(hmenu, CMD_RESTART, &labels.video_restart, false);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            append_menu_label(
                hmenu,
                CMD_ADD_MARKER,
                &labels.video_add_marker,
                menu_state.paused,
            );
            if menu_state.mic_enabled {
                append_menu_label(hmenu, CMD_TOGGLE_MIC, &labels.video_toggle_mic, false);
            }
            append_menu_label(hmenu, CMD_TOGGLE_BAR, &labels.video_toggle_bar, false);
            append_menu_label(hmenu, CMD_TOGGLE_CAMERA, &labels.video_toggle_camera, false);
            append_menu_label(
                hmenu,
                CMD_TOGGLE_TELEPROMPTER,
                &labels.video_toggle_teleprompter,
                false,
            );
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            append_menu_label(hmenu, CMD_CANCEL, &labels.video_cancel, false);
        }

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            hmenu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(hmenu);

        let action = match chosen.0 as usize {
            CMD_STOP => Some(NativeRecordingBorderAction::Stop),
            CMD_TOGGLE_PAUSE => Some(NativeRecordingBorderAction::TogglePause),
            CMD_RESTART => Some(NativeRecordingBorderAction::Restart),
            CMD_ADD_MARKER => Some(NativeRecordingBorderAction::AddMarker),
            CMD_TOGGLE_MIC => Some(NativeRecordingBorderAction::ToggleMicMute),
            CMD_TOGGLE_BAR => Some(NativeRecordingBorderAction::ToggleControlBar),
            CMD_TOGGLE_CAMERA => Some(NativeRecordingBorderAction::ToggleCameraBubble),
            CMD_TOGGLE_TELEPROMPTER => Some(NativeRecordingBorderAction::ToggleTeleprompter),
            CMD_CANCEL => Some(NativeRecordingBorderAction::Cancel),
            _ => None,
        };

        if let Some(act) = action {
            let cb = BORDER_ACTION_HANDLER.lock().ok().and_then(|g| g.clone());
            if let Some(handler) = cb {
                handler(act);
            }
        }
    }

    #[inline]
    fn rgb_to_colorref(rgb: u32) -> COLORREF {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        COLORREF(r | (g << 8) | (b << 16))
    }

    unsafe fn apply_desired_border(hwnd: HWND) {
        let desired = *BORDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if !desired.visible || desired.width < 8 || desired.height < 8 {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let w = desired.width;
        let h = desired.height;
        let stroke = desired.stroke_px.clamp(2, (w.min(h) / 3).max(2));

        // Hide briefly before resizing + applying the hollow SetWindowRgn so the solid rectangle
        // is never visible for even a single compositor frame.
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            desired.x,
            desired.y,
            w,
            h,
            SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );

        let outer = CreateRectRgn(0, 0, w, h);
        let inner = CreateRectRgn(stroke, stroke, (w - stroke).max(stroke), (h - stroke).max(stroke));
        if !outer.is_invalid() && !inner.is_invalid() {
            let _ = CombineRgn(outer, outer, inner, RGN_DIFF);
            let _ = DeleteObject(HGDIOBJ(inner.0));
            // On success, Windows takes ownership of `outer`; only delete if SetWindowRgn fails.
            if SetWindowRgn(hwnd, outer, false) == 0 {
                let _ = DeleteObject(HGDIOBJ(outer.0));
            }
        } else {
            if !outer.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(outer.0));
            }
            if !inner.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(inner.0));
            }
        }

        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            desired.x,
            desired.y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(hwnd, None, true);
    }

    unsafe extern "system" fn border_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            // SetWindowRgn(RGN_DIFF) physically excludes the entire recorded interior at the OS
            // kernel level so every click/drag/scroll inside the recording area passes through
            // natively; ONLY the exterior red perimeter ring itself receives HTCLIENT + right-click.
            WM_NCHITTEST => LRESULT(HTCLIENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                if let Ok(cur) = LoadCursorW(HINSTANCE::default(), IDC_HAND) {
                    let _ = SetCursor(cur);
                }
                LRESULT(1)
            }
            WM_RBUTTONDOWN => LRESULT(0),
            WM_RBUTTONUP => {
                show_border_context_menu(hwnd);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_invalid() {
                    let color_rgb = BORDER_STATE
                        .lock()
                        .map(|s| s.color_rgb)
                        .unwrap_or(0xEF4444);
                    let brush = CreateSolidBrush(rgb_to_colorref(color_rgb));
                    if !brush.is_invalid() {
                        let _ = FillRect(hdc, &ps.rcPaint, brush);
                        let _ = DeleteObject(HGDIOBJ(brush.0));
                    }
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_APP_SYNC_BORDER => {
                apply_desired_border(hwnd);
                LRESULT(0)
            }
            WM_APP_DESTROY_BORDER => {
                BORDER_HWND.store(0, Ordering::SeqCst);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn ensure_native_border_hwnd() -> Option<HWND> {
        let existing = BORDER_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            return Some(HWND(existing as *mut c_void));
        }
        let _guard = BORDER_INIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let recheck = BORDER_HWND.load(Ordering::SeqCst);
        if recheck != 0 {
            return Some(HWND(recheck as *mut c_void));
        }

        let (tx, rx) = mpsc::sync_channel::<isize>(1);
        let spawned = thread::Builder::new()
            .name("pinshot-win-border".to_string())
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
                let hinst = HINSTANCE(hinstance.0);
                let class_name = w!("PinShotHollowRecordingBorderWnd");
                let wc = WNDCLASSEXW {
                    cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(border_wnd_proc),
                    hInstance: hinst,
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);

                let ex_style =
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
                let Ok(hwnd) = CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("PinShot Native Recording Border"),
                    WS_POPUP,
                    0,
                    0,
                    320,
                    200,
                    HWND::default(),
                    HMENU::default(),
                    hinst,
                    None,
                ) else {
                    let _ = tx.send(0);
                    return;
                };

                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 228, LWA_ALPHA);
                let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                let raw = hwnd.0 as isize;
                BORDER_HWND.store(raw, Ordering::SeqCst);
                let _ = tx.send(raw);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                    if BORDER_HWND.load(Ordering::SeqCst) == 0 {
                        break;
                    }
                }
            });

        if spawned.is_err() {
            return None;
        }
        let raw = rx.recv().unwrap_or(0);
        if raw == 0 {
            None
        } else {
            Some(HWND(raw as *mut c_void))
        }
    }

    /// Displays a pure native Win32 hollow-region exterior border (`SetWindowRgn(RGN_DIFF)`)
    /// strictly outside the recorded area: zero WebView2, zero interior pixels (100% click-through
    /// and impossible to turn black), and excluded from screen capture via `WDA_EXCLUDEFROMCAPTURE`.
    pub fn show_native_recording_border(
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        stroke_px: u32,
        color_rgb: u32,
    ) -> bool {
        if width < 8 || height < 8 {
            return false;
        }
        {
            let mut st = BORDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
            st.visible = true;
            st.x = x;
            st.y = y;
            st.width = i32::try_from(width).unwrap_or(1920);
            st.height = i32::try_from(height).unwrap_or(1080);
            st.stroke_px = i32::try_from(stroke_px.clamp(2, 16)).unwrap_or(3);
            st.color_rgb = color_rgb;
        }
        let Some(hwnd) = ensure_native_border_hwnd() else {
            return false;
        };
        unsafe { PostMessageW(hwnd, WM_APP_SYNC_BORDER, WPARAM(0), LPARAM(0)).is_ok() }
    }

    /// Updates the stroke color of the active native hollow border (e.g., red -> amber on pause).
    pub fn update_native_recording_border_color(color_rgb: u32) -> bool {
        let was_visible = {
            let mut st = BORDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
            st.color_rgb = color_rgb;
            st.visible
        };
        if !was_visible {
            return true;
        }
        let raw = BORDER_HWND.load(Ordering::SeqCst);
        if raw == 0 {
            return false;
        }
        let hwnd = HWND(raw as *mut c_void);
        unsafe { InvalidateRect(hwnd, None, true).as_bool() }
    }

    /// Hides the native hollow recording border without destroying its idle-sleeping message thread.
    pub fn hide_native_recording_border() -> bool {
        {
            let mut st = BORDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
            st.visible = false;
        }
        let raw = BORDER_HWND.load(Ordering::SeqCst);
        if raw == 0 {
            return true;
        }
        let hwnd = HWND(raw as *mut c_void);
        unsafe { PostMessageW(hwnd, WM_APP_SYNC_BORDER, WPARAM(0), LPARAM(0)).is_ok() }
    }

    /// Destroys the native hollow border window cleanly on process shutdown.
    pub fn destroy_native_recording_border() {
        {
            let mut st = BORDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
            st.visible = false;
        }
        let raw = BORDER_HWND.load(Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut c_void);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_DESTROY_BORDER, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Persistent zero-churn Win32 GDI `CreateDIBSection` capturer for 30–60 FPS MP4/GIF recording.
    ///
    /// Compared to per-frame `xcap::Monitor::all() + capture_image() + crop_rgba()`:
    /// - Resolves target coordinates once (zero per-frame monitor enumeration)
    /// - Captures strictly `(width × height)` instead of the entire 2K/4K display
    /// - Reuses a single `HDC` + top-down 32-bit BGRA `HBITMAP` mapped directly into CPU memory
    ///   (zero per-frame GDI allocations, zero `GetDIBits` copies, zero BGRA↔RGBA double swizzle)
    pub struct Win32FastScreenCapturer {
        screen_dc: HDC,
        mem_dc: HDC,
        bitmap: HBITMAP,
        old_obj: HGDIOBJ,
        bits_ptr: *const u8,
        byte_len: usize,
        abs_x: i32,
        abs_y: i32,
        width: u32,
        height: u32,
        draw_cursor: bool,
    }

    impl Win32FastScreenCapturer {
        pub fn new(
            abs_x: i32,
            abs_y: i32,
            width: u32,
            height: u32,
            draw_cursor: bool,
        ) -> PlatformResult<Self> {
            let w = width.max(2);
            let h = height.max(2);
            let byte_len = (w as usize)
                .checked_mul(h as usize)
                .and_then(|px| px.checked_mul(4))
                .ok_or_else(|| PlatformError::Capture("capture dimensions overflow".to_string()))?;

            unsafe {
                let screen_dc = GetDC(HWND::default());
                if screen_dc.is_invalid() {
                    return Err(PlatformError::Capture("GetDC(NULL) failed".to_string()));
                }
                let mem_dc = CreateCompatibleDC(screen_dc);
                if mem_dc.is_invalid() {
                    let _ = ReleaseDC(HWND::default(), screen_dc);
                    return Err(PlatformError::Capture("CreateCompatibleDC failed".to_string()));
                }

                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w as i32,
                        biHeight: -(h as i32), // top-down BGRA directly compatible with MFVideoFormat_RGB32
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        biSizeImage: byte_len as u32,
                        ..Default::default()
                    },
                    ..Default::default()
                };

                let mut bits: *mut c_void = std::ptr::null_mut();
                let bitmap = match CreateDIBSection(
                    mem_dc,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut bits,
                    HANDLE::default(),
                    0,
                ) {
                    Ok(bmp) if !bmp.is_invalid() && !bits.is_null() => bmp,
                    Ok(bmp) => {
                        if !bmp.is_invalid() {
                            let _ = DeleteObject(HGDIOBJ(bmp.0));
                        }
                        let _ = DeleteDC(mem_dc);
                        let _ = ReleaseDC(HWND::default(), screen_dc);
                        return Err(PlatformError::Capture(
                            "CreateDIBSection returned null pixel pointer".to_string(),
                        ));
                    }
                    Err(err) => {
                        let _ = DeleteDC(mem_dc);
                        let _ = ReleaseDC(HWND::default(), screen_dc);
                        return Err(PlatformError::Capture(format!(
                            "CreateDIBSection failed: {err}"
                        )));
                    }
                };

                let old_obj = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
                Ok(Self {
                    screen_dc,
                    mem_dc,
                    bitmap,
                    old_obj,
                    bits_ptr: bits.cast::<u8>(),
                    byte_len,
                    abs_x,
                    abs_y,
                    width: w,
                    height: h,
                    draw_cursor,
                })
            }
        }

        pub fn width(&self) -> u32 {
            self.width
        }

        pub fn height(&self) -> u32 {
            self.height
        }

        /// Captures the locked screen region into the persistent top-down BGRA DIB buffer with
        /// zero heap allocations.
        pub fn capture_bgra(&mut self) -> PlatformResult<&[u8]> {
            unsafe {
                BitBlt(
                    self.mem_dc,
                    0,
                    0,
                    self.width as i32,
                    self.height as i32,
                    self.screen_dc,
                    self.abs_x,
                    self.abs_y,
                    SRCCOPY,
                )
                .map_err(|e| PlatformError::Capture(format!("BitBlt failed: {e}")))?;

                if self.draw_cursor {
                    self.overlay_live_cursor();
                }

                let _ = GdiFlush();
                Ok(std::slice::from_raw_parts(self.bits_ptr, self.byte_len))
            }
        }

        /// Captures the locked region as an owned `RgbaFrame` (used by region GIF recording).
        pub fn capture_rgba(&mut self) -> PlatformResult<RgbaFrame> {
            let w = self.width;
            let h = self.height;
            let bgra = self.capture_bgra()?;
            let mut rgba = vec![0u8; bgra.len()];
            for (src, dst) in bgra
                .as_chunks::<4>()
                .0
                .iter()
                .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            }
            RgbaFrame::new(w, h, rgba)
        }

        unsafe fn overlay_live_cursor(&self) {
            let mut ci = CURSORINFO {
                cbSize: mem::size_of::<CURSORINFO>() as u32,
                ..Default::default()
            };
            if GetCursorInfo(&mut ci).is_err()
                || (ci.flags.0 & CURSOR_SHOWING.0) == 0
                || ci.hCursor.is_invalid()
            {
                return;
            }
            let rel_x = ci.ptScreenPos.x - self.abs_x;
            let rel_y = ci.ptScreenPos.y - self.abs_y;
            if rel_x < -64
                || rel_y < -64
                || rel_x > (self.width as i32) + 64
                || rel_y > (self.height as i32) + 64
            {
                return;
            }

            let hicon = HICON(ci.hCursor.0);
            let mut icon_info = ICONINFO::default();
            let (hot_x, hot_y) = if GetIconInfo(hicon, &mut icon_info).is_ok() {
                let hx = icon_info.xHotspot as i32;
                let hy = icon_info.yHotspot as i32;
                if !icon_info.hbmMask.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
                }
                if !icon_info.hbmColor.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
                }
                (hx, hy)
            } else {
                (0, 0)
            };

            let _ = DrawIconEx(
                self.mem_dc,
                rel_x - hot_x,
                rel_y - hot_y,
                hicon,
                0,
                0,
                0,
                HBRUSH::default(),
                DI_NORMAL,
            );
        }
    }

    impl Drop for Win32FastScreenCapturer {
        fn drop(&mut self) {
            unsafe {
                if !self.mem_dc.is_invalid() {
                    if !self.old_obj.is_invalid() {
                        let _ = SelectObject(self.mem_dc, self.old_obj);
                    }
                    let _ = DeleteDC(self.mem_dc);
                }
                if !self.bitmap.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
                }
                if !self.screen_dc.is_invalid() {
                    let _ = ReleaseDC(HWND::default(), self.screen_dc);
                }
            }
        }
    }
}

/// Decodes any Windows Imaging Component (WIC) / WinRT supported photo format (HEIC/HEIF, AVIF,
/// Camera RAW CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2, JPEG-XR, WebP, TIFF, BMP, GIF, ICO, JPEG, PNG)
/// into straight sRGB RGBA8 with automatic EXIF orientation and ICC color management.
pub fn decode_image_bytes_native(
    bytes: &[u8],
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32, u32)> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("empty image buffer".to_string()));
    }
    let _com = ComMtaGuard::enter();
    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| PlatformError::Image(format!("InMemoryRandomAccessStream failed: {e}")))?;
    let out_stream = stream
        .GetOutputStreamAt(0)
        .map_err(|e| PlatformError::Image(format!("GetOutputStreamAt failed: {e}")))?;
    let writer = DataWriter::CreateDataWriter(&out_stream)
        .map_err(|e| PlatformError::Image(format!("DataWriter::CreateDataWriter failed: {e}")))?;
    writer
        .WriteBytes(bytes)
        .map_err(|e| PlatformError::Image(format!("DataWriter::WriteBytes failed: {e}")))?;
    writer
        .StoreAsync()
        .map_err(|e| PlatformError::Image(format!("DataWriter::StoreAsync failed: {e}")))?
        .get()
        .map_err(|e| PlatformError::Image(format!("DataWriter::StoreAsync::get failed: {e}")))?;
    if let Ok(flush_op) = writer.FlushAsync() {
        let _ = flush_op.get();
    }
    let _ = writer.DetachStream();
    stream
        .Seek(0)
        .map_err(|e| PlatformError::Image(format!("stream.Seek(0) failed: {e}")))?;

    let ras: IRandomAccessStream = stream
        .cast()
        .map_err(|e| PlatformError::Image(format!("IRandomAccessStream cast failed: {e}")))?;
    let decoder = BitmapDecoder::CreateAsync(&ras)
        .map_err(|e| PlatformError::Image(format!("BitmapDecoder::CreateAsync failed: {e}")))?
        .get()
        .map_err(|e| PlatformError::Image(format!("Windows WIC 无法解码此照片格式: {e}")))?;

    let raw_w = decoder
        .PixelWidth()
        .map_err(|e| PlatformError::Image(format!("PixelWidth failed: {e}")))?;
    let raw_h = decoder
        .PixelHeight()
        .map_err(|e| PlatformError::Image(format!("PixelHeight failed: {e}")))?;
    let oriented_w = decoder.OrientedPixelWidth().unwrap_or(raw_w);
    let oriented_h = decoder.OrientedPixelHeight().unwrap_or(raw_h);
    if raw_w == 0 || raw_h == 0 || oriented_w == 0 || oriented_h == 0 {
        return Err(PlatformError::Image("decoded image has zero dimensions".to_string()));
    }

    let safe_max = max_dim.max(256);
    let transform = BitmapTransform::new()
        .map_err(|e| PlatformError::Image(format!("BitmapTransform::new failed: {e}")))?;
    let (expected_w, expected_h) = if raw_w > safe_max || raw_h > safe_max {
        let scale = f64::from(safe_max) / f64::from(raw_w.max(raw_h));
        let sw = ((f64::from(raw_w) * scale).round() as u32).max(1);
        let sh = ((f64::from(raw_h) * scale).round() as u32).max(1);
        let _ = transform.SetScaledWidth(sw);
        let _ = transform.SetScaledHeight(sh);
        let _ = transform.SetInterpolationMode(BitmapInterpolationMode::Fant);
        let swapped = raw_w != raw_h && oriented_w == raw_h && oriented_h == raw_w;
        if swapped {
            (sh, sw)
        } else {
            (sw, sh)
        }
    } else {
        (oriented_w, oriented_h)
    };

    let pixel_data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )
        .map_err(|e| PlatformError::Image(format!("GetPixelDataTransformedAsync failed: {e}")))?
        .get()
        .map_err(|e| PlatformError::Image(format!("GetPixelDataTransformedAsync::get failed: {e}")))?;

    let com_bytes = pixel_data
        .DetachPixelData()
        .map_err(|e| PlatformError::Image(format!("DetachPixelData failed: {e}")))?;
    let rgba = com_bytes.to_vec();

    let (final_w, final_h) = if (expected_w as usize)
        .saturating_mul(expected_h as usize)
        .saturating_mul(4)
        == rgba.len()
    {
        (expected_w, expected_h)
    } else if (expected_h as usize)
        .saturating_mul(expected_w as usize)
        .saturating_mul(4)
        == rgba.len()
    {
        (expected_h, expected_w)
    } else {
        return Err(PlatformError::Image(format!(
            "WIC decoded buffer length {} mismatches {}x{}",
            rgba.len(),
            expected_w,
            expected_h
        )));
    };

    let frame = RgbaFrame::new(final_w, final_h, rgba)?;
    Ok((frame, oriented_w, oriented_h))
}

#[repr(C)]
struct ShFileOpStructW {
    hwnd: isize,
    w_func: u32,
    p_from: *const u16,
    p_to: *const u16,
    f_flags: u16,
    f_any_operations_aborted: i32,
    h_name_mappings: *mut std::ffi::c_void,
    lpsz_progress_title: *const u16,
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut std::ffi::c_void,
        f_win_ini: u32,
    ) -> i32;
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
    fn FindWindowExW(
        hwnd_parent: isize,
        hwnd_child_after: isize,
        lpsz_class: *const u16,
        lpsz_window: *const u16,
    ) -> isize;
}

fn find_desktop_shell_def_view() -> isize {
    use std::os::windows::ffi::OsStrExt;
    let to_wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let progman_cls = to_wide("Progman");
    let worker_cls = to_wide("WorkerW");
    let def_view_cls = to_wide("SHELLDLL_DefView");

    unsafe {
        let progman = FindWindowW(progman_cls.as_ptr(), ptr::null());
        if progman != 0 {
            let child = FindWindowExW(progman, 0, def_view_cls.as_ptr(), ptr::null());
            if child != 0 {
                return child;
            }
        }
        let mut worker = 0isize;
        loop {
            worker = FindWindowExW(0, worker, worker_cls.as_ptr(), ptr::null());
            if worker == 0 {
                break;
            }
            let child = FindWindowExW(worker, 0, def_view_cls.as_ptr(), ptr::null());
            if child != 0 {
                return child;
            }
        }
    }
    0
}

/// Returns whether Windows desktop icons (`SHELLDLL_DefView`) are currently hidden.
pub fn are_desktop_icons_hidden() -> bool {
    let view = find_desktop_shell_def_view();
    if view == 0 {
        return false;
    }
    unsafe { IsWindowVisible(view) == 0 }
}

/// Instantly hides or reveals Windows desktop icons without restarting Explorer.
pub fn set_desktop_icons_hidden(hidden: bool) -> PlatformResult<bool> {
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    let view = find_desktop_shell_def_view();
    if view == 0 {
        return Err(PlatformError::Image(
            "未找到系统桌面图标图层，无法切换显示状态".to_string(),
        ));
    }
    unsafe {
        let _ = ShowWindow(view, if hidden { SW_HIDE } else { SW_SHOW });
    }
    Ok(are_desktop_icons_hidden())
}

#[link(name = "shell32")]
extern "system" {
    fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
}

/// Sets the Windows desktop wallpaper to `path` via `SystemParametersInfoW(SPI_SETDESKWALLPAPER)`.
pub fn set_desktop_wallpaper(path: &std::path::Path) -> PlatformResult<()> {
    use std::os::windows::ffi::OsStrExt;
    const SPI_SETDESKWALLPAPER: u32 = 0x0014;
    const SPIF_UPDATEINIFILE: u32 = 0x01;
    const SPIF_SENDCHANGE: u32 = 0x02;

    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("壁纸图片路径无效: {e}")))?;
    // Strip extended `\\?\` prefix because SystemParametersInfoW rejects verbatim prefixes on older shells.
    let clean_str = canonical.to_string_lossy();
    let stripped = clean_str.strip_prefix(r"\\?\").unwrap_or(&clean_str);
    let mut wide: Vec<u16> = std::ffi::OsStr::new(stripped).encode_wide().collect();
    wide.push(0);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide.as_mut_ptr().cast(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        return Err(PlatformError::Image("调用系统壁纸接口失败".to_string()));
    }
    Ok(())
}

/// Moves a local file safely into the Windows Recycle Bin (`FO_DELETE` + `FOF_ALLOWUNDO`).
pub fn move_file_to_trash(path: &std::path::Path) -> PlatformResult<()> {
    use std::os::windows::ffi::OsStrExt;
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("目标文件不存在或无法访问: {e}")))?;
    let clean_str = canonical.to_string_lossy();
    let stripped = clean_str.strip_prefix(r"\\?\").unwrap_or(&clean_str);
    // SHFileOperationW requires a double-null-terminated UTF-16 string.
    let mut wide: Vec<u16> = std::ffi::OsStr::new(stripped).encode_wide().collect();
    wide.push(0);
    wide.push(0);

    let mut op = ShFileOpStructW {
        hwnd: 0,
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: ptr::null_mut(),
        lpsz_progress_title: ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 || op.f_any_operations_aborted != 0 {
        return Err(PlatformError::Image(format!(
            "移入回收站失败（错误码 {rc}），文件可能正在被其他程序占用"
        )));
    }
    Ok(())
}

// ============================================================================
// Native Win32 2-Axis Scroll Wheel Injection (MOUSEEVENTF_WHEEL + MOUSEEVENTF_HWHEEL)
// & Cross-Monitor Spanning Virtual Desktop Capture
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
struct WinMouseInputData {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WinMouseInputEvent {
    input_type: u32,
    mi: WinMouseInputData,
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const WinMouseInputEvent, cb_size: i32) -> u32;
}

/// Injects native Win32 vertical (`MOUSEEVENTF_WHEEL`) and/or horizontal (`MOUSEEVENTF_HWHEEL`)
/// mouse-wheel events matching macOS 2-axis `CGEventCreateScrollWheelEvent` semantics:
/// - `vertical_down_notches`: positive scrolls downward
/// - `horizontal_right_notches`: positive scrolls rightward across wide tables
pub fn scroll_wheel_2axis(
    vertical_down_notches: i32,
    horizontal_right_notches: i32,
) -> PlatformResult<()> {
    const INPUT_MOUSE: u32 = 0;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_HWHEEL: u32 = 0x01000;
    const WHEEL_DELTA: i32 = 120;

    let v_step = vertical_down_notches.clamp(-24, 24);
    let h_step = horizontal_right_notches.clamp(-24, 24);
    let mut events: Vec<WinMouseInputEvent> = Vec::with_capacity(2);
    if v_step != 0 {
        let delta = (-v_step).saturating_mul(WHEEL_DELTA) as u32;
        events.push(WinMouseInputEvent {
            input_type: INPUT_MOUSE,
            mi: WinMouseInputData {
                dx: 0,
                dy: 0,
                mouse_data: delta,
                dw_flags: MOUSEEVENTF_WHEEL,
                time: 0,
                dw_extra_info: 0,
            },
        });
    }
    if h_step != 0 {
        let delta = h_step.saturating_mul(WHEEL_DELTA) as u32;
        events.push(WinMouseInputEvent {
            input_type: INPUT_MOUSE,
            mi: WinMouseInputData {
                dx: 0,
                dy: 0,
                mouse_data: delta,
                dw_flags: MOUSEEVENTF_HWHEEL,
                time: 0,
                dw_extra_info: 0,
            },
        });
    }
    if events.is_empty() {
        return Ok(());
    }
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<WinMouseInputEvent>() as i32,
        )
    };
    if sent == 0 {
        return Err(PlatformError::Input(
            "Win32 SendInput 注入滚轮事件被系统拦截（可能目标窗口为管理员权限）".to_string(),
        ));
    }
    Ok(())
}

/// Injects a native Win32 horizontal scroll wheel step (`MOUSEEVENTF_HWHEEL`).
pub fn scroll_wheel_horizontal(right_notches: i32) -> PlatformResult<()> {
    scroll_wheel_2axis(0, right_notches)
}

/// Captures every connected Windows monitor and composites them at exact physical pixel positions
/// into a single union bounding rectangle `(min_x, min_y, total_w, total_h)` for cross-monitor capture.
pub fn capture_virtual_desktop_all_monitors() -> PlatformResult<(DisplayTargetInfo, RgbaFrame)> {
    let monitors = xcap::Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    if monitors.is_empty() {
        return Err(PlatformError::Capture("未检测到任何活动显示器".to_string()));
    }

    let mut tiles: Vec<(i32, i32, f64, bool, RgbaFrame)> = Vec::with_capacity(monitors.len());
    for m in &monitors {
        let img = m
            .capture_image()
            .map_err(|e| PlatformError::Capture(format!("跨屏捕获显示器失败: {e}")))?;
        let mx = m.x().unwrap_or(0);
        let my = m.y().unwrap_or(0);
        let scale = f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5);
        let primary = m.is_primary().unwrap_or(false);
        let frame = RgbaFrame::new(img.width(), img.height(), img.into_raw())?;
        tiles.push((mx, my, scale, primary, frame));
    }

    let min_x = tiles.iter().map(|t| t.0).min().unwrap_or(0);
    let min_y = tiles.iter().map(|t| t.1).min().unwrap_or(0);
    let max_x = tiles
        .iter()
        .map(|t| t.0.saturating_add(t.4.width as i32))
        .max()
        .unwrap_or(1);
    let max_y = tiles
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

    for (ox, oy, _, _, tile) in &tiles {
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

    let primary_scale = tiles
        .iter()
        .find(|t| t.3)
        .or_else(|| tiles.first())
        .map(|t| t.2)
        .unwrap_or(1.0);
    let info = DisplayTargetInfo {
        display_id: u32::MAX,
        name: format!("跨显示器联合桌面 ({} 屏 · {}×{})", tiles.len(), total_w, total_h),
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
