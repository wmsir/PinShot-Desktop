//! Cross-platform native file drag-out support for Quick Access cards.
//!
//! - Windows: OLE drag-and-drop (`OleInitialize` + `IDataObject` carrying `CF_HDROP` +
//!   `IEnumFORMATETC` + `IDropSource` + `DoDragDrop`), zero extra crates.
//! - macOS: Native AppKit `NSDraggingSession` drag-out with scaled thumbnail preview (falling
//!   back to pasteboard copy / Finder reveal only if a native drag session cannot be started).
//! - Linux: Exports RFC 2483 `text/uri-list` file URIs via `wl-copy` (Wayland) or
//!   `xclip`/`xsel` (X11) with a temp URI staging helper so files paste/drop cleanly into apps.

use crate::common::{PlatformError, PlatformResult};
use std::fmt::Write as _;
use std::path::Path;

/// Encodes a local path as an RFC 2483 `text/uri-list` entry (`file:///...\r\n`).
pub fn build_file_uri_list(file_path: &Path) -> PlatformResult<String> {
    let raw = file_path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PlatformError::Image("拖拽文件路径不能为空".to_string()));
    }
    let normalized = trimmed.replace('\\', "/");
    let mut encoded = String::with_capacity(normalized.len() + 16);
    encoded.push_str("file://");
    if !normalized.starts_with('/') {
        encoded.push('/');
    }
    for byte in normalized.as_bytes() {
        let b = *byte;
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_' | b'~' | b':') {
            encoded.push(b as char);
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    encoded.push_str("\r\n");
    Ok(encoded)
}

/// Builds a `CF_HDROP` payload (`DROPFILES` header followed by a UTF-16LE double-NUL-terminated
/// path string). Verbatim `\\?\` prefixes are stripped so drop targets accept the path cleanly.
pub fn build_cf_hdrop_bytes(file_path: &Path) -> PlatformResult<Vec<u8>> {
    let raw = file_path.to_string_lossy();
    let trimmed = raw.trim();
    let clean = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    if clean.is_empty() {
        return Err(PlatformError::Image("拖拽文件路径不能为空".to_string()));
    }

    let utf16: Vec<u16> = clean.encode_utf16().collect();
    // DROPFILES header is 20 bytes on both 32-bit and 64-bit Windows:
    //   pFiles: u32 (20)
    //   pt.x:   i32 (0)
    //   pt.y:   i32 (0)
    //   fNC:    i32 (0)
    //   fWide:  i32 (1 = UTF-16)
    const HEADER_BYTES: u32 = 20;
    let total_len = (HEADER_BYTES as usize)
        .checked_add((utf16.len() + 2).saturating_mul(2))
        .ok_or_else(|| PlatformError::Image("文件路径过长，无法发起拖拽".to_string()))?;

    let mut buf = Vec::with_capacity(total_len);
    buf.extend_from_slice(&HEADER_BYTES.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&1i32.to_le_bytes());
    for unit in utf16 {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    // Double NUL terminator marks the end of the CF_HDROP file list.
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    Ok(buf)
}

/// Initiates a native OS file drag operation for an existing local file.
pub fn start_native_file_drag(file_path: &Path) -> PlatformResult<()> {
    if !file_path.exists() || !file_path.is_file() {
        return Err(PlatformError::Image(
            "目标文件不存在或尚未保存，无法发起拖拽导出".to_string(),
        ));
    }

    #[cfg(target_os = "windows")]
    {
        let canonical = std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        let hdrop_bytes = build_cf_hdrop_bytes(&canonical)?;
        win_ole::run_ole_file_drag(&hdrop_bytes)
    }

    #[cfg(target_os = "macos")]
    {
        macos_drag::start_macos_file_drag(file_path)
    }

    #[cfg(target_os = "linux")]
    {
        linux_drag::start_linux_file_drag(file_path)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(PlatformError::Image(
            "当前系统暂不支持拖拽导出文件，请使用复制或保存".to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
mod linux_drag {
    use super::build_file_uri_list;
    use crate::common::{PlatformError, PlatformResult};
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    fn write_temp_uri_staging_file(uri_list: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join("pinshot-drag-uri");
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join("latest.uri-list");
        fs::write(&path, uri_list).ok()?;
        Some(path)
    }

    fn pipe_to_command(bin: &str, args: &[&str], payload: &[u8]) -> bool {
        let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let write_failed = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(payload).is_err());
        if write_failed {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        child.wait().is_ok_and(|s| s.success())
    }

    pub fn start_linux_file_drag(file_path: &Path) -> PlatformResult<()> {
        let canonical =
            fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        let uri_list = build_file_uri_list(&canonical)?;
        let _staged = write_temp_uri_staging_file(&uri_list);

        let is_wayland = std::env::var_os("WAYLAND_DISPLAY")
            .is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|v| v.eq_ignore_ascii_case("wayland"));

        if is_wayland
            && pipe_to_command("wl-copy", &["--type", "text/uri-list"], uri_list.as_bytes())
        {
            return Ok(());
        }

        // X11 clipboard text/uri-list via xclip (also works under XWayland)
        if pipe_to_command(
            "xclip",
            &["-selection", "clipboard", "-t", "text/uri-list", "-i"],
            uri_list.as_bytes(),
        ) {
            return Ok(());
        }

        // Wayland fallback when session env var wasn't explicitly set
        if !is_wayland
            && pipe_to_command("wl-copy", &["--type", "text/uri-list"], uri_list.as_bytes())
        {
            return Ok(());
        }

        // xsel fallback carrying clean file:// URI
        if pipe_to_command(
            "xsel",
            &["--clipboard", "--input"],
            uri_list.trim_end().as_bytes(),
        ) {
            return Ok(());
        }

        // Final fallback: reveal parent folder via xdg-open so user can drag directly
        if canonical
            .parent()
            .is_some_and(|parent| Command::new("xdg-open").arg(parent).spawn().is_ok())
        {
            return Ok(());
        }

        Err(PlatformError::Image(
            "未能导出文件 URI，请安装 wl-copy 或 xclip 后重试".to_string(),
        ))
    }
}

#[cfg(target_os = "macos")]
mod macos_drag {
    use crate::common::{PlatformError, PlatformResult};
    use std::ffi::{c_char, CStr, CString};
    use std::path::Path;
    use std::process::Command;

    extern "C" {
        fn pinshot_macos_start_file_drag(
            path_utf8: *const c_char,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> bool;
    }

    pub fn start_macos_file_drag(file_path: &Path) -> PlatformResult<()> {
        let canonical =
            std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        let path_str = canonical.to_string_lossy();

        // 1. Primary path: genuine native AppKit NSDraggingSession file drag-out
        let mut native_err = String::new();
        if let Ok(c_path) = CString::new(path_str.as_ref()) {
            let mut err_buf = [0 as c_char; 512];
            let ok = unsafe {
                pinshot_macos_start_file_drag(c_path.as_ptr(), err_buf.as_mut_ptr(), err_buf.len())
            };
            if ok {
                return Ok(());
            }
            native_err = unsafe {
                CStr::from_ptr(err_buf.as_ptr())
                    .to_string_lossy()
                    .trim()
                    .to_string()
            };
        }

        // 2. Fallback: copy file reference to pasteboard or reveal in Finder
        let escaped = path_str.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("set the clipboard to (POSIX file \"{escaped}\")");
        if let Ok(out) = Command::new("osascript").args(["-e", &script]).output() {
            if out.status.success() {
                return Ok(());
            }
        }
        let status = Command::new("open")
            .arg("-R")
            .arg(&canonical)
            .status()
            .map_err(|e| PlatformError::Image(format!("无法定位导出文件: {e}")))?;
        if status.success() {
            Ok(())
        } else if native_err.is_empty() {
            Err(PlatformError::Image(
                "未能启动文件导出，请使用复制或保存按钮".to_string(),
            ))
        } else {
            Err(PlatformError::Image(format!(
                "未能启动文件导出（{native_err}），请使用复制或保存按钮"
            )))
        }
    }
}

#[cfg(target_os = "windows")]
mod win_ole {
    use crate::common::{PlatformError, PlatformResult};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{fence, AtomicU32, Ordering};
    use windows::Win32::Foundation::GlobalFree;
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };

    type Hresult = i32;

    const S_OK: Hresult = 0;
    const S_FALSE: Hresult = 1;
    const E_NOTIMPL: Hresult = 0x8000_4001_u32 as i32;
    const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as i32;
    const E_POINTER: Hresult = 0x8000_4003_u32 as i32;
    const E_INVALIDARG: Hresult = 0x8007_0057_u32 as i32;
    const E_OUTOFMEMORY: Hresult = 0x8007_000E_u32 as i32;
    const RPC_E_CHANGED_MODE: Hresult = 0x8001_0106_u32 as i32;
    const OLE_E_ADVISENOTSUPPORTED: Hresult = 0x8004_0003_u32 as i32;
    const DV_E_FORMATETC: Hresult = 0x8004_0064_u32 as i32;
    const DV_E_LINDEX: Hresult = 0x8004_0068_u32 as i32;
    const DV_E_TYMED: Hresult = 0x8004_0069_u32 as i32;
    const DV_E_DVASPECT: Hresult = 0x8004_006B_u32 as i32;
    const DRAGDROP_S_DROP: Hresult = 0x0004_0100_u32 as i32;
    const DRAGDROP_S_CANCEL: Hresult = 0x0004_0101_u32 as i32;
    const DRAGDROP_S_USEDEFAULTCURSORS: Hresult = 0x0004_0102_u32 as i32;
    const DATA_S_SAMEFORMATETC: Hresult = 0x0004_0130_u32 as i32;

    const CF_HDROP: u16 = 15;
    const DVASPECT_CONTENT: u32 = 1;
    const TYMED_HGLOBAL: u32 = 1;
    const DATADIR_GET: u32 = 1;
    const DROPEFFECT_COPY: u32 = 1;
    const MK_LBUTTON: u32 = 0x0001;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct RawGuid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const IID_IUNKNOWN: RawGuid = RawGuid {
        data1: 0x0000_0000,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    const IID_IDATAOBJECT: RawGuid = RawGuid {
        data1: 0x0000_010E,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    const IID_IDROPSOURCE: RawGuid = RawGuid {
        data1: 0x0000_0121,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    const IID_IENUMFORMATETC: RawGuid = RawGuid {
        data1: 0x0000_0103,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RawFormatEtc {
        cf_format: u16,
        ptd: *mut c_void,
        dw_aspect: u32,
        lindex: i32,
        tymed: u32,
    }

    #[repr(C)]
    struct RawStgMedium {
        tymed: u32,
        data: *mut c_void,
        punk_for_release: *mut c_void,
    }

    #[link(name = "ole32")]
    extern "system" {
        fn OleInitialize(pv_reserved: *mut c_void) -> Hresult;
        fn OleUninitialize();
        fn DoDragDrop(
            p_data_obj: *mut c_void,
            p_drop_source: *mut c_void,
            dw_ok_effects: u32,
            pdw_effect: *mut u32,
        ) -> Hresult;
    }

    struct OleStaGuard;

    impl Drop for OleStaGuard {
        fn drop(&mut self) {
            unsafe {
                OleUninitialize();
            }
        }
    }

    // ---- IDropSource COM implementation ----

    #[repr(C)]
    struct DropSourceVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut *mut c_void) -> Hresult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        query_continue_drag: unsafe extern "system" fn(*mut c_void, i32, u32) -> Hresult,
        give_feedback: unsafe extern "system" fn(*mut c_void, u32) -> Hresult,
    }

    #[repr(C)]
    struct DropSourceObj {
        vtbl: *const DropSourceVtbl,
        ref_count: AtomicU32,
    }

    static DROP_SOURCE_VTBL: DropSourceVtbl = DropSourceVtbl {
        query_interface: ds_query_interface,
        add_ref: ds_add_ref,
        release: ds_release,
        query_continue_drag: ds_query_continue_drag,
        give_feedback: ds_give_feedback,
    };

    unsafe extern "system" fn ds_query_interface(
        this: *mut c_void,
        riid: *const RawGuid,
        ppv: *mut *mut c_void,
    ) -> Hresult {
        if ppv.is_null() {
            return E_POINTER;
        }
        if riid.is_null() {
            *ppv = ptr::null_mut();
            return E_INVALIDARG;
        }
        let iid = *riid;
        if iid == IID_IUNKNOWN || iid == IID_IDROPSOURCE {
            *ppv = this;
            ds_add_ref(this);
            S_OK
        } else {
            *ppv = ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn ds_add_ref(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<DropSourceObj>();
        obj.ref_count.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn ds_release(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<DropSourceObj>();
        let prev = obj.ref_count.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            fence(Ordering::Acquire);
            drop(Box::from_raw(this.cast::<DropSourceObj>()));
            0
        } else {
            prev.saturating_sub(1)
        }
    }

    unsafe extern "system" fn ds_query_continue_drag(
        _this: *mut c_void,
        escape_pressed: i32,
        grf_key_state: u32,
    ) -> Hresult {
        if escape_pressed != 0 {
            return DRAGDROP_S_CANCEL;
        }
        if (grf_key_state & MK_LBUTTON) == 0 {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    unsafe extern "system" fn ds_give_feedback(_this: *mut c_void, _dw_effect: u32) -> Hresult {
        DRAGDROP_S_USEDEFAULTCURSORS
    }

    // ---- IEnumFORMATETC COM implementation (single CF_HDROP entry) ----

    #[repr(C)]
    struct EnumFormatEtcVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut *mut c_void) -> Hresult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        next: unsafe extern "system" fn(*mut c_void, u32, *mut RawFormatEtc, *mut u32) -> Hresult,
        skip: unsafe extern "system" fn(*mut c_void, u32) -> Hresult,
        reset: unsafe extern "system" fn(*mut c_void) -> Hresult,
        clone: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult,
    }

    #[repr(C)]
    struct EnumFormatEtcObj {
        vtbl: *const EnumFormatEtcVtbl,
        ref_count: AtomicU32,
        index: AtomicU32,
    }

    static ENUM_FORMAT_ETC_VTBL: EnumFormatEtcVtbl = EnumFormatEtcVtbl {
        query_interface: ef_query_interface,
        add_ref: ef_add_ref,
        release: ef_release,
        next: ef_next,
        skip: ef_skip,
        reset: ef_reset,
        clone: ef_clone,
    };

    fn hdrop_format_etc() -> RawFormatEtc {
        RawFormatEtc {
            cf_format: CF_HDROP,
            ptd: ptr::null_mut(),
            dw_aspect: DVASPECT_CONTENT,
            lindex: -1,
            tymed: TYMED_HGLOBAL,
        }
    }

    fn alloc_enum_format_etc(start_index: u32) -> *mut c_void {
        let boxed = Box::new(EnumFormatEtcObj {
            vtbl: &ENUM_FORMAT_ETC_VTBL,
            ref_count: AtomicU32::new(1),
            index: AtomicU32::new(start_index),
        });
        Box::into_raw(boxed).cast::<c_void>()
    }

    unsafe extern "system" fn ef_query_interface(
        this: *mut c_void,
        riid: *const RawGuid,
        ppv: *mut *mut c_void,
    ) -> Hresult {
        if ppv.is_null() {
            return E_POINTER;
        }
        if riid.is_null() {
            *ppv = ptr::null_mut();
            return E_INVALIDARG;
        }
        let iid = *riid;
        if iid == IID_IUNKNOWN || iid == IID_IENUMFORMATETC {
            *ppv = this;
            ef_add_ref(this);
            S_OK
        } else {
            *ppv = ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn ef_add_ref(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<EnumFormatEtcObj>();
        obj.ref_count.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn ef_release(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<EnumFormatEtcObj>();
        let prev = obj.ref_count.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            fence(Ordering::Acquire);
            drop(Box::from_raw(this.cast::<EnumFormatEtcObj>()));
            0
        } else {
            prev.saturating_sub(1)
        }
    }

    unsafe extern "system" fn ef_next(
        this: *mut c_void,
        celt: u32,
        rgelt: *mut RawFormatEtc,
        pcelt_fetched: *mut u32,
    ) -> Hresult {
        if rgelt.is_null() {
            return E_POINTER;
        }
        if celt > 1 && pcelt_fetched.is_null() {
            return E_INVALIDARG;
        }
        let obj = &*this.cast::<EnumFormatEtcObj>();
        let cur = obj.index.load(Ordering::Relaxed);
        let fetched = if celt > 0 && cur == 0 {
            *rgelt = hdrop_format_etc();
            obj.index.store(1, Ordering::Relaxed);
            1
        } else {
            0
        };
        if !pcelt_fetched.is_null() {
            *pcelt_fetched = fetched;
        }
        if fetched == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    unsafe extern "system" fn ef_skip(this: *mut c_void, celt: u32) -> Hresult {
        let obj = &*this.cast::<EnumFormatEtcObj>();
        let cur = obj.index.load(Ordering::Relaxed);
        let next = cur.saturating_add(celt).min(1);
        obj.index.store(next, Ordering::Relaxed);
        if cur.saturating_add(celt) <= 1 {
            S_OK
        } else {
            S_FALSE
        }
    }

    unsafe extern "system" fn ef_reset(this: *mut c_void) -> Hresult {
        let obj = &*this.cast::<EnumFormatEtcObj>();
        obj.index.store(0, Ordering::Relaxed);
        S_OK
    }

    unsafe extern "system" fn ef_clone(this: *mut c_void, ppenum: *mut *mut c_void) -> Hresult {
        if ppenum.is_null() {
            return E_POINTER;
        }
        let obj = &*this.cast::<EnumFormatEtcObj>();
        let cur = obj.index.load(Ordering::Relaxed);
        *ppenum = alloc_enum_format_etc(cur);
        S_OK
    }

    // ---- IDataObject COM implementation (CF_HDROP via TYMED_HGLOBAL) ----

    #[repr(C)]
    struct DataObjectVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut *mut c_void) -> Hresult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_data:
            unsafe extern "system" fn(*mut c_void, *const RawFormatEtc, *mut RawStgMedium) -> Hresult,
        get_data_here:
            unsafe extern "system" fn(*mut c_void, *const RawFormatEtc, *mut RawStgMedium) -> Hresult,
        query_get_data: unsafe extern "system" fn(*mut c_void, *const RawFormatEtc) -> Hresult,
        get_canonical_format_etc: unsafe extern "system" fn(
            *mut c_void,
            *const RawFormatEtc,
            *mut RawFormatEtc,
        ) -> Hresult,
        set_data: unsafe extern "system" fn(
            *mut c_void,
            *const RawFormatEtc,
            *mut RawStgMedium,
            i32,
        ) -> Hresult,
        enum_format_etc: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> Hresult,
        d_advise: unsafe extern "system" fn(
            *mut c_void,
            *const RawFormatEtc,
            u32,
            *mut c_void,
            *mut u32,
        ) -> Hresult,
        d_unadvise: unsafe extern "system" fn(*mut c_void, u32) -> Hresult,
        enum_d_advise: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult,
    }

    #[repr(C)]
    struct DataObjectObj {
        vtbl: *const DataObjectVtbl,
        ref_count: AtomicU32,
        hdrop_bytes: Vec<u8>,
    }

    static DATA_OBJECT_VTBL: DataObjectVtbl = DataObjectVtbl {
        query_interface: do_query_interface,
        add_ref: do_add_ref,
        release: do_release,
        get_data: do_get_data,
        get_data_here: do_get_data_here,
        query_get_data: do_query_get_data,
        get_canonical_format_etc: do_get_canonical_format_etc,
        set_data: do_set_data,
        enum_format_etc: do_enum_format_etc,
        d_advise: do_d_advise,
        d_unadvise: do_d_unadvise,
        enum_d_advise: do_enum_d_advise,
    };

    fn validate_format_etc(fmt: &RawFormatEtc) -> Hresult {
        if fmt.cf_format != CF_HDROP {
            return DV_E_FORMATETC;
        }
        if (fmt.dw_aspect & DVASPECT_CONTENT) == 0 {
            return DV_E_DVASPECT;
        }
        if fmt.lindex != -1 {
            return DV_E_LINDEX;
        }
        if (fmt.tymed & TYMED_HGLOBAL) == 0 {
            return DV_E_TYMED;
        }
        S_OK
    }

    unsafe extern "system" fn do_query_interface(
        this: *mut c_void,
        riid: *const RawGuid,
        ppv: *mut *mut c_void,
    ) -> Hresult {
        if ppv.is_null() {
            return E_POINTER;
        }
        if riid.is_null() {
            *ppv = ptr::null_mut();
            return E_INVALIDARG;
        }
        let iid = *riid;
        if iid == IID_IUNKNOWN || iid == IID_IDATAOBJECT {
            *ppv = this;
            do_add_ref(this);
            S_OK
        } else {
            *ppv = ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn do_add_ref(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<DataObjectObj>();
        obj.ref_count.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn do_release(this: *mut c_void) -> u32 {
        let obj = &*this.cast::<DataObjectObj>();
        let prev = obj.ref_count.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            fence(Ordering::Acquire);
            drop(Box::from_raw(this.cast::<DataObjectObj>()));
            0
        } else {
            prev.saturating_sub(1)
        }
    }

    unsafe extern "system" fn do_query_get_data(
        _this: *mut c_void,
        pformatetc: *const RawFormatEtc,
    ) -> Hresult {
        if pformatetc.is_null() {
            return E_INVALIDARG;
        }
        validate_format_etc(&*pformatetc)
    }

    unsafe extern "system" fn do_get_data(
        this: *mut c_void,
        pformatetc_in: *const RawFormatEtc,
        pmedium: *mut RawStgMedium,
    ) -> Hresult {
        if pformatetc_in.is_null() || pmedium.is_null() {
            return E_INVALIDARG;
        }
        let check = validate_format_etc(&*pformatetc_in);
        if check != S_OK {
            return check;
        }
        let obj = &*this.cast::<DataObjectObj>();
        let bytes = &obj.hdrop_bytes;
        let Ok(hglobal) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1)) else {
            return E_OUTOFMEMORY;
        };
        let dst = GlobalLock(hglobal);
        if dst.is_null() {
            let _ = GlobalFree(hglobal);
            return E_OUTOFMEMORY;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(hglobal);

        (*pmedium).tymed = TYMED_HGLOBAL;
        (*pmedium).data = hglobal.0;
        (*pmedium).punk_for_release = ptr::null_mut();
        S_OK
    }

    unsafe extern "system" fn do_get_data_here(
        _this: *mut c_void,
        _pformatetc: *const RawFormatEtc,
        _pmedium: *mut RawStgMedium,
    ) -> Hresult {
        E_NOTIMPL
    }

    unsafe extern "system" fn do_get_canonical_format_etc(
        _this: *mut c_void,
        _pformatetc_in: *const RawFormatEtc,
        pformatetc_out: *mut RawFormatEtc,
    ) -> Hresult {
        if !pformatetc_out.is_null() {
            (*pformatetc_out).ptd = ptr::null_mut();
        }
        DATA_S_SAMEFORMATETC
    }

    unsafe extern "system" fn do_set_data(
        _this: *mut c_void,
        _pformatetc: *const RawFormatEtc,
        _pmedium: *mut RawStgMedium,
        _f_release: i32,
    ) -> Hresult {
        E_NOTIMPL
    }

    unsafe extern "system" fn do_enum_format_etc(
        _this: *mut c_void,
        dw_direction: u32,
        ppenum: *mut *mut c_void,
    ) -> Hresult {
        if ppenum.is_null() {
            return E_POINTER;
        }
        if dw_direction != DATADIR_GET {
            *ppenum = ptr::null_mut();
            return E_NOTIMPL;
        }
        *ppenum = alloc_enum_format_etc(0);
        S_OK
    }

    unsafe extern "system" fn do_d_advise(
        _this: *mut c_void,
        _pformatetc: *const RawFormatEtc,
        _advf: u32,
        _p_adv_sink: *mut c_void,
        _pdw_connection: *mut u32,
    ) -> Hresult {
        OLE_E_ADVISENOTSUPPORTED
    }

    unsafe extern "system" fn do_d_unadvise(_this: *mut c_void, _dw_connection: u32) -> Hresult {
        OLE_E_ADVISENOTSUPPORTED
    }

    unsafe extern "system" fn do_enum_d_advise(
        _this: *mut c_void,
        ppenum_advise: *mut *mut c_void,
    ) -> Hresult {
        if !ppenum_advise.is_null() {
            *ppenum_advise = ptr::null_mut();
        }
        OLE_E_ADVISENOTSUPPORTED
    }

    fn execute_drag_in_sta(hdrop_bytes: Vec<u8>) -> PlatformResult<()> {
        let data_obj = Box::into_raw(Box::new(DataObjectObj {
            vtbl: &DATA_OBJECT_VTBL,
            ref_count: AtomicU32::new(1),
            hdrop_bytes,
        }))
        .cast::<c_void>();

        let drop_src = Box::into_raw(Box::new(DropSourceObj {
            vtbl: &DROP_SOURCE_VTBL,
            ref_count: AtomicU32::new(1),
        }))
        .cast::<c_void>();

        let mut effect: u32 = 0;
        let hr = unsafe { DoDragDrop(data_obj, drop_src, DROPEFFECT_COPY, &mut effect) };

        unsafe {
            ds_release(drop_src);
            do_release(data_obj);
        }

        if hr == DRAGDROP_S_DROP || hr == DRAGDROP_S_CANCEL || hr == S_OK {
            Ok(())
        } else {
            Err(PlatformError::Image(format!(
                "发起文件拖拽失败（状态码 0x{:08X}）",
                hr as u32
            )))
        }
    }

    pub fn run_ole_file_drag(hdrop_bytes: &[u8]) -> PlatformResult<()> {
        let init_hr = unsafe { OleInitialize(ptr::null_mut()) };
        if init_hr == S_OK || init_hr == S_FALSE {
            let _guard = OleStaGuard;
            return execute_drag_in_sta(hdrop_bytes.to_vec());
        }
        if init_hr == RPC_E_CHANGED_MODE {
            // Current thread is MTA; spin up a dedicated STA thread cleanly for DoDragDrop.
            let owned = hdrop_bytes.to_vec();
            let handle = std::thread::Builder::new()
                .name("pinshot-file-drag-sta".to_string())
                .spawn(move || {
                    let hr = unsafe { OleInitialize(ptr::null_mut()) };
                    if hr != S_OK && hr != S_FALSE {
                        return Err(PlatformError::Image(format!(
                            "初始化系统拖拽服务失败（状态码 0x{:08X}）",
                            hr as u32
                        )));
                    }
                    let _guard = OleStaGuard;
                    execute_drag_in_sta(owned)
                })
                .map_err(|e| PlatformError::Image(format!("启动文件拖拽线程失败: {e}")))?;
            return handle
                .join()
                .map_err(|_| PlatformError::Image("文件拖拽线程异常退出".to_string()))?;
        }
        Err(PlatformError::Image(format!(
            "初始化系统拖拽服务失败（状态码 0x{:08X}）",
            init_hr as u32
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_cf_hdrop_bytes_encodes_dropfiles_header_and_double_nul_utf16() {
        let path = Path::new(r"\\?\C:\Users\演示\shot_01.png");
        let bytes = build_cf_hdrop_bytes(path).expect("valid CF_HDROP payload");

        // Header: 20 bytes
        assert!(bytes.len() > 24);
        let p_files = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let pt_x = i32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let pt_y = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let f_nc = i32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let f_wide = i32::from_le_bytes(bytes[16..20].try_into().unwrap());
        assert_eq!(p_files, 20);
        assert_eq!((pt_x, pt_y, f_nc, f_wide), (0, 0, 0, 1));

        // Decode UTF-16LE body (stripping \\?\ verbatim prefix)
        let body = &bytes[20..];
        assert_eq!(body.len() % 2, 0);
        let units: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        assert!(units.len() >= 3);
        assert_eq!(units[units.len() - 2], 0);
        assert_eq!(units[units.len() - 1], 0);
        assert_ne!(units[units.len() - 3], 0);

        let decoded = String::from_utf16(&units[..units.len() - 2]).expect("valid utf-16");
        assert_eq!(decoded, r"C:\Users\演示\shot_01.png");
    }

    #[test]
    fn build_cf_hdrop_bytes_rejects_empty_path() {
        assert!(build_cf_hdrop_bytes(Path::new("")).is_err());
        assert!(build_cf_hdrop_bytes(Path::new("   ")).is_err());
    }

    #[test]
    fn start_native_file_drag_rejects_missing_file() {
        let missing = std::env::temp_dir().join(format!(
            "pinshot_nonexistent_drag_{}.png",
            uuid::Uuid::new_v4().simple()
        ));
        assert!(start_native_file_drag(&missing).is_err());
    }
}
