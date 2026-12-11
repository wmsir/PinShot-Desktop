use crate::common::{
    build_win32_cf_dib_bytes, compute_ocr_downscale_dims, compute_ocr_vertical_bands,
    copy_rgba_to_clipboard_arboard, copy_text_to_clipboard_arboard, crop_rgba,
    encode_rgba_png_fast, merge_tiled_ocr_blocks, now_epoch_ms, rescale_ocr_bounds,
    resize_rgba_bilinear_platform, PlatformError, PlatformResult, RgbaFrame,
};
use crate::PlatformPermissions;
use pinshot_core::types::{OcrResultData, OcrTextBlock, RectArea};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};
use windows::{
    core::{w, PWSTR},
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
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
                AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::{
            BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowTextW,
            GetWindowThreadProcessId, SetCursorPos, SetForegroundWindow, SetWindowDisplayAffinity,
            WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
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
pub fn set_window_excluded_from_capture(hwnd_raw: isize, excluded: bool) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    let affinity = if excluded {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe { SetWindowDisplayAffinity(hwnd, affinity).is_ok() }
}

/// Aggressively activates and focuses a Win32 top-level window so keyboard & CJK IME events
/// reach WebView2 inputs (such as inline text annotation) even when triggered from a global
/// hotkey or after hiding the dashboard window.
pub fn force_window_foreground(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        if SetForegroundWindow(hwnd).as_bool() {
            let _ = BringWindowToTop(hwnd);
            return true;
        }
        let fg_hwnd = GetForegroundWindow();
        let current_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(hwnd, None);
        let fg_tid = if !fg_hwnd.0.is_null() {
            GetWindowThreadProcessId(fg_hwnd, None)
        } else {
            0
        };

        let mut attached_fg = false;
        let mut attached_target = false;
        if fg_tid != 0 && fg_tid != current_tid {
            attached_fg = AttachThreadInput(current_tid, fg_tid, true).as_bool();
        }
        if target_tid != 0 && target_tid != current_tid && target_tid != fg_tid {
            attached_target = AttachThreadInput(current_tid, target_tid, true).as_bool();
        }

        let _ = BringWindowToTop(hwnd);
        let focused = SetForegroundWindow(hwnd).as_bool();

        if attached_target {
            let _ = AttachThreadInput(current_tid, target_tid, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(current_tid, fg_tid, false);
        }
        focused
    }
}

/// Returns Windows's monotonic clipboard sequence number without opening/locking the clipboard.
pub fn clipboard_change_token() -> Option<u64> {
    let seq = unsafe { GetClipboardSequenceNumber() };
    Some(u64::from(seq))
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

fn recognize_single_rgba_band(
    engine: &OcrEngine,
    frame: &RgbaFrame,
    max_dim: u32,
    y_offset: u32,
) -> PlatformResult<(Vec<OcrTextBlock>, String)> {
    let (ocr_w, ocr_h) = compute_ocr_downscale_dims(frame.width, frame.height, max_dim);
    let owned_scaled;
    let ocr_frame: &RgbaFrame = if ocr_w != frame.width || ocr_h != frame.height {
        owned_scaled = resize_rgba_bilinear_platform(frame, ocr_w, ocr_h);
        &owned_scaled
    } else {
        frame
    };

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
    let y_off_i32 = i32::try_from(y_offset).unwrap_or(0);
    if let Ok(lines) = ocr_res.Lines() {
        for (idx, line) in lines.into_iter().enumerate() {
            let text = line.Text().map(|h| h.to_string()).unwrap_or_default();
            if text.trim().is_empty() {
                continue;
            }
            let raw_bounds = compute_line_bounds(&line, ocr_frame.width, ocr_frame.height);
            let mut bounds = rescale_ocr_bounds(
                raw_bounds,
                ocr_frame.width,
                ocr_frame.height,
                frame.width,
                frame.height,
            );
            bounds.y = bounds.y.saturating_add(y_off_i32);
            blocks.push(OcrTextBlock {
                id: format!("win_ocr_{idx}"),
                text,
                bounds,
                confidence: 0.96,
            });
        }
    }

    let fallback_text = ocr_res.Text().map(|h| h.to_string()).unwrap_or_default();
    Ok((blocks, fallback_text))
}

/// Runs 0-MB native offline Windows OCR (`Windows.Media.Ocr.OcrEngine`) directly from RGBA pixels.
/// Automatically initializes COM MTA on worker threads, tiles tall stitched long screenshots into
/// overlapping bands (`<= MaxImageDimension()`), and downscales oversized frames cleanly.
pub fn recognize_rgba_offline(frame: &RgbaFrame, source_frame_id: &str) -> PlatformResult<OcrResultData> {
    let _com = ComMtaGuard::enter();
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr("empty RGBA frame for Windows OCR".to_string()));
    }

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).max(256);
    let engine = create_windows_ocr_engine()?;
    let bands = compute_ocr_vertical_bands(frame.width, frame.height, max_dim);

    let (blocks, fallback_text) = if bands.len() <= 1 {
        recognize_single_rgba_band(&engine, frame, max_dim, 0)?
    } else {
        let mut all_blocks = Vec::new();
        let mut fallback_parts = Vec::new();
        for (band_y, band_h) in bands {
            let band_frame = crop_rgba(
                frame,
                RectArea {
                    x: 0,
                    y: i32::try_from(band_y).unwrap_or(0),
                    width: frame.width,
                    height: band_h,
                },
            )?;
            if let Ok((mut band_blocks, band_text)) =
                recognize_single_rgba_band(&engine, &band_frame, max_dim, band_y)
            {
                all_blocks.append(&mut band_blocks);
                if !band_text.trim().is_empty() {
                    fallback_parts.push(band_text);
                }
            }
        }
        (merge_tiled_ocr_blocks(all_blocks), fallback_parts.join("\n"))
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
        engine_name: "Windows.Media.Ocr (Native 0-MB)".to_string(),
        created_at: now_epoch_ms(),
    })
}

fn create_windows_ocr_engine() -> PlatformResult<OcrEngine> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in langs {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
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
