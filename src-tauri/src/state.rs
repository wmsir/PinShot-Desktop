use pinshot_core::{
    analyze_scroll_frame, clamp_clipboard_max_items, classify_clipboard_text, compose_scroll_rgba,
    compute_clipboard_rgba_hash, compute_clipboard_text_hash, default_hotkeys,
    detect_sensitive_clipboard_text, evaluate_trial_record, is_feature_unlocked,
    is_pinshot_managed_cache_filename, make_clipboard_preview, mask_sensitive_clipboard_preview,
    mask_sensitive_id, purge_expired_clipboard_entries, resolve_entitlement,
    sensitive_burn_deadline, start_new_trial, upsert_clipboard_entry, verify_license_token,
    AppSettings, CameraBubbleConfig, CaptureHistoryItem, CaptureHistoryKind, CaptureSessionData,
    ClipboardEntry, ClipboardItemKind, ColorSwatchItem, EntitlementStatus, EntitlementTier,
    FwptAccountProfile, GifRecordingState, HotkeyBinding, HotkeyRegistrationReport,
    ImageExportFormat, LocalFunnelMetrics, MediaPosterItem, MediaSourceConfig, OcrRecognizeOptions,
    OcrResultData, PhotoEditorSession, PinGroupInfo,
    PinWindowMeta, PrivacyConsentState, PrivacyVaultSession, ProFeatureKey, QrScanResultData,
    QuickAccessItem, RecordingConfig, RecordingState, RectArea, ScrollStitchProgress,
    ScrollStitchStatus,
    SplitCompareSession, SplitDockState, StagingShelfItem, StoredTrialRecord, TrialStatus,
    VideoExportSession, VocabCardItem, CLIPBOARD_PREVIEW_CHARS,
    DEFAULT_LICENSE_PUBLIC_KEY, DEFAULT_LICENSE_SERVER_URL, DEFAULT_MAX_SCROLL_HEIGHT_PX,
    DEFAULT_PIN_GROUP_ID, MAX_CLIPBOARD_TEXT_CHARS, SCROLL_STATUS_BLANK, SCROLL_STATUS_MATCHED,
    SCROLL_STATUS_ROLLED_BACK, SCROLL_STATUS_STATIC,
};
use pinshot_media::{ActiveGifRecorder, ActiveVideoRecorder, MediaEngineManager};
use pinshot_platform::{
    capture_display_region, compute_global_region_bounds, compute_global_region_center,
    decode_image_file, encode_rgba_image, encode_rgba_png_fast, get_cursor_position_physical,
    get_or_create_device_id, is_cursor_inside_global_rect, keyring_delete_secret,
    keyring_get_secret, keyring_set_secret, move_cursor_physical, now_epoch_ms,
    resize_rgba_bilinear_platform, scroll_wheel_down, RgbaFrame,
};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MAX_IN_MEMORY_FRAMES: usize = 24;
const MAX_IN_MEMORY_FRAME_BYTES: usize = 256 * 1024 * 1024;
const THUMBNAIL_MAX_SIDE_PX: u32 = 480;
const MAX_HISTORY_ITEMS: usize = 1000;
const MAX_COLOR_SWATCHES: usize = 16;
const MAX_CRASH_ENTRIES: usize = 10;

const KEYRING_LICENSE_TOKEN: &str = "pro_license_token_v1";
const KEYRING_ONLINE_LICENSE_CODE: &str = "pro_online_license_code_v1";
const KEYRING_TRIAL_RECORD: &str = "pro_trial_record_v1";
const KEYRING_YEARLY_LAST_SEEN: &str = "pro_yearly_last_seen_v1";
const KEYRING_FWPT_ACCOUNT_SESSION: &str = "fwpt_account_session_v1";
const KEYRING_ACCOUNT_SYNC_META: &str = "fwpt_account_sync_meta_v1";
const KEYRING_UPLOAD_SECRET: &str = "image_upload_secret_v1";
const KEYRING_TRANSLATE_SECRET: &str = "translation_api_secret_v1";

/// Upper bound on raw RGBA kept in memory for one scrolling-screenshot session.
const MAX_SCROLL_BUFFER_BYTES: usize = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StoredFwptAccountSession {
    pub sub: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
}

impl StoredFwptAccountSession {
    pub fn to_public_profile(&self) -> FwptAccountProfile {
        FwptAccountProfile {
            logged_in: !self.sub.trim().is_empty(),
            sub: self.sub.clone(),
            name: self.name.clone(),
            email: self.email.clone(),
            role: self.role.clone(),
            expires_at: self.expires_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StoredAccountSyncMeta {
    pub bound_devices_count: u32,
    pub max_devices: u32,
}

/// In-memory RGBA frame entry with lock-free lazy fast-PNG caching so `pinshot://` never
/// holds `Mutex<PixelFrameStore>` during encoding and background pre-warming is deduplicated.
pub struct StoredFrame {
    pub frame: Arc<RgbaFrame>,
    encoded_png: OnceLock<Option<Vec<u8>>>,
}

impl StoredFrame {
    pub fn new(frame: RgbaFrame) -> Self {
        Self {
            frame: Arc::new(frame),
            encoded_png: OnceLock::new(),
        }
    }

    /// Returns cached fast-PNG bytes, encoding at most once via `encode_rgba_png_fast`.
    pub fn encoded_png(&self) -> Option<&[u8]> {
        self.encoded_png
            .get_or_init(|| encode_rgba_png_fast(&self.frame).ok())
            .as_deref()
    }

    /// Total estimated RAM footprint including raw RGBA and cached PNG bytes.
    pub fn approx_bytes(&self) -> usize {
        let png_len = self
            .encoded_png
            .get()
            .and_then(|opt| opt.as_ref().map(|v| v.len()))
            .unwrap_or(0);
        self.frame.rgba.len().saturating_add(png_len)
    }
}

/// Bounded in-memory RGBA frame store served via `pinshot://localhost/frame/<id>` with zero Base64 IPC bloat.
/// Enforces both an entry count cap and a byte budget so 4K/HiDPI captures never cause unbounded RAM growth.
pub struct PixelFrameStore {
    frames: HashMap<String, Arc<StoredFrame>>,
    order: VecDeque<String>,
    pinned_ids: HashSet<String>,
    total_bytes: usize,
    max_frames: usize,
    max_bytes: usize,
}

impl PixelFrameStore {
    pub fn new() -> Self {
        Self {
            frames: HashMap::new(),
            order: VecDeque::new(),
            pinned_ids: HashSet::new(),
            total_bytes: 0,
            max_frames: MAX_IN_MEMORY_FRAMES,
            max_bytes: MAX_IN_MEMORY_FRAME_BYTES,
        }
    }

    #[cfg(test)]
    fn with_budget(max_frames: usize, max_bytes: usize) -> Self {
        Self {
            frames: HashMap::new(),
            order: VecDeque::new(),
            pinned_ids: HashSet::new(),
            total_bytes: 0,
            max_frames,
            max_bytes,
        }
    }

    pub fn insert(&mut self, frame: RgbaFrame, prefix: &str) -> String {
        let (id, _) = self.insert_and_get_entry(frame, prefix);
        id
    }

    pub fn insert_and_get_entry(
        &mut self,
        frame: RgbaFrame,
        prefix: &str,
    ) -> (String, Arc<StoredFrame>) {
        let id = format!("{}_{}", prefix, uuid::Uuid::new_v4().simple());
        let frame_bytes = frame.rgba.len();
        let entry = Arc::new(StoredFrame::new(frame));
        self.total_bytes = self.total_bytes.saturating_add(frame_bytes);
        self.frames.insert(id.clone(), Arc::clone(&entry));
        self.order.push_back(id.clone());
        self.evict_if_needed(&id);
        (id, entry)
    }

    pub fn insert_pinned(&mut self, frame: RgbaFrame, prefix: &str) -> String {
        let id = self.insert(frame, prefix);
        self.pinned_ids.insert(id.clone());
        id
    }

    pub fn mark_pinned(&mut self, frame_id: &str) {
        if self.frames.contains_key(frame_id) {
            self.pinned_ids.insert(frame_id.to_string());
        }
    }

    pub fn get_entry(&self, frame_id: &str) -> Option<Arc<StoredFrame>> {
        self.frames.get(frame_id).cloned()
    }

    pub fn get(&self, frame_id: &str) -> Option<Arc<RgbaFrame>> {
        self.frames.get(frame_id).map(|e| Arc::clone(&e.frame))
    }

    pub fn remove(&mut self, frame_id: &str) {
        self.pinned_ids.remove(frame_id);
        if let Some(removed) = self.frames.remove(frame_id) {
            self.total_bytes = self.total_bytes.saturating_sub(removed.frame.rgba.len());
        }
        self.order.retain(|item| item != frame_id);
    }

    pub fn encode_png(&self, frame_id: &str) -> Option<Vec<u8>> {
        self.frames
            .get(frame_id)?
            .encoded_png()
            .map(ToOwned::to_owned)
    }

    fn current_total_bytes(&self) -> usize {
        self.frames
            .values()
            .fold(0usize, |acc, entry| acc.saturating_add(entry.approx_bytes()))
    }

    fn evict_if_needed(&mut self, protected_id: &str) {
        self.total_bytes = self.current_total_bytes();
        while self.frames.len() > self.max_frames || self.total_bytes > self.max_bytes {
            if let Some(pos) = self
                .order
                .iter()
                .position(|id| id != protected_id && !self.pinned_ids.contains(id))
            {
                if let Some(evicted) = self.order.remove(pos) {
                    if let Some(removed) = self.frames.remove(&evicted) {
                        self.total_bytes = self
                            .total_bytes
                            .saturating_sub(removed.approx_bytes());
                    }
                    continue;
                }
            }
            break;
        }
    }
}

impl Default for PixelFrameStore {
    fn default() -> Self {
        Self::new()
    }
}

type ScrollCapturedFrames = Arc<Mutex<Vec<(RgbaFrame, u32)>>>;

/// Active background scrolling long-screenshot controller (Auto-Scroll + Guided fallback).
pub struct ActiveScrollSession {
    stop_flag: Arc<AtomicBool>,
    auto_scroll_flag: Arc<AtomicBool>,
    progress: Arc<Mutex<ScrollStitchProgress>>,
    captured_frames: ScrollCapturedFrames,
    frames_store: Arc<Mutex<PixelFrameStore>>,
    target_bounds: (i32, i32, i32, i32),
    target_center: (i32, i32),
    scale_factor: f64,
    handle: Option<JoinHandle<()>>,
}

impl ActiveScrollSession {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        display_id: Option<u32>,
        display_origin_x: i32,
        display_origin_y: i32,
        scale_factor: f64,
        region: RectArea,
        max_height_px: u32,
        enable_auto_scroll: bool,
        frames_store: Arc<Mutex<PixelFrameStore>>,
    ) -> Result<Self, String> {
        if region.width < 32 || region.height < 48 {
            return Err("长截图选区过小（至少 32×48 像素）".to_string());
        }
        let target_bounds =
            compute_global_region_bounds(display_origin_x, display_origin_y, region);
        let target_center =
            compute_global_region_center(display_origin_x, display_origin_y, region);

        let first_frame = capture_display_region(display_id, region)
            .map_err(|e| format!("初始化长截图首帧失败: {e}"))?;
        let cap_h = if max_height_px == 0 {
            DEFAULT_MAX_SCROLL_HEIGHT_PX
        } else {
            max_height_px
        };

        if enable_auto_scroll {
            let _ = move_cursor_physical(target_center.0, target_center.1, scale_factor);
        }

        let initial_preview_id = frames_store
            .lock()
            .map(|mut store| store.insert(first_frame.clone(), "scroll_prev"))
            .unwrap_or_default();

        let init_progress = ScrollStitchProgress {
            session_id: format!("scroll_{}", uuid::Uuid::new_v4().simple()),
            status: ScrollStitchStatus::Capturing,
            region,
            frame_count: 1,
            merged_frames: 1,
            output_width: first_frame.width,
            output_height: first_frame.height,
            max_height_px: cap_h,
            preview_frame_id: initial_preview_id.clone(),
            result_frame_id: String::new(),
            status_message: if enable_auto_scroll {
                "正在自动滚动并实时拼接（移出选区自动暂停，方便保存）".to_string()
            } else {
                "请缓慢向下滚动目标窗口，系统将自动去重拼接".to_string()
            },
            sticky_header_px: 0,
            sticky_footer_px: 0,
            auto_scroll_active: enable_auto_scroll,
        };

        let stop_flag = Arc::new(AtomicBool::new(false));
        let auto_scroll_flag = Arc::new(AtomicBool::new(enable_auto_scroll));
        let progress = Arc::new(Mutex::new(init_progress));
        let captured_frames = Arc::new(Mutex::new(vec![(first_frame.clone(), 0u32)]));

        let stop_c = Arc::clone(&stop_flag);
        let auto_c = Arc::clone(&auto_scroll_flag);
        let prog_c = Arc::clone(&progress);
        let frames_c = Arc::clone(&captured_frames);
        let store_c = Arc::clone(&frames_store);

        let handle = thread::spawn(move || {
            let mut prev = first_frame;
            let mut accumulated_h = prev.height;
            let mut max_sticky_header: u32 = 0;
            let mut max_sticky_footer: u32 = 0;
            let mut consecutive_static: u32 = 0;
            let mut last_preview_id = initial_preview_id;
            // Every matched frame is kept in full until export, so bound the raw buffer: a slow
            // scroll on a 4K region could otherwise pile up several GB of RGBA in RAM.
            let mut buffered_bytes: usize = prev.rgba.len();

            while !stop_c.load(Ordering::SeqCst) {
                if auto_c.load(Ordering::SeqCst) {
                    let cursor_outside = get_cursor_position_physical()
                        .is_some_and(|xy| !is_cursor_inside_global_rect(xy, target_bounds));
                    if cursor_outside {
                        auto_c.store(false, Ordering::SeqCst);
                        if let Ok(mut p) = prog_c.lock() {
                            p.auto_scroll_active = false;
                            p.status_message =
                                "鼠标已移出选区，自动滚轮已暂停（可点击「自动滚轮」恢复或点击保存）"
                                    .to_string();
                        }
                    } else if scroll_wheel_down(3).is_err() {
                        auto_c.store(false, Ordering::SeqCst);
                        if let Ok(mut p) = prog_c.lock() {
                            p.auto_scroll_active = false;
                            p.status_message =
                                "未检测到辅助功能权限，已自动切换为手动滚动引导模式".to_string();
                        }
                    }
                }

                thread::sleep(Duration::from_millis(240));
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }

                let curr = match capture_display_region(display_id, region) {
                    Ok(f) => f,
                    Err(_) => continue,
                };
                if curr.width != prev.width || curr.height != prev.height {
                    continue;
                }

                let res = analyze_scroll_frame(&prev.rgba, &curr.rgba, curr.width, curr.height, 8);
                if let Ok(mut p) = prog_c.lock() {
                    p.frame_count = p.frame_count.saturating_add(1);
                }

                match res.status_code {
                    SCROLL_STATUS_MATCHED if res.delta_y > 0 => {
                        consecutive_static = 0;
                        let dy = res.delta_y as u32;
                        max_sticky_header = max_sticky_header.max(res.sticky_header_px);
                        max_sticky_footer = max_sticky_footer.max(res.sticky_footer_px);
                        accumulated_h = accumulated_h.saturating_add(dy).min(cap_h);

                        buffered_bytes = buffered_bytes.saturating_add(curr.rgba.len());
                        let preview_frame_opt = if let Ok(mut list) = frames_c.lock() {
                            list.push((curr.clone(), dy));
                            // Compose a bounded live preview (capped at 2400px height) for ScrollHudView
                            let tail_start = list.len().saturating_sub(12);
                            let slice = &list[tail_start..];
                            let refs: Vec<(&[u8], u32)> = slice
                                .iter()
                                .enumerate()
                                .map(|(idx, (f, step))| {
                                    (f.rgba.as_slice(), if idx == 0 { 0 } else { *step })
                                })
                                .collect();
                            compose_scroll_rgba(
                                &refs,
                                curr.width,
                                curr.height,
                                max_sticky_header,
                                max_sticky_footer,
                                2400,
                            )
                            .ok()
                            .and_then(|(rgba, pw, ph)| RgbaFrame::new(pw, ph, rgba).ok())
                        } else {
                            None
                        };

                        let next_preview_id = if let Some(prev_img) = preview_frame_opt {
                            if let Ok(mut store) = store_c.lock() {
                                if !last_preview_id.is_empty() {
                                    store.remove(&last_preview_id);
                                }
                                let nid = store.insert(prev_img, "scroll_prev");
                                last_preview_id = nid.clone();
                                Some(nid)
                            } else {
                                None
                            }
                        } else {
                            None
                        };

                        if let Ok(mut p) = prog_c.lock() {
                            p.merged_frames = p.merged_frames.saturating_add(1);
                            p.output_height = accumulated_h;
                            p.sticky_header_px = max_sticky_header;
                            p.sticky_footer_px = max_sticky_footer;
                            if let Some(nid) = next_preview_id {
                                p.preview_frame_id = nid;
                            }
                            p.status_message = format!(
                                "已拼接 {} 帧 · 总高度 {} px",
                                p.merged_frames, p.output_height
                            );
                        }
                        prev = curr;
                        if accumulated_h >= cap_h {
                            if let Ok(mut p) = prog_c.lock() {
                                p.status_message =
                                    format!("已达到最大安全高度 {} px，点击完成导出", cap_h);
                            }
                            break;
                        }
                        if buffered_bytes >= MAX_SCROLL_BUFFER_BYTES {
                            auto_c.store(false, Ordering::SeqCst);
                            if let Ok(mut p) = prog_c.lock() {
                                p.auto_scroll_active = false;
                                p.status_message =
                                    "长截图缓存已达内存上限，点击完成导出（可分段继续截取）"
                                        .to_string();
                            }
                            break;
                        }
                    }
                    SCROLL_STATUS_ROLLED_BACK => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message = "检测到向上回滚，已自动忽略该帧".to_string();
                        }
                    }
                    SCROLL_STATUS_STATIC => {
                        consecutive_static = consecutive_static.saturating_add(1);
                        if auto_c.load(Ordering::SeqCst) && consecutive_static >= 5 {
                            auto_c.store(false, Ordering::SeqCst);
                            if let Ok(mut p) = prog_c.lock() {
                                p.auto_scroll_active = false;
                                p.status_message =
                                    "已滚动至页面底部，点击「完成」导出长图".to_string();
                            }
                        }
                    }
                    SCROLL_STATUS_BLANK => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message = "当前区域内容单一，请继续滚动".to_string();
                        }
                    }
                    _ => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message = "滚动速度较快，请稍微放慢以便精准对齐".to_string();
                        }
                    }
                }
            }
        });

        Ok(Self {
            stop_flag,
            auto_scroll_flag,
            progress,
            captured_frames,
            frames_store,
            target_bounds,
            target_center,
            scale_factor,
            handle: Some(handle),
        })
    }

    pub fn target_bounds(&self) -> (i32, i32, i32, i32) {
        self.target_bounds
    }

    pub fn progress_snapshot(&self) -> ScrollStitchProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    pub fn set_auto_scroll(&self, enabled: bool) -> ScrollStitchProgress {
        if enabled {
            let _ = move_cursor_physical(
                self.target_center.0,
                self.target_center.1,
                self.scale_factor,
            );
        }
        self.auto_scroll_flag.store(enabled, Ordering::SeqCst);
        if let Ok(mut p) = self.progress.lock() {
            p.auto_scroll_active = enabled;
            p.status_message = if enabled {
                "已开启自动滚动拼接（移出选区自动暂停）".to_string()
            } else {
                "已切换为手动缓慢滚动模式".to_string()
            };
            p.clone()
        } else {
            ScrollStitchProgress::default()
        }
    }

    pub fn finish_and_compose(mut self) -> Result<(RgbaFrame, ScrollStitchProgress), String> {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let mut prog = self.progress_snapshot();
        let list = self
            .captured_frames
            .lock()
            .map_err(|_| "scroll frame lock poisoned".to_string())?;
        if list.is_empty() {
            return Err("没有可拼接的长截图帧".to_string());
        }
        let width = list[0].0.width;
        let frame_h = list[0].0.height;
        let refs: Vec<(&[u8], u32)> = list
            .iter()
            .map(|(f, dy)| (f.rgba.as_slice(), *dy))
            .collect();
        let (rgba, out_w, out_h) = compose_scroll_rgba(
            &refs,
            width,
            frame_h,
            prog.sticky_header_px,
            prog.sticky_footer_px,
            prog.max_height_px,
        )?;
        let composed = RgbaFrame::new(out_w, out_h, rgba).map_err(|e| e.to_string())?;
        if !prog.preview_frame_id.is_empty() {
            if let Ok(mut store) = self.frames_store.lock() {
                store.remove(&prog.preview_frame_id);
            }
        }
        prog.status = ScrollStitchStatus::Completed;
        prog.output_width = out_w;
        prog.output_height = out_h;
        prog.status_message = format!("长截图拼接完成 ({out_w}×{out_h})");
        Ok((composed, prog))
    }

    pub fn cancel(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let prev_id = self.progress_snapshot().preview_frame_id;
        if !prev_id.is_empty() {
            if let Ok(mut store) = self.frames_store.lock() {
                store.remove(&prev_id);
            }
        }
    }
}

/// Background offline OCR job routed through a single bounded worker thread.
pub enum BgOcrJob {
    Clipboard {
        entry_id: String,
        frame: RgbaFrame,
    },
    History {
        history_id: String,
        frame: RgbaFrame,
    },
}

/// Serializes the current contents of a persisted list. Called on the writer thread, so the
/// (possibly large) JSON encoding never runs on the thread that changed the list.
type JsonSnapshotFn = Box<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

struct DebouncedWriterInner {
    path: Mutex<PathBuf>,
    dirty: Mutex<bool>,
    write_lock: Mutex<()>,
    cv: Condvar,
    closed: AtomicBool,
    snapshot: JsonSnapshotFn,
}

impl DebouncedWriterInner {
    /// Clears the dirty flag and, if it was set, serializes the latest list state and writes it.
    /// The flag is cleared *before* the snapshot, so a change made while encoding marks the file
    /// dirty again and is written on the next pass instead of being lost.
    fn write_if_dirty(&self) {
        let _write_guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let was_dirty = {
            let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *dirty)
        };
        if !was_dirty {
            return;
        }
        if let Some(bytes) = (self.snapshot)() {
            let target = self.path.lock().unwrap_or_else(|e| e.into_inner()).clone();
            write_bytes_atomic(&target, &bytes);
        }
    }
}

/// Coalesces rapid JSON file rewrites (such as clipboard/history bursts) into a single atomic write
/// after a 350ms quiet window, while supporting synchronous flush on exit, dynamic path switches, or tests.
///
/// Callers only mark the list dirty; the writer thread serializes the shared list once per burst.
/// Before, every pin/note/delete encoded the whole list (up to 1000 clipboard entries) on the
/// calling thread while holding the list lock, which for sync commands meant the UI thread.
///
/// Never call `flush_now` / `set_path` while holding the list's own mutex: the snapshot locks it.
struct DebouncedJsonWriter {
    inner: Arc<DebouncedWriterInner>,
    started: AtomicBool,
}

impl DebouncedJsonWriter {
    fn new(path: PathBuf, snapshot: JsonSnapshotFn) -> Self {
        Self {
            inner: Arc::new(DebouncedWriterInner {
                path: Mutex::new(path),
                dirty: Mutex::new(false),
                write_lock: Mutex::new(()),
                cv: Condvar::new(),
                closed: AtomicBool::new(false),
                snapshot,
            }),
            started: AtomicBool::new(false),
        }
    }

    /// Writer for a shared list persisted as a JSON array.
    fn for_list<T>(path: PathBuf, list: Arc<Mutex<Vec<T>>>) -> Self
    where
        T: Serialize + Send + 'static,
    {
        Self::new(
            path,
            Box::new(move || {
                let guard = list.lock().unwrap_or_else(|e| e.into_inner());
                serde_json::to_vec(&*guard).ok()
            }),
        )
    }

    fn ensure_worker_started(&self) {
        if self
            .started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            let inner = Arc::clone(&self.inner);
            let _ = thread::Builder::new()
                .name("pinshot-json-writer".to_string())
                .spawn(move || loop {
                    {
                        let mut dirty = inner.dirty.lock().unwrap_or_else(|e| e.into_inner());
                        while !*dirty && !inner.closed.load(Ordering::SeqCst) {
                            dirty = inner.cv.wait(dirty).unwrap_or_else(|e| e.into_inner());
                        }
                        if !*dirty && inner.closed.load(Ordering::SeqCst) {
                            break;
                        }
                    }
                    if !inner.closed.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(350));
                    }
                    inner.write_if_dirty();
                });
        }
    }

    /// Marks the list as changed; the writer thread persists it after the quiet window.
    fn mark_dirty(&self) {
        self.ensure_worker_started();
        let mut dirty = self.inner.dirty.lock().unwrap_or_else(|e| e.into_inner());
        *dirty = true;
        self.inner.cv.notify_one();
    }

    fn flush_now(&self) {
        self.inner.write_if_dirty();
    }

    fn set_path(&self, next_path: PathBuf) {
        self.flush_now();
        let _write_guard = self
            .inner
            .write_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Ok(mut guard) = self.inner.path.lock() {
            *guard = next_path;
        }
    }
}

impl Drop for DebouncedJsonWriter {
    fn drop(&mut self) {
        self.flush_now();
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.cv.notify_all();
    }
}

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub default_storage_root: PathBuf,
    pub is_exe_sibling_writable: bool,
    pub crash_log_path: PathBuf,
    pub device_id: Mutex<Option<String>>,
    pub media_manager: MediaEngineManager,
    pub frames: Arc<Mutex<PixelFrameStore>>,
    pub media_files: Mutex<std::collections::VecDeque<(String, PathBuf)>>,
    pub hotkey_reports: Mutex<Vec<HotkeyRegistrationReport>>,
    pub toast_generation: Arc<AtomicU64>,
    pub active_capture: Mutex<Option<CaptureSessionData>>,
    pub active_capture_preserved: Mutex<bool>,
    pub capture_in_flight: AtomicBool,
    pub pins: Mutex<Vec<PinWindowMeta>>,
    pub pin_groups: Mutex<Vec<PinGroupInfo>>,
    pub all_pins_hidden: Mutex<bool>,
    pub settings: Mutex<AppSettings>,
    pub privacy_consent: Mutex<PrivacyConsentState>,
    /// Shared with `history_writer`, which serializes it off the caller's thread.
    pub history: Arc<Mutex<Vec<CaptureHistoryItem>>>,
    /// Shared with `clipboard_writer`, which serializes it off the caller's thread.
    pub clipboard_entries: Arc<Mutex<Vec<ClipboardEntry>>>,
    pub clipboard_paused: AtomicBool,
    pub clipboard_queue_mode: AtomicBool,
    pub clipboard_queue: Mutex<Vec<String>>,
    pub clipboard_last_hash: Mutex<Option<String>>,
    pub privacy_vault: Mutex<PrivacyVaultSession>,
    pub staging_shelf: Mutex<Vec<StagingShelfItem>>,
    pub teleprompter_text: Mutex<String>,
    pub color_swatches: Mutex<Vec<ColorSwatchItem>>,
    pub funnel_metrics: Mutex<LocalFunnelMetrics>,
    pub active_ocr: Mutex<Option<OcrResultData>>,
    pub active_qr: Mutex<Option<QrScanResultData>>,
    pub active_video_export: Mutex<Option<VideoExportSession>>,
    pub active_photo_editor: Mutex<Option<PhotoEditorSession>>,
    pub quick_access_items: Mutex<Vec<QuickAccessItem>>,
    pub photo_viewer_tokens: Mutex<HashMap<String, PathBuf>>,
    pub photo_thumb_cache: Mutex<HashMap<String, (Vec<u8>, &'static str)>>,
    pub photo_prefetch_cache: Mutex<Option<(String, pinshot_platform::DecodedPhotoFrame)>>,
    pub active_media_player: Mutex<Option<crate::commands::media_player::MediaPlayerSession>>,
    pub media_stream_server: Arc<crate::media_stream_server::MediaStreamServer>,
    pub media_sources: Mutex<Vec<MediaSourceConfig>>,
    pub poster_wall_items: Mutex<Vec<MediaPosterItem>>,
    pub vocab_cards: Mutex<Vec<VocabCardItem>>,
    pub whisper_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub active_paywall_trigger: Mutex<Option<ProFeatureKey>>,
    pub recording_state: Mutex<RecordingState>,
    pub last_recording_config: Mutex<Option<RecordingConfig>>,
    pub camera_bubble_config: Mutex<CameraBubbleConfig>,
    pub video_recorder: Mutex<Option<ActiveVideoRecorder>>,
    pub recording_vu_stop: Mutex<Option<Arc<AtomicBool>>>,
    pub exclude_self_active: AtomicBool,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub hidden_pins_for_recording: Mutex<Vec<String>>,
    pub hidden_pins_for_scroll: Mutex<Vec<String>>,
    pub gif_state: Mutex<GifRecordingState>,
    pub gif_recorder: Mutex<Option<ActiveGifRecorder>>,
    pub scroll_session: Mutex<Option<ActiveScrollSession>>,
    pub sop_recorder: Mutex<Option<crate::commands::sop::ActiveSopRecorder>>,
    pub split_dock: Mutex<SplitDockState>,
    pub split_compare: Mutex<SplitCompareSession>,
    pub cached_yearly_last_seen: Mutex<u64>,
    pub cached_entitlement: Mutex<Option<(u64, EntitlementStatus)>>,
    pub fwpt_login_cancel: Mutex<Option<Arc<tokio::sync::Notify>>>,
    pub ppocr_downloading: AtomicBool,
    pub ffmpeg_downloading: AtomicBool,
    pub ffmpeg_download_cancel: Arc<AtomicBool>,
    bg_ocr_tx: OnceLock<SyncSender<BgOcrJob>>,
    managed_storage_roots_cache: std::sync::RwLock<Option<Vec<PathBuf>>>,
    history_writer: DebouncedJsonWriter,
    clipboard_writer: DebouncedJsonWriter,
}

impl AppState {
    pub fn initialize(app_data_dir: PathBuf) -> Self {
        Self::initialize_with_storage_root(app_data_dir.clone(), app_data_dir, false)
    }

    pub fn initialize_with_storage_root(
        app_data_dir: PathBuf,
        default_storage_root: PathBuf,
        is_exe_sibling_writable: bool,
    ) -> Self {
        register_app_data_dir(&app_data_dir);
        let _ = fs::create_dir_all(&app_data_dir);
        let _ = fs::create_dir_all(app_data_dir.join("transcode_tmp"));
        let _ = fs::create_dir_all(&default_storage_root);

        let crash_log_path = app_data_dir.join("crash_log.txt");
        let media_manager = MediaEngineManager::new(&app_data_dir);

        let portable_settings_path = default_storage_root.join("settings.json");
        let appdata_settings_path = app_data_dir.join("settings.json");
        let active_settings_path = if portable_settings_path.is_file() {
            portable_settings_path.clone()
        } else {
            appdata_settings_path.clone()
        };
        let mut settings: AppSettings = load_json_or_default(&active_settings_path);
        let mut settings_dirty = backfill_missing_hotkeys(&mut settings.hotkeys);
        if !settings.record_countdown_explicit {
            settings.record_countdown_seconds = 0;
            settings.record_countdown_explicit = true;
            settings_dirty = true;
        }
        if !settings.tray_left_click_explicit {
            settings.tray_left_click_action = pinshot_core::TrayLeftClickAction::ShowMain;
            settings.tray_left_click_explicit = true;
            settings_dirty = true;
        }
        if settings_dirty && active_settings_path.is_file() {
            save_json_atomic(&appdata_settings_path, &settings);
            if is_exe_sibling_writable && portable_settings_path != appdata_settings_path {
                save_json_atomic(&portable_settings_path, &settings);
            }
        } else if is_exe_sibling_writable
            && !portable_settings_path.is_file()
            && appdata_settings_path.is_file()
        {
            // Seed portable settings mirror on first upgrade from pre-v1.8.6 installs
            save_json_atomic(&portable_settings_path, &settings);
        }

        let init_images_dir = resolve_storage_dir_from_setting(
            &settings.storage_locations.images_dir,
            &default_storage_root.join("images"),
        );
        let init_videos_dir = resolve_storage_dir_from_setting(
            &settings.storage_locations.videos_dir,
            &default_storage_root.join("videos"),
        );
        let init_clipboard_dir = resolve_storage_dir_from_setting(
            &settings.storage_locations.clipboard_dir,
            &default_storage_root.join("clipboard"),
        );
        for dir in [
            init_images_dir.join("captures"),
            init_images_dir.join("gifs"),
            init_images_dir.join("thumbs"),
            init_videos_dir.join("recordings"),
            init_videos_dir.join("covers"),
            init_clipboard_dir.join("images"),
        ] {
            let _ = fs::create_dir_all(dir);
        }

        let privacy_consent: PrivacyConsentState =
            load_json_or_default(&app_data_dir.join("privacy.json"));

        let primary_history_path = init_images_dir.join("history.json");
        let legacy_history_path = app_data_dir.join("history.json");
        let mut history: Vec<CaptureHistoryItem> = if primary_history_path.is_file() {
            load_json_or_default(&primary_history_path)
        } else if legacy_history_path.is_file() {
            let loaded: Vec<CaptureHistoryItem> = load_json_or_default(&legacy_history_path);
            if !loaded.is_empty() {
                save_json_atomic(&primary_history_path, &loaded);
            }
            loaded
        } else {
            Vec::new()
        };
        for item in &mut history {
            if item.frame_id.is_empty() && !item.id.is_empty() {
                let has_thumb = item
                    .thumbnail_path
                    .as_deref()
                    .map(|p| !p.is_empty())
                    .unwrap_or(false);
                if has_thumb || item.kind != CaptureHistoryKind::Recording {
                    item.frame_id = item.id.clone();
                }
            }
            if !item.ocr_preview.trim().is_empty() && item.ocr_full_text.trim().is_empty() {
                item.ocr_full_text = item.ocr_preview.clone();
                item.ocr_indexed = true;
            }
        }
        let mut pin_groups: Vec<PinGroupInfo> =
            load_json_or_default(&app_data_dir.join("pin_groups.json"));
        if pin_groups.is_empty() {
            pin_groups = pinshot_core::default_pin_groups();
        }
        let color_swatches: Vec<ColorSwatchItem> =
            load_json_or_default(&app_data_dir.join("swatches.json"));

        let primary_clipboard_path = init_clipboard_dir.join("clipboard.json");
        let legacy_clipboard_path = app_data_dir.join("clipboard.json");
        let clipboard_entries: Vec<ClipboardEntry> = if primary_clipboard_path.is_file() {
            load_json_or_default(&primary_clipboard_path)
        } else if legacy_clipboard_path.is_file() {
            let loaded: Vec<ClipboardEntry> = load_json_or_default(&legacy_clipboard_path);
            if !loaded.is_empty() {
                save_json_atomic(&primary_clipboard_path, &loaded);
            }
            loaded
        } else {
            Vec::new()
        };
        let funnel_metrics: LocalFunnelMetrics =
            load_json_or_default(&app_data_dir.join("funnel.json"));
        let media_sources: Vec<MediaSourceConfig> =
            load_json_or_default(&app_data_dir.join("media_sources.json"));
        let poster_wall_items: Vec<MediaPosterItem> =
            load_json_or_default(&app_data_dir.join("poster_wall.json"));
        let vocab_cards: Vec<VocabCardItem> =
            load_json_or_default(&app_data_dir.join("vocab_cards.json"));
        let media_stream_server = crate::media_stream_server::MediaStreamServer::new();
        // FFmpeg SHA-256 verification is deferred to a post-setup background task in `lib.rs`
        // so cold launch never hashes ~100 MB binaries synchronously before first paint.

        // Strictly avoid reading or writing OS Keyring before privacy consent is accepted.
        let (device_id, cached_yearly_last_seen) = if privacy_consent.accepted {
            let dev_id = get_or_create_device_id(Some(&app_data_dir));
            let last_seen = keyring_get_secret(KEYRING_YEARLY_LAST_SEEN, Some(&app_data_dir))
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            settings.image_upload.has_secret =
                keyring_get_secret(KEYRING_UPLOAD_SECRET, Some(&app_data_dir))
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
            settings.translation_config.has_secret =
                keyring_get_secret(KEYRING_TRANSLATE_SECRET, Some(&app_data_dir))
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
            (Some(dev_id), last_seen)
        } else {
            settings.image_upload.has_secret = false;
            settings.translation_config.has_secret = false;
            (None, 0)
        };

        let history = Arc::new(Mutex::new(history));
        let clipboard_entries = Arc::new(Mutex::new(clipboard_entries));
        let history_writer =
            DebouncedJsonWriter::for_list(primary_history_path, Arc::clone(&history));
        // Keep sensitive clipboard items strictly RAM-only: omit `is_sensitive == true` entries
        // from plaintext `clipboard.json` on disk while preserving full in-memory auto-burn UX.
        let cb_for_writer = Arc::clone(&clipboard_entries);
        let clipboard_writer = DebouncedJsonWriter::new(
            primary_clipboard_path,
            Box::new(move || {
                let guard = cb_for_writer.lock().unwrap_or_else(|e| e.into_inner());
                let safe_entries: Vec<&ClipboardEntry> =
                    guard.iter().filter(|e| !e.is_sensitive).collect();
                serde_json::to_vec(&safe_entries).ok()
            }),
        );
        let initial_split_dock = SplitDockState {
            edge: settings.split_dock_config.edge,
            width_logical: settings.split_dock_config.width_logical,
            reserve_work_area: settings.split_dock_config.reserve_work_area,
            exclude_from_capture: settings.split_dock_config.exclude_from_capture,
            ..SplitDockState::default()
        };

        let initial_camera_bubble = CameraBubbleConfig {
            enabled: false,
            ..settings.camera_bubble.clone()
        };
        let state = Self {
            app_data_dir,
            default_storage_root,
            is_exe_sibling_writable,
            crash_log_path,
            device_id: Mutex::new(device_id),
            media_manager,
            frames: Arc::new(Mutex::new(PixelFrameStore::new())),
            media_files: Mutex::new(std::collections::VecDeque::new()),
            hotkey_reports: Mutex::new(Vec::new()),
            toast_generation: Arc::new(AtomicU64::new(0)),
            active_capture: Mutex::new(None),
            active_capture_preserved: Mutex::new(false),
            capture_in_flight: AtomicBool::new(false),
            pins: Mutex::new(Vec::new()),
            pin_groups: Mutex::new(pin_groups),
            all_pins_hidden: Mutex::new(false),
            settings: Mutex::new(settings),
            privacy_consent: Mutex::new(privacy_consent),
            history,
            clipboard_entries,
            clipboard_paused: AtomicBool::new(false),
            clipboard_queue_mode: AtomicBool::new(false),
            clipboard_queue: Mutex::new(Vec::new()),
            clipboard_last_hash: Mutex::new(None),
            privacy_vault: Mutex::new(PrivacyVaultSession::new()),
            staging_shelf: Mutex::new(Vec::new()),
            teleprompter_text: Mutex::new(
                "欢迎使用 瞬贴 PinShot 录屏隐形提词器\n\n• 本窗口在 Windows / macOS 录屏与截图中完全隐形，仅您自己可见\n• 可拖动窗口至摄像头下方，边看提纲边自然讲解\n• 支持从剪贴板历史一键送入提词器，调节滚动速度与字号".to_string(),
            ),
            color_swatches: Mutex::new(color_swatches),
            funnel_metrics: Mutex::new(funnel_metrics),
            active_ocr: Mutex::new(None),
            active_qr: Mutex::new(None),
            active_video_export: Mutex::new(None),
            active_photo_editor: Mutex::new(None),
            quick_access_items: Mutex::new(Vec::new()),
            photo_viewer_tokens: Mutex::new(HashMap::new()),
            photo_thumb_cache: Mutex::new(HashMap::new()),
            photo_prefetch_cache: Mutex::new(None),
            active_media_player: Mutex::new(None),
            media_stream_server,
            media_sources: Mutex::new(media_sources),
            poster_wall_items: Mutex::new(poster_wall_items),
            vocab_cards: Mutex::new(vocab_cards),
            whisper_cancel: Mutex::new(None),
            active_paywall_trigger: Mutex::new(None),
            recording_state: Mutex::new(RecordingState::default()),
            last_recording_config: Mutex::new(None),
            camera_bubble_config: Mutex::new(initial_camera_bubble),
            video_recorder: Mutex::new(None),
            recording_vu_stop: Mutex::new(None),
            exclude_self_active: AtomicBool::new(false),
            hidden_pins_for_recording: Mutex::new(Vec::new()),
            hidden_pins_for_scroll: Mutex::new(Vec::new()),
            gif_state: Mutex::new(GifRecordingState::default()),
            gif_recorder: Mutex::new(None),
            scroll_session: Mutex::new(None),
            sop_recorder: Mutex::new(None),
            split_dock: Mutex::new(initial_split_dock),
            split_compare: Mutex::new(SplitCompareSession::default()),
            cached_yearly_last_seen: Mutex::new(cached_yearly_last_seen),
            cached_entitlement: Mutex::new(None),
            fwpt_login_cancel: Mutex::new(None),
            ppocr_downloading: AtomicBool::new(false),
            ffmpeg_downloading: AtomicBool::new(false),
            ffmpeg_download_cancel: Arc::new(AtomicBool::new(false)),
            bg_ocr_tx: OnceLock::new(),
            managed_storage_roots_cache: std::sync::RwLock::new(None),
            history_writer,
            clipboard_writer,
        };
        // Orphan pruning walks every capture/recording/clipboard/thumbnail directory, which can hold
        // thousands of files on slow or network disks. It now runs on a background thread shortly
        // after startup (see `spawn_deferred_orphan_prune` in lib.rs) instead of blocking app launch.
        state
    }

    pub fn clear_photo_viewer_caches(&self) {
        if let Ok(mut t) = self.photo_viewer_tokens.lock() {
            t.clear();
        }
        if let Ok(mut c) = self.photo_thumb_cache.lock() {
            c.clear();
        }
        if let Ok(mut p) = self.photo_prefetch_cache.lock() {
            *p = None;
        }
    }

    /// Registers bounded opaque tokens for the active photo viewer session and its same-folder siblings
    /// so `/photo-thumb/<token>` and `/photo-raw/<token>` can never read arbitrary filesystem paths.
    pub fn register_photo_viewer_tokens(
        &self,
        siblings: &mut [pinshot_core::PhotoSiblingEntry],
        active_path: Option<&Path>,
    ) -> Option<String> {
        let make_token = |p: &Path| -> String {
            let h = pinshot_platform::sha256_hex_bytes(p.to_string_lossy().as_bytes());
            format!("pt_{}", &h[..20])
        };

        let mut new_map: HashMap<String, PathBuf> = HashMap::with_capacity(siblings.len() + 1);
        for item in siblings.iter_mut().take(1000) {
            let pb = PathBuf::from(&item.path);
            let tok = make_token(&pb);
            item.thumb_token = tok.clone();
            new_map.insert(tok, pb);
        }
        let active_tok = active_path.map(|ap| {
            let tok = make_token(ap);
            new_map.entry(tok.clone()).or_insert_with(|| ap.to_path_buf());
            tok
        });

        let valid_keys: std::collections::HashSet<String> = new_map.keys().cloned().collect();
        if let Ok(mut guard) = self.photo_viewer_tokens.lock() {
            *guard = new_map;
        }
        // Evict stale thumbnails that no longer belong to the active folder without nesting locks.
        if let Ok(mut cache) = self.photo_thumb_cache.lock() {
            cache.retain(|k, _| valid_keys.contains(k));
        }
        active_tok
    }

    pub fn resolve_photo_viewer_token_path(&self, token: &str) -> Option<PathBuf> {
        let guard = self.photo_viewer_tokens.lock().ok()?;
        guard.get(token).cloned()
    }

    /// Verifies that a frontend-requested photo path matches the active viewer session or its
    /// registered sibling folder allowlist (canonicalized comparison).
    pub fn is_path_in_photo_viewer_session(&self, path: &Path) -> bool {
        let Ok(target_canon) = fs::canonicalize(path) else {
            return false;
        };
        if let Ok(active) = self.active_photo_editor.lock() {
            if let Some(ref sess) = *active {
                if let Some(ref sp) = sess.source_path {
                    if fs::canonicalize(sp).ok().as_ref() == Some(&target_canon) {
                        return true;
                    }
                }
            }
        }
        if let Ok(tokens) = self.photo_viewer_tokens.lock() {
            for p in tokens.values() {
                if fs::canonicalize(p).ok().as_ref() == Some(&target_canon) {
                    return true;
                }
            }
        }
        false
    }

    pub fn resolve_photo_viewer_thumbnail_bytes(
        &self,
        token: &str,
    ) -> Option<(Vec<u8>, &'static str)> {
        if let Ok(cache) = self.photo_thumb_cache.lock() {
            if let Some(hit) = cache.get(token) {
                return Some(hit.clone());
            }
        }
        let path = self.resolve_photo_viewer_token_path(token)?;
        if !path.is_file() {
            return None;
        }
        let (mut bytes, mime) = pinshot_platform::decode_photo_thumbnail_jpeg(&path, 220).ok()?;
        if mime == "image/svg+xml" {
            let text = String::from_utf8_lossy(&bytes);
            let clean = crate::commands::photo::sanitize_svg_markup(&text);
            bytes = clean.into_bytes();
        }
        if let Ok(mut cache) = self.photo_thumb_cache.lock() {
            if cache.len() >= 256 {
                cache.clear();
            }
            cache.insert(token.to_string(), (bytes.clone(), mime));
        }
        Some((bytes, mime))
    }

    pub fn resolve_photo_viewer_raw_bytes(&self, token: &str) -> Option<(Vec<u8>, &'static str)> {
        const MAX_RAW_PHOTO_BYTES: u64 = 64 * 1024 * 1024;
        let path = self.resolve_photo_viewer_token_path(token)?;
        let meta = fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_RAW_PHOTO_BYTES {
            return None;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let mime = match ext.as_str() {
            "gif" => "image/gif",
            "webp" => "image/webp",
            "png" | "apng" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "bmp" => "image/bmp",
            "ico" => "image/x-icon",
            "pdf" => "application/pdf",
            _ => return None,
        };
        let mut bytes = fs::read(&path).ok()?;
        if mime == "image/svg+xml" {
            let text = String::from_utf8_lossy(&bytes);
            let clean = crate::commands::photo::sanitize_svg_markup(&text);
            bytes = clean.into_bytes();
        }
        Some((bytes, mime))
    }

    pub fn persist_settings(&self, settings: &AppSettings) {
        self.invalidate_managed_storage_roots_cache();
        save_json_atomic(&self.app_data_dir.join("settings.json"), settings);
        if self.is_exe_sibling_writable && self.default_storage_root != self.app_data_dir {
            save_json_atomic(&self.default_storage_root.join("settings.json"), settings);
        }
    }

    pub fn effective_images_dir(&self) -> PathBuf {
        let custom = self
            .settings
            .lock()
            .map(|s| s.storage_locations.images_dir.clone())
            .unwrap_or_default();
        let dir =
            resolve_storage_dir_from_setting(&custom, &self.default_storage_root.join("images"));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_images_captures_dir(&self) -> PathBuf {
        let dir = self.effective_images_dir().join("captures");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_images_gifs_dir(&self) -> PathBuf {
        let dir = self.effective_images_dir().join("gifs");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_images_thumbs_dir(&self) -> PathBuf {
        let dir = self.effective_images_dir().join("thumbs");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_videos_dir(&self) -> PathBuf {
        let custom = self
            .settings
            .lock()
            .map(|s| s.storage_locations.videos_dir.clone())
            .unwrap_or_default();
        let dir =
            resolve_storage_dir_from_setting(&custom, &self.default_storage_root.join("videos"));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_videos_recordings_dir(&self) -> PathBuf {
        let dir = self.effective_videos_dir().join("recordings");
        if fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
        let fallback = self.default_storage_root.join("videos").join("recordings");
        let _ = fs::create_dir_all(&fallback);
        fallback
    }

    pub fn effective_videos_covers_dir(&self) -> PathBuf {
        let dir = self.effective_videos_dir().join("covers");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_clipboard_dir(&self) -> PathBuf {
        let custom = self
            .settings
            .lock()
            .map(|s| s.storage_locations.clipboard_dir.clone())
            .unwrap_or_default();
        let dir =
            resolve_storage_dir_from_setting(&custom, &self.default_storage_root.join("clipboard"));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn effective_clipboard_images_dir(&self) -> PathBuf {
        let dir = self.effective_clipboard_dir().join("images");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn invalidate_managed_storage_roots_cache(&self) {
        if let Ok(mut guard) = self.managed_storage_roots_cache.write() {
            *guard = None;
        }
    }

    pub fn set_storage_writer_paths(&self, images_dir: &Path, clipboard_dir: &Path) {
        self.invalidate_managed_storage_roots_cache();
        self.history_writer
            .set_path(images_dir.join("history.json"));
        self.clipboard_writer
            .set_path(clipboard_dir.join("clipboard.json"));
    }

    /// Returns all canonicalized local directories owned by PinShot storage so crafted
    /// `history.json` / `clipboard.json` entries can never read or delete arbitrary OS files.
    /// Cached behind an `RwLock` and invalidated whenever settings / storage locations change.
    fn managed_storage_roots(&self) -> Vec<PathBuf> {
        if let Ok(guard) = self.managed_storage_roots_cache.read() {
            if let Some(ref cached) = *guard {
                return cached.clone();
            }
        }
        let mut roots = Vec::with_capacity(5);
        for raw in [
            self.app_data_dir.clone(),
            self.default_storage_root.clone(),
            self.effective_images_dir(),
            self.effective_videos_dir(),
            self.effective_clipboard_dir(),
        ] {
            if let Ok(canon) = fs::canonicalize(&raw) {
                if !roots.contains(&canon) {
                    roots.push(canon);
                }
            }
        }
        if let Ok(mut guard) = self.managed_storage_roots_cache.write() {
            *guard = Some(roots.clone());
        }
        roots
    }

    pub fn is_path_inside_managed_storage(&self, path: &Path) -> bool {
        let Ok(canon) = fs::canonicalize(path) else {
            return false;
        };
        self.managed_storage_roots()
            .iter()
            .any(|root| canon.starts_with(root))
    }

    /// Resolves a stored history media path even if the portable folder moved drives or was synced
    /// from another PC with a different user directory. Rejects arbitrary paths outside PinShot's
    /// managed storage roots.
    pub fn resolve_existing_media_path(
        &self,
        stored_path: &str,
        kind: CaptureHistoryKind,
    ) -> Option<PathBuf> {
        let trimmed = stored_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let direct = PathBuf::from(trimmed);
        if direct.is_file() && self.is_path_inside_managed_storage(&direct) {
            return Some(direct);
        }
        let file_name = extract_cross_platform_file_name(trimmed)?;
        let candidates: Vec<PathBuf> = match kind {
            CaptureHistoryKind::Recording => vec![
                self.effective_videos_recordings_dir().join(file_name),
                self.effective_videos_dir().join(file_name),
                self.effective_videos_covers_dir().join(file_name),
                self.app_data_dir.join("recordings").join(file_name),
                self.app_data_dir.join("covers").join(file_name),
            ],
            CaptureHistoryKind::Gif => vec![
                self.effective_images_gifs_dir().join(file_name),
                self.effective_images_dir().join(file_name),
                self.app_data_dir.join("gifs").join(file_name),
            ],
            _ => vec![
                self.effective_images_captures_dir().join(file_name),
                self.effective_images_dir().join(file_name),
                self.app_data_dir.join("captures").join(file_name),
            ],
        };
        candidates
            .into_iter()
            .find(|p| p.is_file() && self.is_path_inside_managed_storage(p))
    }

    /// Resolves a stored clipboard image path even across moved portable folders or synced Cloud/NAS PCs.
    pub fn resolve_existing_clipboard_image_path(&self, stored_path: &str) -> Option<PathBuf> {
        let trimmed = stored_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let direct = PathBuf::from(trimmed);
        if direct.is_file() && self.is_path_inside_managed_storage(&direct) {
            return Some(direct);
        }
        let file_name = extract_cross_platform_file_name(trimmed)?;
        let candidates = [
            self.effective_clipboard_images_dir().join(file_name),
            self.effective_clipboard_dir().join(file_name),
            self.app_data_dir.join("clipboard").join(file_name),
        ];
        candidates
            .into_iter()
            .find(|p| p.is_file() && self.is_path_inside_managed_storage(p))
    }

    /// Removes `frame_id` from the in-memory `PixelFrameStore` only when NO active Pin,
    /// Split-Screen Reference Dock item, Dual-Image Compare slot, active capture session, or open
    /// OCR window still references it. Prevents premature use-after-free broken images and closes
    /// pinned-frame RAM leaks when consumers are removed or replaced.
    /// Pushes a newly captured screenshot card into the Quick Access floating stack (capped at 6)
    /// and safely releases any unreferenced frame evicted from the tail.
    pub fn push_quick_access_item(&self, item: QuickAccessItem) -> Vec<QuickAccessItem> {
        const MAX_QUICK_ACCESS_ITEMS: usize = 6;
        let mut evicted_fids = Vec::new();
        let snapshot = if let Ok(mut list) = self.quick_access_items.lock() {
            list.retain(|it| it.id != item.id);
            list.insert(0, item);
            while list.len() > MAX_QUICK_ACCESS_ITEMS {
                if let Some(old) = list.pop() {
                    evicted_fids.push(old.frame_id);
                }
            }
            list.clone()
        } else {
            Vec::new()
        };
        for fid in evicted_fids {
            let _ = self.release_frame_if_unreferenced(&fid);
        }
        snapshot
    }

    pub fn release_frame_if_unreferenced(&self, frame_id: &str) -> bool {
        let fid = frame_id.trim();
        if fid.is_empty() {
            return false;
        }
        if self
            .pins
            .lock()
            .is_ok_and(|pins| pins.iter().any(|p| p.frame_id == fid))
        {
            return false;
        }
        if self
            .split_dock
            .lock()
            .is_ok_and(|dock| dock.items.iter().any(|it| it.frame_id == fid))
        {
            return false;
        }
        if self.split_compare.lock().is_ok_and(|cmp| {
            cmp.left.as_ref().is_some_and(|s| s.frame_id == fid)
                || cmp.right.as_ref().is_some_and(|s| s.frame_id == fid)
        }) {
            return false;
        }
        if self
            .active_capture
            .lock()
            .is_ok_and(|cap| cap.as_ref().is_some_and(|c| c.frame_id == fid))
        {
            return false;
        }
        if self
            .active_ocr
            .lock()
            .is_ok_and(|ocr| ocr.as_ref().is_some_and(|o| o.source_frame_id == fid))
        {
            return false;
        }
        if self
            .staging_shelf
            .lock()
            .is_ok_and(|shelf| shelf.iter().any(|it| it.frame_id == fid))
        {
            return false;
        }
        if self
            .active_video_export
            .lock()
            .is_ok_and(|vid| vid.as_ref().is_some_and(|v| v.cover_frame_id == fid))
        {
            return false;
        }
        if self
            .active_photo_editor
            .lock()
            .is_ok_and(|ph| ph.as_ref().is_some_and(|p| p.frame_id == fid))
        {
            return false;
        }
        if self
            .quick_access_items
            .lock()
            .is_ok_and(|qa| qa.iter().any(|it| it.frame_id == fid))
        {
            return false;
        }
        if let Ok(mut frames) = self.frames.lock() {
            let existed = frames.get(fid).is_some();
            frames.remove(fid);
            return existed;
        }
        false
    }

    pub fn default_ocr_options(&self) -> OcrRecognizeOptions {
        self.settings
            .lock()
            .map(|s| OcrRecognizeOptions {
                engine_mode: s.ocr_engine_mode,
                language: s.ocr_preferred_language.clone(),
                enhance_preprocessing: s.ocr_enhance_preprocessing,
            })
            .unwrap_or_default()
    }

    pub fn recognize_frame_ocr(
        &self,
        frame: &RgbaFrame,
        source_frame_id: &str,
        override_opts: Option<OcrRecognizeOptions>,
    ) -> Result<OcrResultData, String> {
        let opts = override_opts.unwrap_or_else(|| self.default_ocr_options());
        pinshot_platform::recognize_rgba_unified(
            Some(&self.app_data_dir),
            frame,
            source_frame_id,
            &opts,
        )
        .map_err(|e| e.to_string())
    }

    pub fn should_exclude_self_during_recording(&self) -> bool {
        self.exclude_self_active.load(Ordering::SeqCst)
    }

    pub fn is_scroll_capture_active(&self) -> bool {
        self.scroll_session.lock().is_ok_and(|g| g.is_some())
    }

    pub fn is_pin_group_visible(&self, group_id: &str) -> bool {
        self.pin_groups
            .lock()
            .ok()
            .and_then(|groups| groups.iter().find(|g| g.id == group_id).map(|g| g.visible))
            .unwrap_or(true)
    }

    pub fn is_pin_window_group_visible(&self, window_label: &str) -> bool {
        let group_id = self.pins.lock().ok().and_then(|pins| {
            pins.iter()
                .find(|p| p.window_label == window_label)
                .map(|p| p.group_id.clone())
        });
        match group_id {
            Some(gid) => self.is_pin_group_visible(&gid),
            None => true,
        }
    }

    pub fn is_privacy_consent_accepted(&self) -> bool {
        self.privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false)
    }

    pub fn invalidate_entitlement_cache(&self) {
        if let Ok(mut cache) = self.cached_entitlement.lock() {
            *cache = None;
        }
    }

    pub fn persist_privacy_consent(&self, consent: &PrivacyConsentState) {
        self.invalidate_entitlement_cache();
        save_json_atomic(&self.app_data_dir.join("privacy.json"), consent);
    }

    pub fn persist_media_sources(&self, sources: &[MediaSourceConfig]) {
        save_json_atomic(&self.app_data_dir.join("media_sources.json"), &sources);
    }

    pub fn persist_poster_wall(&self, items: &[MediaPosterItem]) {
        save_json_atomic(&self.app_data_dir.join("poster_wall.json"), &items);
    }

    pub fn persist_vocab_cards(&self, cards: &[VocabCardItem]) {
        save_json_atomic(&self.app_data_dir.join("vocab_cards.json"), &cards);
    }

    /// Schedules `history.json` to be rewritten from the current `history` list. Cheap: the
    /// JSON encoding happens later on the writer thread. Safe to call while holding the lock.
    pub fn persist_history(&self) {
        self.history_writer.mark_dirty();
    }

    /// Removes a history entry by ID, persists the updated list, deletes its disk image and
    /// thumbnail files, and releases its in-memory frame if no other module references it.
    pub fn remove_history_item_and_files(&self, history_id: &str) -> bool {
        let removed = {
            let Ok(mut guard) = self.history.lock() else {
                return false;
            };
            let Some(pos) = guard.iter().position(|h| h.id == history_id) else {
                return false;
            };
            let item = guard.remove(pos);
            self.persist_history();
            item
        };
        self.delete_history_item_files(&removed);
        true
    }

    /// Deletes the media file, cover and cached thumbnails of a history item that has already
    /// been taken out of the history list, and releases its in-memory frame.
    /// Confines all deletions strictly to PinShot's managed storage roots.
    pub fn delete_history_item_files(&self, removed: &CaptureHistoryItem) {
        if !removed.file_path.is_empty() {
            if let Some(resolved) =
                self.resolve_existing_media_path(&removed.file_path, removed.kind)
            {
                let _ = fs::remove_file(&resolved);
                if removed.kind == CaptureHistoryKind::Recording {
                    for suffix in [".pinshot-rec.json", ".pinshot-studio.json"] {
                        let mut sidecar = resolved.as_os_str().to_os_string();
                        sidecar.push(suffix);
                        let sidecar_path = PathBuf::from(sidecar);
                        if self.is_path_inside_managed_storage(&sidecar_path) {
                            let _ = fs::remove_file(&sidecar_path);
                        }
                    }
                }
            }
        }
        if let Some(thumb) = &removed.thumbnail_path {
            let tp = Path::new(thumb);
            if self.is_path_inside_managed_storage(tp) {
                let _ = fs::remove_file(tp);
            }
        }
        self.remove_cached_thumbnail(&removed.id);
        if removed.frame_id != removed.id {
            self.remove_cached_thumbnail(&removed.frame_id);
        }
        let _ = self.release_frame_if_unreferenced(&removed.frame_id);
    }

    /// Auto-cleanup: removes screenshot history items (and their files) older than `days` days.
    /// Recordings and GIFs are kept, since they are usually saved on purpose. `days == 0` is off.
    pub fn prune_history_older_than_days(&self, days: u32) -> usize {
        if days == 0 {
            return 0;
        }
        let cutoff = now_epoch_ms().saturating_sub(u64::from(days).saturating_mul(86_400_000));
        let removed: Vec<CaptureHistoryItem> = {
            let Ok(mut guard) = self.history.lock() else {
                return 0;
            };
            let (expired, kept): (Vec<CaptureHistoryItem>, Vec<CaptureHistoryItem>) =
                std::mem::take(&mut *guard).into_iter().partition(|item| {
                    item.created_at > 0
                        && item.created_at < cutoff
                        && !item.starred
                        && !matches!(
                            item.kind,
                            CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
                        )
                });
            *guard = kept;
            if !expired.is_empty() {
                self.persist_history();
            }
            expired
        };
        for item in &removed {
            self.delete_history_item_files(item);
        }
        removed.len()
    }

    /// Schedules `clipboard.json` to be rewritten from the current `clipboard_entries` list.
    /// Cheap: the JSON encoding happens later on the writer thread. Safe to call while holding
    /// the lock.
    pub fn persist_clipboard_entries(&self) {
        self.clipboard_writer.mark_dirty();
    }

    pub fn flush_pending_persistence(&self) {
        self.history_writer.flush_now();
        self.clipboard_writer.flush_now();
    }

    /// Gracefully finalizes any active MP4 recording (writing valid `moov` trailers) and cancels
    /// active GIF / scroll sessions before process exit so no corrupt media files remain on disk.
    pub fn finalize_active_media_on_exit(&self) {
        self.stop_recording_vu_emitter();
        if let Some(rec) = self.video_recorder.lock().ok().and_then(|mut g| g.take()) {
            let _ = rec.stop();
        }
        if let Some(gif) = self.gif_recorder.lock().ok().and_then(|mut g| g.take()) {
            gif.cancel();
        }
        if let Some(scroll) = self.scroll_session.lock().ok().and_then(|mut g| g.take()) {
            scroll.cancel();
        }
        if let Some(mut sop) = self.sop_recorder.lock().ok().and_then(|mut g| g.take()) {
            let _ = sop.stop_and_join();
        }
        if let Ok(mut cancel_guard) = self.whisper_cancel.lock() {
            if let Some(flag) = cancel_guard.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn set_background_ocr_sender(&self, tx: SyncSender<BgOcrJob>) {
        let _ = self.bg_ocr_tx.set(tx);
    }

    pub fn enqueue_background_ocr(&self, job: BgOcrJob) -> bool {
        self.bg_ocr_tx
            .get()
            .is_some_and(|tx| tx.try_send(job).is_ok())
    }

    /// Current "auto-burn sensitive clipboard text after N seconds" setting (0 = off).
    pub fn clipboard_sensitive_burn_secs(&self) -> u32 {
        self.settings
            .lock()
            .map(|s| s.clipboard_sensitive_auto_burn_secs)
            .unwrap_or(300)
    }

    pub fn ingest_clipboard_text(
        &self,
        raw_text: String,
        note: String,
        pinned: bool,
    ) -> Option<ClipboardEntry> {
        self.ingest_clipboard_text_with_source(raw_text, note, pinned, String::new(), String::new())
    }

    pub fn ingest_clipboard_text_with_source(
        &self,
        raw_text: String,
        note: String,
        pinned: bool,
        source_app: String,
        source_title: String,
    ) -> Option<ClipboardEntry> {
        if raw_text.trim().is_empty() {
            return None;
        }
        let text: String = raw_text.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
        let (kind, color_hex) = classify_clipboard_text(&text);
        let hash = compute_clipboard_text_hash(&text);
        let now = now_epoch_ms();
        let sensitive = detect_sensitive_clipboard_text(&text);
        let is_sensitive = sensitive.is_some();
        let sensitive_label = sensitive.unwrap_or("").to_string();
        let (max_items, burn_secs) = self
            .settings
            .lock()
            .map(|s| {
                (
                    clamp_clipboard_max_items(s.clipboard_max_items as usize),
                    s.clipboard_sensitive_auto_burn_secs,
                )
            })
            .unwrap_or((pinshot_core::DEFAULT_CLIPBOARD_MAX_ITEMS, 300));
        let expires_at = sensitive_burn_deadline(is_sensitive, pinned, burn_secs, now);
        let preview_text = if is_sensitive {
            mask_sensitive_clipboard_preview(&text)
        } else {
            make_clipboard_preview(&text, CLIPBOARD_PREVIEW_CHARS)
        };
        let incoming = ClipboardEntry {
            id: format!("cb_{}", uuid::Uuid::new_v4().simple()),
            kind,
            content_hash: hash.clone(),
            preview_text,
            byte_size: text.len() as u64,
            char_count: text.chars().count(),
            line_count: text.lines().count().max(1),
            text_content: text,
            image_path: None,
            frame_id: String::new(),
            image_width: 0,
            image_height: 0,
            color_hex,
            source_app: source_app.trim().chars().take(64).collect(),
            source_title: source_title.trim().chars().take(120).collect(),
            ocr_text: String::new(),
            is_sensitive,
            sensitive_label,
            expires_at,
            pinned,
            note: note.trim().to_string(),
            created_at: now,
            updated_at: now,
            copy_count: 1,
        };

        let (result, evicted) = {
            let mut guard = self
                .clipboard_entries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let evicted = upsert_clipboard_entry(&mut guard, incoming, max_items);
            let top = guard.first().cloned();
            self.persist_clipboard_entries();
            (top, evicted)
        };

        self.cleanup_evicted_clipboard_entries(evicted);
        if let Ok(mut last) = self.clipboard_last_hash.lock() {
            *last = Some(hash);
        }
        if let Some(ref item) = result {
            if self.clipboard_queue_mode.load(Ordering::SeqCst) {
                if let Ok(mut q) = self.clipboard_queue.lock() {
                    if q.len() < 50 && !q.contains(&item.id) {
                        q.push(item.id.clone());
                    }
                }
            }
        }
        result
    }

    pub fn ingest_clipboard_image(&self, frame: &RgbaFrame) -> Option<ClipboardEntry> {
        self.ingest_clipboard_image_with_source(frame, String::new(), String::new())
    }

    pub fn ingest_clipboard_image_with_source(
        &self,
        frame: &RgbaFrame,
        source_app: String,
        source_title: String,
    ) -> Option<ClipboardEntry> {
        self.ingest_clipboard_image_with_source_and_hash(frame, source_app, source_title, None)
    }

    /// Same as [`Self::ingest_clipboard_image_with_source`], but reuses a content hash the caller
    /// already computed (the clipboard watcher hashes every new image for dedup), so a 4K
    /// screenshot is not SHA-256 hashed twice per copy.
    pub fn ingest_clipboard_image_with_source_and_hash(
        &self,
        frame: &RgbaFrame,
        source_app: String,
        source_title: String,
        precomputed_hash: Option<String>,
    ) -> Option<ClipboardEntry> {
        if frame.width == 0 || frame.height == 0 {
            return None;
        }
        let hash = precomputed_hash
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| compute_clipboard_rgba_hash(frame.width, frame.height, &frame.rgba));
        let candidate_existing: Option<(String, String, u64)> =
            self.clipboard_entries.lock().ok().and_then(|guard| {
                guard.iter().find(|e| e.content_hash == hash).and_then(|e| {
                    let p = e.image_path.as_deref()?;
                    Some((e.id.clone(), p.to_string(), e.byte_size))
                })
            });
        let existing_file = candidate_existing.filter(|(_, p, _)| {
            let pb = Path::new(p);
            pb.is_file() && self.is_path_inside_managed_storage(pb)
        });

        let (id, image_path, byte_size) = if let Some((eid, epath, esize)) = existing_file {
            (eid, epath, esize)
        } else {
            let new_id = format!("cb_{}", uuid::Uuid::new_v4().simple());
            let path = self
                .effective_clipboard_images_dir()
                .join(format!("{new_id}.png"));
            let png = encode_rgba_png_fast(frame).ok()?;
            fs::write(&path, &png).ok()?;
            (
                new_id,
                path.to_string_lossy().into_owned(),
                png.len() as u64,
            )
        };

        let now = now_epoch_ms();
        let incoming = ClipboardEntry {
            id: id.clone(),
            kind: ClipboardItemKind::Image,
            content_hash: hash.clone(),
            text_content: String::new(),
            preview_text: format!("图片 {}×{}", frame.width, frame.height),
            image_path: Some(image_path),
            frame_id: id,
            image_width: frame.width,
            image_height: frame.height,
            byte_size,
            char_count: 0,
            line_count: 0,
            color_hex: None,
            source_app: source_app.trim().chars().take(64).collect(),
            source_title: source_title.trim().chars().take(120).collect(),
            ocr_text: String::new(),
            is_sensitive: false,
            sensitive_label: String::new(),
            expires_at: None,
            pinned: false,
            note: String::new(),
            created_at: now,
            updated_at: now,
            copy_count: 1,
        };

        let max_items = self
            .settings
            .lock()
            .map(|s| clamp_clipboard_max_items(s.clipboard_max_items as usize))
            .unwrap_or(pinshot_core::DEFAULT_CLIPBOARD_MAX_ITEMS);

        let (result, evicted) = {
            let mut guard = self
                .clipboard_entries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let evicted = upsert_clipboard_entry(&mut guard, incoming, max_items);
            let top = guard.first().cloned();
            self.persist_clipboard_entries();
            (top, evicted)
        };

        self.cleanup_evicted_clipboard_entries(evicted);
        if let Ok(mut last) = self.clipboard_last_hash.lock() {
            *last = Some(hash);
        }
        if let Some(ref item) = result {
            if self.clipboard_queue_mode.load(Ordering::SeqCst) {
                if let Ok(mut q) = self.clipboard_queue.lock() {
                    if q.len() < 50 && !q.contains(&item.id) {
                        q.push(item.id.clone());
                    }
                }
            }
        }
        result
    }

    /// Cleans up managed image files, cached JPEG thumbnails, and stale paste-queue references
    /// for clipboard entries evicted during capacity trimming or Cloud/NAS sync merges.
    /// Must be called outside `self.clipboard_entries.lock()`.
    pub fn cleanup_evicted_clipboard_entries(&self, evicted: Vec<ClipboardEntry>) {
        if evicted.is_empty() {
            return;
        }
        let evicted_ids: std::collections::HashSet<String> =
            evicted.iter().map(|e| e.id.clone()).collect();
        if let Ok(mut q) = self.clipboard_queue.lock() {
            q.retain(|id| !evicted_ids.contains(id));
        }
        for old in evicted {
            if let Some(path) = old.image_path {
                if !path.is_empty() && self.is_path_inside_managed_storage(Path::new(&path)) {
                    let _ = fs::remove_file(path);
                }
            }
            self.remove_cached_thumbnail(&old.id);
        }
    }

    pub fn update_clipboard_entry_ocr_text(&self, entry_id: &str, ocr_text: &str) -> bool {
        let trimmed: String = ocr_text.trim().chars().take(4000).collect();
        if trimmed.is_empty() {
            return false;
        }
        let mut guard = self
            .clipboard_entries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(item) = guard.iter_mut().find(|e| e.id == entry_id) else {
            return false;
        };
        item.ocr_text = trimmed;
        self.persist_clipboard_entries();
        true
    }

    pub fn purge_expired_sensitive_clipboard_entries(&self) -> usize {
        let now = now_epoch_ms();
        let removed = {
            let mut guard = self
                .clipboard_entries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let removed = purge_expired_clipboard_entries(&mut guard, now);
            if !removed.is_empty() {
                self.persist_clipboard_entries();
            }
            removed
        };
        if !removed.is_empty() {
            if let Ok(mut q) = self.clipboard_queue.lock() {
                q.retain(|id| !removed.iter().any(|r| r.id == *id));
            }
            for item in &removed {
                if let Some(ref path) = item.image_path {
                    if !path.is_empty() && self.is_path_inside_managed_storage(Path::new(path)) {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
        removed.len()
    }

    /// Resolves persisted clipboard image bytes on disk for `pinshot://localhost/frame/<cb_id>`.
    pub fn resolve_clipboard_media_bytes(&self, frame_id: &str) -> Option<(Vec<u8>, &'static str)> {
        let image_path = {
            let guard = self.clipboard_entries.lock().ok()?;
            let entry = guard
                .iter()
                .find(|e| e.frame_id == frame_id || e.id == frame_id)?;
            entry.image_path.clone()?
        };
        let resolved = self.resolve_existing_clipboard_image_path(&image_path)?;
        let bytes = fs::read(&resolved).ok()?;
        Some((bytes, "image/png"))
    }

    pub fn load_clipboard_frame(&self, entry_id: &str) -> Option<RgbaFrame> {
        let image_path = {
            let guard = self.clipboard_entries.lock().ok()?;
            let entry = guard
                .iter()
                .find(|e| e.id == entry_id || e.frame_id == entry_id)?;
            entry.image_path.clone()?
        };
        let resolved = self.resolve_existing_clipboard_image_path(&image_path)?;
        decode_image_file(&resolved).ok()
    }

    pub fn persist_pin_groups(&self, groups: &[PinGroupInfo]) {
        save_json_atomic(&self.app_data_dir.join("pin_groups.json"), groups);
    }

    pub fn persist_color_swatches(&self, swatches: &[ColorSwatchItem]) {
        save_json_atomic(&self.app_data_dir.join("swatches.json"), swatches);
    }

    pub fn persist_funnel_metrics(&self, metrics: &LocalFunnelMetrics) {
        save_json_atomic(&self.app_data_dir.join("funnel.json"), metrics);
    }

    pub fn add_color_swatch(&self, swatch: ColorSwatchItem) -> Vec<ColorSwatchItem> {
        let mut guard = self
            .color_swatches
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|s| !s.hex.eq_ignore_ascii_case(&swatch.hex));
        guard.insert(0, swatch);
        guard.truncate(MAX_COLOR_SWATCHES);
        let snapshot = guard.clone();
        self.persist_color_swatches(&snapshot);
        snapshot
    }

    pub fn increment_completed_capture_count(&self) {
        let mut guard = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        guard.completed_capture_count = guard.completed_capture_count.saturating_add(1);
        self.persist_settings(&guard);
    }

    pub fn record_history_item(&self, item: CaptureHistoryItem) {
        let evicted: Vec<CaptureHistoryItem> = {
            let mut guard = self.history.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(0, item);
            let mut dropped = Vec::new();
            while guard.len() > MAX_HISTORY_ITEMS {
                // Drop the oldest record that is not starred; starred ones are only removed by hand.
                let Some(oldest_unstarred) = guard.iter().rposition(|h| !h.starred) else {
                    break;
                };
                dropped.push(guard.remove(oldest_unstarred));
            }
            self.persist_history();
            dropped
        };
        // Clean disk files, cached thumbnails, and unreferenced RGBA frames outside the history lock.
        for removed in &evicted {
            self.delete_history_item_files(removed);
        }
    }

    pub fn save_capture_to_history_if_enabled(
        &self,
        frame: &RgbaFrame,
        title: &str,
        kind: CaptureHistoryKind,
        ocr_preview: &str,
    ) -> Option<CaptureHistoryItem> {
        let auto_save = self
            .settings
            .lock()
            .map(|s| s.auto_save_to_history)
            .unwrap_or(true);
        if !auto_save {
            return None;
        }
        self.save_capture_to_history_always(frame, title, kind, ocr_preview)
    }

    pub fn save_capture_to_history_always(
        &self,
        frame: &RgbaFrame,
        title: &str,
        kind: CaptureHistoryKind,
        ocr_preview: &str,
    ) -> Option<CaptureHistoryItem> {
        let id = format!("hist_{}", uuid::Uuid::new_v4().simple());
        let path = self
            .effective_images_captures_dir()
            .join(format!("{id}.png"));
        let png = encode_rgba_png_fast(frame).ok()?;
        fs::write(&path, &png).ok()?;
        let trimmed_ocr = ocr_preview.trim();
        let ocr_indexed = !trimmed_ocr.is_empty();
        let ocr_full_text: String = trimmed_ocr.chars().take(4000).collect();
        let ocr_short: String = trimmed_ocr.chars().take(200).collect();
        let item = CaptureHistoryItem {
            id: id.clone(),
            frame_id: id,
            file_path: path.to_string_lossy().into_owned(),
            title: title.to_string(),
            kind,
            width: frame.width,
            height: frame.height,
            created_at: now_epoch_ms(),
            file_size_bytes: png.len() as u64,
            ocr_preview: ocr_short,
            ocr_full_text,
            ocr_indexed,
            thumbnail_path: None,
            starred: false,
        };
        self.record_history_item(item.clone());
        Some(item)
    }

    pub fn update_history_ocr_text(&self, history_id: &str, full_text: &str) -> bool {
        let trimmed = full_text.trim();
        let full: String = trimmed.chars().take(4000).collect();
        let preview: String = trimmed.chars().take(200).collect();
        let mut guard = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let Some(item) = guard.iter_mut().find(|h| h.id == history_id) else {
            return false;
        };
        item.ocr_full_text = full;
        item.ocr_preview = preview;
        item.ocr_indexed = true;
        self.persist_history();
        true
    }

    /// Registers an on-disk video file for zero-copy HTTP 206 streaming via `pinshot://localhost/media/<id>`.
    /// Uses strict FIFO eviction so newly opened / active playback entries are never evicted at random.
    pub fn register_media_file(&self, path: &Path) -> String {
        let mut guard = self.media_files.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = guard.iter().position(|(_, p)| p.as_path() == path) {
            if let Some(entry) = guard.remove(pos) {
                let id = entry.0.clone();
                guard.push_back(entry);
                return id;
            }
        }
        while guard.len() >= 32 {
            let _ = guard.pop_front();
        }
        let media_id = format!("media_{}", uuid::Uuid::new_v4().simple());
        guard.push_back((media_id.clone(), path.to_path_buf()));
        media_id
    }

    /// Resolves a registered media ID back to its on-disk video path (falling back to persisted recording history).
    pub fn resolve_media_file_path(&self, media_id: &str) -> Option<PathBuf> {
        if let Ok(guard) = self.media_files.lock() {
            if let Some((_, path)) = guard.iter().find(|(id, _)| id == media_id) {
                if path.is_file() {
                    return Some(path.clone());
                }
            }
        }
        let (file_path, kind) = {
            let guard = self.history.lock().ok()?;
            let item = guard
                .iter()
                .find(|h| h.id == media_id || h.frame_id == media_id)?;
            (item.file_path.clone(), item.kind)
        };
        self.resolve_existing_media_path(&file_path, kind)
    }

    /// Resolves persisted history thumbnail/image bytes on disk when an in-memory frame has been evicted or after restart.
    pub fn resolve_history_media_bytes(&self, frame_id: &str) -> Option<(Vec<u8>, &'static str)> {
        let (candidate_path, kind) = {
            let guard = self.history.lock().ok()?;
            let item = guard
                .iter()
                .find(|h| h.frame_id == frame_id || h.id == frame_id)?;
            let thumb = item
                .thumbnail_path
                .as_deref()
                .filter(|p| !p.trim().is_empty());
            if let Some(t) = thumb {
                (t.to_string(), item.kind)
            } else if item.kind != CaptureHistoryKind::Recording && !item.file_path.is_empty() {
                (item.file_path.clone(), item.kind)
            } else {
                return None;
            }
        };

        let resolved = self.resolve_existing_media_path(&candidate_path, kind)?;
        let bytes = fs::read(&resolved).ok()?;
        let lower = resolved.to_string_lossy().to_ascii_lowercase();
        let mime = if lower.ends_with(".gif") {
            "image/gif"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else {
            "image/png"
        };
        Some((bytes, mime))
    }

    /// Loads an RGBA frame from the in-memory `PixelFrameStore`, transparently falling back to
    /// decoding the persisted history image file on disk (so History OCR/QR works after restart).
    pub fn load_frame_or_history(&self, frame_id: &str) -> Option<Arc<RgbaFrame>> {
        if let Ok(store) = self.frames.lock() {
            if let Some(found) = store.get(frame_id) {
                return Some(found);
            }
        }
        let (file_path, kind) = {
            let guard = self.history.lock().ok()?;
            let item = guard
                .iter()
                .find(|h| h.frame_id == frame_id || h.id == frame_id)?;
            if matches!(item.kind, CaptureHistoryKind::Recording) || item.file_path.is_empty() {
                return None;
            }
            (item.file_path.clone(), item.kind)
        };
        let resolved = self.resolve_existing_media_path(&file_path, kind)?;
        decode_image_file(&resolved).ok().map(Arc::new)
    }

    pub fn remove_cached_thumbnail(&self, id: &str) {
        if is_valid_thumb_id(id) {
            let _ = fs::remove_file(self.effective_images_thumbs_dir().join(format!("{id}.jpg")));
            let _ = fs::remove_file(self.app_data_dir.join("thumbs").join(format!("{id}.jpg")));
        }
    }

    /// Resolves (or lazily generates & disk-caches) a lightweight JPEG thumbnail (max 480px)
    /// for History & Clipboard list views so lists never decode full-resolution 4K PNGs.
    pub fn resolve_thumbnail_bytes(&self, id: &str) -> Option<(Vec<u8>, &'static str)> {
        if !is_valid_thumb_id(id) {
            return None;
        }
        let thumb_dir = self.effective_images_thumbs_dir();
        let cache_path = thumb_dir.join(format!("{id}.jpg"));
        if let Ok(cached) = fs::read(&cache_path) {
            if !cached.is_empty() {
                return Some((cached, "image/jpeg"));
            }
        }

        // 1. Check persisted History items first
        enum ThumbSource {
            PrebuiltFile(PathBuf),
            DecodeFile(PathBuf),
            InMemory(Arc<RgbaFrame>),
        }

        let source = {
            let hist_lookup = self.history.lock().ok().and_then(|guard| {
                let item = guard.iter().find(|h| h.frame_id == id || h.id == id)?;
                if let Some(t) = item
                    .thumbnail_path
                    .as_deref()
                    .filter(|p| !p.trim().is_empty())
                {
                    return Some(Some((t.to_string(), item.kind, true)));
                }
                if matches!(
                    item.kind,
                    CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
                ) {
                    return Some(None);
                }
                if !item.file_path.is_empty() {
                    return Some(Some((item.file_path.clone(), item.kind, false)));
                }
                Some(None)
            });

            match hist_lookup {
                Some(Some((raw_path, kind, is_prebuilt))) => {
                    let resolved = self.resolve_existing_media_path(&raw_path, kind)?;
                    Some(if is_prebuilt {
                        ThumbSource::PrebuiltFile(resolved)
                    } else {
                        ThumbSource::DecodeFile(resolved)
                    })
                }
                Some(None) => return None,
                None => {
                    let cb_path = self.clipboard_entries.lock().ok().and_then(|guard| {
                        guard
                            .iter()
                            .find(|e| e.frame_id == id || e.id == id)
                            .and_then(|e| e.image_path.clone())
                            .filter(|p| !p.trim().is_empty())
                    });
                    if let Some(p) = cb_path {
                        let resolved = self.resolve_existing_clipboard_image_path(&p)?;
                        Some(ThumbSource::DecodeFile(resolved))
                    } else {
                        self.frames
                            .lock()
                            .ok()
                            .and_then(|store| store.get(id))
                            .map(ThumbSource::InMemory)
                    }
                }
            }
        }?;

        // Borrow in-memory frames instead of deep-copying them: a 4K capture is ~33 MB of RGBA.
        let decoded_holder: RgbaFrame;
        let in_memory_holder: Arc<RgbaFrame>;
        let frame: &RgbaFrame = match source {
            ThumbSource::PrebuiltFile(path) => {
                let bytes = fs::read(&path).ok()?;
                let lower = path.to_string_lossy().to_ascii_lowercase();
                let mime = if lower.ends_with(".gif") {
                    "image/gif"
                } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    "image/jpeg"
                } else if lower.ends_with(".webp") {
                    "image/webp"
                } else {
                    "image/png"
                };
                return Some((bytes, mime));
            }
            ThumbSource::DecodeFile(path) => {
                decoded_holder = decode_image_file(&path).ok()?;
                &decoded_holder
            }
            ThumbSource::InMemory(arc_frame) => {
                in_memory_holder = arc_frame;
                &in_memory_holder
            }
        };

        if frame.width == 0 || frame.height == 0 {
            return None;
        }
        let max_side = frame.width.max(frame.height);
        let resized_holder: RgbaFrame;
        let thumb_frame: &RgbaFrame = if max_side > THUMBNAIL_MAX_SIDE_PX {
            let scale = f64::from(THUMBNAIL_MAX_SIDE_PX) / f64::from(max_side);
            let tw = ((f64::from(frame.width) * scale).round() as u32).max(1);
            let th = ((f64::from(frame.height) * scale).round() as u32).max(1);
            resized_holder = resize_rgba_bilinear_platform(frame, tw, th);
            &resized_holder
        } else {
            frame
        };

        let jpeg = encode_rgba_image(thumb_frame, ImageExportFormat::Jpeg, 82).ok()?;
        let _ = fs::create_dir_all(&thumb_dir);
        write_bytes_atomic(&cache_path, &jpeg);
        Some((jpeg, "image/jpeg"))
    }

    pub fn prune_orphaned_history_files(&self) -> u32 {
        self.prune_orphaned_history_files_older_than(Duration::ZERO)
    }

    /// Like [`Self::prune_orphaned_history_files`], but never deletes files modified within
    /// `min_age`. Used by the deferred startup sweep so a capture, clipboard image or thumbnail that
    /// is being written while the sweep runs (file written before its list entry) is never removed.
    pub fn prune_orphaned_history_files_older_than(&self, min_age: Duration) -> u32 {
        let mut live_paths: HashSet<String> = HashSet::new();
        let mut live_ids: HashSet<String> = HashSet::new();
        if let Ok(items) = self.history.lock() {
            for item in items.iter() {
                if !item.id.is_empty() {
                    live_ids.insert(item.id.clone());
                }
                if !item.frame_id.is_empty() {
                    live_ids.insert(item.frame_id.clone());
                }
                if !item.file_path.is_empty() {
                    live_paths.insert(item.file_path.clone());
                }
                if let Some(thumb) = &item.thumbnail_path {
                    if !thumb.is_empty() {
                        live_paths.insert(thumb.clone());
                    }
                }
            }
        }
        if let Ok(entries) = self.clipboard_entries.lock() {
            for item in entries.iter() {
                if !item.id.is_empty() {
                    live_ids.insert(item.id.clone());
                }
                if !item.frame_id.is_empty() {
                    live_ids.insert(item.frame_id.clone());
                }
                if let Some(path) = &item.image_path {
                    if !path.is_empty() {
                        live_paths.insert(path.clone());
                    }
                }
            }
        }
        if let Ok(shelf) = self.staging_shelf.lock() {
            for item in shelf.iter() {
                if !item.file_path.is_empty() {
                    live_paths.insert(item.file_path.clone());
                }
            }
        }
        if let Ok(active_vid) = self.active_video_export.lock() {
            if let Some(sess) = active_vid.as_ref() {
                if !sess.video_path.is_empty() {
                    live_paths.insert(sess.video_path.clone());
                }
                if !sess.cover_path.is_empty() {
                    live_paths.insert(sess.cover_path.clone());
                }
            }
        }
        if let Ok(rs) = self.recording_state.lock() {
            if !rs.output_file_path.is_empty() {
                live_paths.insert(rs.output_file_path.clone());
            }
        }
        if let Ok(gs) = self.gif_state.lock() {
            if !gs.output_path.is_empty() {
                live_paths.insert(gs.output_path.clone());
            }
        }
        if let Ok(rec) = self.gif_recorder.lock() {
            if let Some(r) = rec.as_ref() {
                live_paths.insert(r.output_path().to_string_lossy().into_owned());
            }
        }
        let mut removed = 0u32;
        let now_sys = std::time::SystemTime::now();
        let is_too_recent = |entry: &fs::DirEntry| -> bool {
            if min_age.is_zero() {
                return false;
            }
            entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|mt| now_sys.duration_since(mt).ok())
                .is_none_or(|age| age < min_age)
        };
        let mut live_filenames: HashSet<String> = HashSet::new();
        for p in &live_paths {
            if let Some(fname) = extract_cross_platform_file_name(p) {
                live_filenames.insert(fname.to_string());
                let lower = fname.to_ascii_lowercase();
                if lower.ends_with(".mp4") || lower.ends_with(".webm") {
                    live_filenames.insert(format!("{fname}.pinshot-rec.json"));
                    live_filenames.insert(format!("{fname}.pinshot-studio.json"));
                }
            }
        }

        let scan_dirs: Vec<(PathBuf, bool)> = vec![
            (self.effective_images_captures_dir(), false),
            (self.effective_images_gifs_dir(), false),
            (self.effective_videos_recordings_dir(), false),
            (self.effective_videos_covers_dir(), false),
            (self.effective_clipboard_images_dir(), false),
            (self.app_data_dir.join("transcode_tmp"), true),
        ];

        for (dir, is_transcode_tmp) in scan_dirs {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or_default();
                        // Safety guard: NEVER delete non-PinShot user files inside a custom/shared directory.
                        if !is_pinshot_managed_cache_filename(fname) {
                            continue;
                        }
                        let s = p.to_string_lossy().into_owned();
                        let should_remove = if is_transcode_tmp {
                            // Protect active in-flight transcodes (< 30 min old)
                            entry
                                .metadata()
                                .ok()
                                .and_then(|m| m.modified().ok())
                                .and_then(|mt| now_sys.duration_since(mt).ok())
                                .is_some_and(|age| age > Duration::from_secs(30 * 60))
                        } else {
                            !live_paths.contains(&s)
                                && !live_filenames.contains(fname)
                                && !is_too_recent(&entry)
                        };
                        if should_remove && fs::remove_file(&p).is_ok() {
                            removed = removed.saturating_add(1);
                        }
                    }
                }
            }
        }
        let thumbs_dir = self.effective_images_thumbs_dir();
        if let Ok(entries) = fs::read_dir(thumbs_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let keep = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|stem| live_ids.contains(stem));
                    if !keep && !is_too_recent(&entry) && fs::remove_file(&p).is_ok() {
                        removed = removed.saturating_add(1);
                    }
                }
            }
        }
        removed
    }

    pub fn get_or_init_device_id(&self) -> String {
        let mut guard = self.device_id.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.as_ref() {
            return existing.clone();
        }
        let created = get_or_create_device_id(Some(&self.app_data_dir));
        *guard = Some(created.clone());
        created
    }

    pub fn resolve_entitlement_status(&self) -> EntitlementStatus {
        const ENTITLEMENT_CACHE_TTL_MS: u64 = 15_000;
        let consented = self.is_privacy_consent_accepted();
        if !consented {
            self.invalidate_entitlement_cache();
            return EntitlementStatus::default();
        }
        let now = now_epoch_ms();
        if let Ok(cache) = self.cached_entitlement.lock() {
            if let Some((ts, ref cached)) = *cache {
                if now >= ts && now.saturating_sub(ts) < ENTITLEMENT_CACHE_TTL_MS {
                    return cached.clone();
                }
            }
        }
        let dev_id = self.get_or_init_device_id();
        let trial = self.load_and_evaluate_trial(&dev_id, now);
        let verified_license = keyring_get_secret(KEYRING_LICENSE_TOKEN, Some(&self.app_data_dir))
            .and_then(|tok| {
                verify_license_token(&tok, &DEFAULT_LICENSE_PUBLIC_KEY, &dev_id, now).ok()
            });

        let prev_yearly_seen = {
            let mut g = self
                .cached_yearly_last_seen
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if *g == 0 {
                *g = keyring_get_secret(KEYRING_YEARLY_LAST_SEEN, Some(&self.app_data_dir))
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
            }
            *g
        };
        let mut status =
            resolve_entitlement(verified_license.as_ref(), prev_yearly_seen, trial, now);

        if (status.tier == EntitlementTier::ProYearly || status.lease_expires_at > 0)
            && !status.clock_tampered
            && should_persist_yearly_last_seen(prev_yearly_seen, now)
        {
            if let Ok(mut g) = self.cached_yearly_last_seen.lock() {
                *g = now;
            }
            let _ = keyring_set_secret(
                KEYRING_YEARLY_LAST_SEEN,
                &now.to_string(),
                Some(&self.app_data_dir),
            );
        }

        if let Some(session) = self.load_fwpt_account_session() {
            status.account_logged_in = true;
            status.account_id = session.sub;
            status.account_name = session.name;
            status.account_email = session.email;
        }
        let sync_meta = self.load_account_sync_meta();
        if sync_meta.bound_devices_count > 0 {
            status.bound_devices_count = sync_meta.bound_devices_count;
        }
        if sync_meta.max_devices > 0 && status.max_devices == 0 {
            status.max_devices = sync_meta.max_devices;
        }
        if let Ok(mut cache) = self.cached_entitlement.lock() {
            *cache = Some((now, status.clone()));
        }
        status
    }

    pub fn is_pro_feature_unlocked(&self, feature: ProFeatureKey) -> bool {
        let status = self.resolve_entitlement_status();
        let pin_count = self.pins.lock().map(|p| p.len() as u32).unwrap_or(0);
        is_feature_unlocked(&status, feature, pin_count)
    }

    pub fn start_trial(&self) -> Result<EntitlementStatus, String> {
        let current = self.resolve_entitlement_status();
        if current.is_pro && current.tier != EntitlementTier::ProTrial {
            return Err("您已拥有 瞬贴 PinShot Pro 正式版授权，无需开启试用".to_string());
        }
        if current.trial.used {
            return Err("当前设备已使用过 7 天免费试用机会".to_string());
        }
        let dev_id = self.get_or_init_device_id();
        let now = now_epoch_ms();
        let record = start_new_trial(&dev_id, now);
        let json = serde_json::to_string(&record).map_err(|e| e.to_string())?;
        keyring_set_secret(KEYRING_TRIAL_RECORD, &json, Some(&self.app_data_dir))
            .map_err(|e| format!("保存试用记录失败: {e}"))?;
        self.track_funnel(|m| {
            m.trial_starts = m.trial_starts.saturating_add(1);
        });
        self.invalidate_entitlement_cache();
        Ok(self.resolve_entitlement_status())
    }

    /// Automatically activates the one-time 7-day Pro trial once privacy consent is accepted
    /// for fresh Free devices that have never trialed and show no clock tampering.
    pub fn ensure_auto_trial_if_eligible(&self) -> EntitlementStatus {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        let current = self.resolve_entitlement_status();
        if !consented || current.is_pro || current.trial.used || current.trial.clock_tampered {
            return current;
        }
        match self.start_trial() {
            Ok(updated) => updated,
            Err(_) => self.resolve_entitlement_status(),
        }
    }

    pub fn activate_license(&self, raw_token: &str) -> Result<EntitlementStatus, String> {
        let dev_id = self.get_or_init_device_id();
        let now = now_epoch_ms();
        let was_trial = self.resolve_entitlement_status().tier == EntitlementTier::ProTrial;
        self.track_funnel(|m| {
            m.purchase_attempts = m.purchase_attempts.saturating_add(1);
        });

        let verified = verify_license_token(raw_token, &DEFAULT_LICENSE_PUBLIC_KEY, &dev_id, now)?;
        keyring_set_secret(
            KEYRING_LICENSE_TOKEN,
            raw_token.trim(),
            Some(&self.app_data_dir),
        )
        .map_err(|e| format!("无法安全写入系统钥匙串: {e}"))?;

        if verified.payload.tier == EntitlementTier::ProYearly
            || verified.payload.lease_expires_at > 0
        {
            if let Ok(mut g) = self.cached_yearly_last_seen.lock() {
                *g = now;
            }
            let _ = keyring_set_secret(
                KEYRING_YEARLY_LAST_SEEN,
                &now.to_string(),
                Some(&self.app_data_dir),
            );
        }

        self.track_funnel(|m| {
            m.purchase_successes = m.purchase_successes.saturating_add(1);
            if was_trial {
                m.trial_conversions = m.trial_conversions.saturating_add(1);
            }
        });
        self.invalidate_entitlement_cache();
        Ok(self.resolve_entitlement_status())
    }

    pub fn apply_refreshed_lease_token(
        &self,
        raw_token: &str,
    ) -> Result<EntitlementStatus, String> {
        let dev_id = self.get_or_init_device_id();
        let now = now_epoch_ms();
        let verified = verify_license_token(raw_token, &DEFAULT_LICENSE_PUBLIC_KEY, &dev_id, now)?;
        keyring_set_secret(
            KEYRING_LICENSE_TOKEN,
            raw_token.trim(),
            Some(&self.app_data_dir),
        )
        .map_err(|e| format!("无法安全写入系统钥匙串: {e}"))?;

        if verified.payload.tier == EntitlementTier::ProYearly
            || verified.payload.lease_expires_at > 0
        {
            if let Ok(mut g) = self.cached_yearly_last_seen.lock() {
                *g = now;
            }
            let _ = keyring_set_secret(
                KEYRING_YEARLY_LAST_SEEN,
                &now.to_string(),
                Some(&self.app_data_dir),
            );
        }
        self.invalidate_entitlement_cache();
        Ok(self.resolve_entitlement_status())
    }

    pub fn revoke_local_license_from_server(&self) -> EntitlementStatus {
        keyring_delete_secret(KEYRING_LICENSE_TOKEN, Some(&self.app_data_dir));
        keyring_delete_secret(KEYRING_ONLINE_LICENSE_CODE, Some(&self.app_data_dir));
        self.invalidate_entitlement_cache();
        self.resolve_entitlement_status()
    }

    pub fn effective_license_server_url(&self) -> String {
        let raw = self
            .settings
            .lock()
            .map(|s| s.license_server_url.trim().to_string())
            .unwrap_or_default();
        if raw.is_empty() || !is_trusted_fwpt_license_origin(&raw) {
            DEFAULT_LICENSE_SERVER_URL.to_string()
        } else {
            raw
        }
    }

    pub fn load_fwpt_account_session(&self) -> Option<StoredFwptAccountSession> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return None;
        }
        keyring_get_secret(KEYRING_FWPT_ACCOUNT_SESSION, Some(&self.app_data_dir))
            .and_then(|raw| serde_json::from_str::<StoredFwptAccountSession>(&raw).ok())
            .filter(|s| !s.sub.trim().is_empty())
    }

    pub fn save_fwpt_account_session(
        &self,
        session: &StoredFwptAccountSession,
    ) -> Result<(), String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return Err("请先同意隐私声明后再保存 FWPT 账号凭据".to_string());
        }
        let json =
            serde_json::to_string(session).map_err(|e| format!("序列化账号会话失败: {e}"))?;
        keyring_set_secret(
            KEYRING_FWPT_ACCOUNT_SESSION,
            &json,
            Some(&self.app_data_dir),
        )
        .map_err(|e| format!("无法安全写入系统钥匙串: {e}"))?;
        self.invalidate_entitlement_cache();
        Ok(())
    }

    pub fn clear_fwpt_account_session(&self) {
        keyring_delete_secret(KEYRING_FWPT_ACCOUNT_SESSION, Some(&self.app_data_dir));
        keyring_delete_secret(KEYRING_ACCOUNT_SYNC_META, Some(&self.app_data_dir));
        self.invalidate_entitlement_cache();
    }

    /// Cancels any previous pending FWPT browser login listener and returns a fresh cancellation notifier.
    pub fn begin_fwpt_login_cancel_token(&self) -> Arc<tokio::sync::Notify> {
        let next = Arc::new(tokio::sync::Notify::new());
        if let Ok(mut guard) = self.fwpt_login_cancel.lock() {
            if let Some(prev) = guard.replace(Arc::clone(&next)) {
                prev.notify_waiters();
            }
        }
        next
    }

    /// Cancels any active FWPT browser login listener (e.g. when user clicks Cancel).
    pub fn cancel_active_fwpt_login(&self) {
        if let Ok(mut guard) = self.fwpt_login_cancel.lock() {
            if let Some(prev) = guard.take() {
                prev.notify_waiters();
            }
        }
    }

    /// Clears the stored login cancel token only if it still matches `token`.
    pub fn finish_fwpt_login_cancel_token(&self, token: &Arc<tokio::sync::Notify>) {
        if let Ok(mut guard) = self.fwpt_login_cancel.lock() {
            if guard.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, token)) {
                *guard = None;
            }
        }
    }

    pub fn load_account_sync_meta(&self) -> StoredAccountSyncMeta {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return StoredAccountSyncMeta::default();
        }
        keyring_get_secret(KEYRING_ACCOUNT_SYNC_META, Some(&self.app_data_dir))
            .and_then(|raw| serde_json::from_str::<StoredAccountSyncMeta>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_account_sync_meta(&self, meta: &StoredAccountSyncMeta) {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return;
        }
        if let Ok(json) = serde_json::to_string(meta) {
            let _ = keyring_set_secret(KEYRING_ACCOUNT_SYNC_META, &json, Some(&self.app_data_dir));
            self.invalidate_entitlement_cache();
        }
    }

    pub fn deactivate_license(&self) -> EntitlementStatus {
        keyring_delete_secret(KEYRING_LICENSE_TOKEN, Some(&self.app_data_dir));
        keyring_delete_secret(KEYRING_ONLINE_LICENSE_CODE, Some(&self.app_data_dir));
        self.invalidate_entitlement_cache();
        self.resolve_entitlement_status()
    }

    pub fn stop_recording_vu_emitter(&self) {
        if let Ok(mut guard) = self.recording_vu_stop.lock() {
            if let Some(flag) = guard.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn save_online_license_code(&self, raw_code: &str) {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        let trimmed = raw_code.trim();
        if !consented || trimmed.is_empty() {
            return;
        }
        let _ = keyring_set_secret(
            KEYRING_ONLINE_LICENSE_CODE,
            trimmed,
            Some(&self.app_data_dir),
        );
    }

    pub fn load_online_license_code(&self) -> Option<String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return None;
        }
        keyring_get_secret(KEYRING_ONLINE_LICENSE_CODE, Some(&self.app_data_dir))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn load_stored_license_token(&self) -> Option<String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return None;
        }
        keyring_get_secret(KEYRING_LICENSE_TOKEN, Some(&self.app_data_dir))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn save_upload_secret(&self, secret: &str) -> Result<(), String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return Err("请先同意隐私声明后再保存图床密钥".to_string());
        }
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            self.clear_upload_secret();
            return Ok(());
        }
        keyring_set_secret(KEYRING_UPLOAD_SECRET, trimmed, Some(&self.app_data_dir))
            .map_err(|e| format!("无法将图床密钥安全写入系统凭据库: {e}"))
    }

    pub fn load_upload_secret(&self) -> Option<String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return None;
        }
        keyring_get_secret(KEYRING_UPLOAD_SECRET, Some(&self.app_data_dir))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn has_upload_secret(&self) -> bool {
        self.load_upload_secret().is_some()
    }

    pub fn clear_upload_secret(&self) {
        keyring_delete_secret(KEYRING_UPLOAD_SECRET, Some(&self.app_data_dir));
    }

    pub fn save_translation_secret(&self, secret: &str) -> Result<(), String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return Err("请先同意隐私声明后再保存翻译接口密钥".to_string());
        }
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            self.clear_translation_secret();
            return Ok(());
        }
        keyring_set_secret(KEYRING_TRANSLATE_SECRET, trimmed, Some(&self.app_data_dir))
            .map_err(|e| format!("无法将翻译接口密钥安全写入系统凭据库: {e}"))
    }

    pub fn load_translation_secret(&self) -> Option<String> {
        let consented = self
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            return None;
        }
        keyring_get_secret(KEYRING_TRANSLATE_SECRET, Some(&self.app_data_dir))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn has_translation_secret(&self) -> bool {
        self.load_translation_secret().is_some()
    }

    pub fn clear_translation_secret(&self) {
        keyring_delete_secret(KEYRING_TRANSLATE_SECRET, Some(&self.app_data_dir));
    }

    pub fn track_funnel<F: FnOnce(&mut LocalFunnelMetrics)>(&self, updater: F) {
        let mut guard = self
            .funnel_metrics
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        updater(&mut guard);
        guard.updated_at = now_epoch_ms();
        self.persist_funnel_metrics(&guard);
    }

    pub fn track_paywall_view(&self, feature: Option<ProFeatureKey>) {
        self.track_funnel(|m| {
            m.paywall_views = m.paywall_views.saturating_add(1);
            if let Some(f) = feature {
                if let Ok(raw) = serde_json::to_string(&f) {
                    let key = raw.trim_matches('"').to_string();
                    let entry = m.feature_gate_hits.entry(key).or_insert(0);
                    *entry = entry.saturating_add(1);
                }
            }
        });
    }

    pub fn resolve_valid_pin_group_id(&self, group_id: &str) -> String {
        if let Ok(groups) = self.pin_groups.lock() {
            if groups.iter().any(|g| g.id == group_id) {
                return group_id.to_string();
            }
        }
        DEFAULT_PIN_GROUP_ID.to_string()
    }

    pub fn read_recent_crash_summary(&self) -> String {
        let content = match fs::read_to_string(&self.crash_log_path) {
            Ok(c) => c,
            Err(_) => return "none".to_string(),
        };
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return "none".to_string();
        }
        let latest = lines.last().copied().unwrap_or_default();
        let preview: String = latest.chars().take(140).collect();
        format!("{} recent (latest: {})", lines.len(), preview)
    }

    pub fn masked_device_id(&self) -> String {
        let guard = self.device_id.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_deref() {
            Some(id) => mask_sensitive_id(id),
            None => "<pre-consent>".to_string(),
        }
    }

    fn load_and_evaluate_trial(&self, device_id: &str, now_ms: u64) -> TrialStatus {
        let stored_opt: Option<StoredTrialRecord> =
            keyring_get_secret(KEYRING_TRIAL_RECORD, Some(&self.app_data_dir))
                .and_then(|txt| serde_json::from_str(&txt).ok());
        let Some(record) = stored_opt else {
            return TrialStatus {
                device_id: device_id.to_string(),
                ..TrialStatus::default()
            };
        };
        let (status, updated) = evaluate_trial_record(&record, now_ms);
        if updated != record {
            if let Ok(json) = serde_json::to_string(&updated) {
                let _ = keyring_set_secret(KEYRING_TRIAL_RECORD, &json, Some(&self.app_data_dir));
            }
        }
        status
    }
}

/// Verifies that a license/account API endpoint belongs to an official HTTPS `fwpt.cn` origin
/// (with local loopback permitted solely in debug/test builds), preventing OneID Bearer token
/// exfiltration or remote license revocation via tampered settings.
pub fn is_trusted_fwpt_license_origin(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    if parsed.scheme() == "https" && (host == "fwpt.cn" || host.ends_with(".fwpt.cn")) {
        return true;
    }
    cfg!(any(debug_assertions, test))
        && parsed.scheme() == "http"
        && matches!(host.as_str(), "127.0.0.1" | "localhost")
}

static REGISTERED_APP_DATA_DIR: std::sync::RwLock<Option<PathBuf>> =
    std::sync::RwLock::new(None);

pub(crate) fn register_app_data_dir(dir: &Path) {
    if let Ok(mut guard) = REGISTERED_APP_DATA_DIR.write() {
        *guard = Some(dir.to_path_buf());
    }
}

pub fn registered_app_data_dir() -> Option<PathBuf> {
    REGISTERED_APP_DATA_DIR
        .read()
        .ok()
        .and_then(|g| g.clone())
}

/// Validates a frontend-supplied export target folder (blocking UNC shares, `..`, system
/// startup/SSH directories, PinShot's internal config/plugin root, and the executable directory).
pub fn validate_export_target_dir(raw_dir: &str, app_data_dir: &Path) -> Result<PathBuf, String> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("导出文件夹路径不能为空或包含非法字符".to_string());
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return Err("出于安全考虑，不允许直接导出到网络共享 UNC 路径".to_string());
    }
    let dir = PathBuf::from(trimmed);
    for comp in dir.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err("导出文件夹路径不允许包含上级目录跳转 (`..`)".to_string());
        }
    }
    if !dir.is_dir() {
        return Err("请选择一个已存在的文件夹".to_string());
    }
    let check_sensitive_dir = |raw: &str| -> Result<(), String> {
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let norm_lower = format!("{}/", stripped.replace('\\', "/").trim_end_matches('/')).to_ascii_lowercase();
        for forbidden in [
            "/.ssh/",
            "/start menu/programs/startup/",
            "/launchagents/",
            "/launchdaemons/",
        ] {
            if norm_lower.contains(forbidden) {
                return Err("出于安全考虑，禁止导出到系统启动项或敏感配置目录".to_string());
            }
        }
        Ok(())
    };
    check_sensitive_dir(trimmed)?;
    let canon_dir_opt = fs::canonicalize(&dir).ok();
    if let Some(ref canon_dir) = canon_dir_opt {
        check_sensitive_dir(&canon_dir.to_string_lossy())?;
    }
    if let (Ok(canon_app_data), Some(canon_dir)) =
        (fs::canonicalize(app_data_dir), canon_dir_opt.as_ref())
    {
        if let Ok(rel) = canon_dir.strip_prefix(&canon_app_data) {
            let first_sub = rel
                .components()
                .next()
                .and_then(|c| c.as_os_str().to_str())
                .map(str::to_ascii_lowercase);
            let is_user_media_subfolder = matches!(
                first_sub.as_deref(),
                Some("images" | "videos" | "recordings" | "captures")
            );
            if !is_user_media_subfolder {
                return Err("禁止导出到 PinShot 内部应用数据目录".to_string());
            }
        }
    }
    if let Ok(exe_dir) = std::env::current_exe().and_then(|p| {
        p.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no exe dir"))
    }) {
        if let (Ok(canon_exe_dir), Some(canon_dir)) =
            (fs::canonicalize(&exe_dir), canon_dir_opt.as_ref())
        {
            if *canon_dir == canon_exe_dir {
                return Err("禁止导出到程序安装目录".to_string());
            }
        }
    }
    Ok(dir)
}

/// Validates a frontend-supplied export target path against an extension allowlist and blocks
/// writes into PinShot's own `app_data_dir`, executable directory, UNC shares, or OS startup/SSH folders.
pub fn validate_export_target_path(
    raw_path: &str,
    allowed_exts: &[&str],
    app_data_dir: &Path,
) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("导出文件路径不能为空或包含非法字符".to_string());
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return Err("出于安全考虑，不允许直接写入网络共享 UNC 路径".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err("导出路径不允许包含上级目录跳转 (`..`)".to_string());
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !allowed_exts.iter().any(|allowed| *allowed == ext) {
        return Err(format!(
            "不支持的导出文件扩展名 `.{ext}`，允许类型：{}",
            allowed_exts.join(", ")
        ));
    }

    let check_sensitive_path = |raw: &str| -> Result<(), String> {
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let norm_lower = stripped.replace('\\', "/").to_ascii_lowercase();
        for forbidden in [
            "/.ssh/",
            "/start menu/programs/startup/",
            "/launchagents/",
            "/launchdaemons/",
            "/.bashrc",
            "/.zshrc",
            "/.profile",
            "/authorized_keys",
        ] {
            if norm_lower.contains(forbidden) {
                return Err("出于安全考虑，禁止写入系统启动项或敏感配置目录".to_string());
            }
        }
        Ok(())
    };
    check_sensitive_path(trimmed)?;

    let resolve_logical_canon = |target: &Path| -> Option<PathBuf> {
        if let Ok(c) = fs::canonicalize(target) {
            return Some(c);
        }
        let mut suffix_parts: Vec<std::ffi::OsString> = Vec::new();
        let mut cur = Some(target);
        while let Some(p) = cur {
            if let Ok(canon_p) = fs::canonicalize(p) {
                let mut full = canon_p;
                for part in suffix_parts.into_iter().rev() {
                    full.push(part);
                }
                return Some(full);
            }
            if let Some(name) = p.file_name() {
                suffix_parts.push(name.to_os_string());
            }
            cur = p.parent();
        }
        None
    };

    let resolved_target_opt = resolve_logical_canon(&path);
    if let Some(ref resolved_target) = resolved_target_opt {
        check_sensitive_path(&resolved_target.to_string_lossy())?;
    }

    if let (Ok(canon_app_data), Some(resolved_target)) =
        (fs::canonicalize(app_data_dir), resolved_target_opt.as_ref())
    {
        if let Ok(rel) = resolved_target.strip_prefix(&canon_app_data) {
            // Allow user-visible media subfolders (`images/`, `videos/`, `recordings/`, `captures/`)
            // even before the subfolder exists on disk, while strictly blocking PinShot's root
            // config/keyring files and native plugin directories (`ocr_models/`, `plugins/`, `whisper/`).
            let first_sub = rel
                .components()
                .next()
                .and_then(|c| c.as_os_str().to_str())
                .map(str::to_ascii_lowercase);
            let is_user_media_subfolder = matches!(
                first_sub.as_deref(),
                Some("images" | "videos" | "recordings" | "captures")
            );
            if !is_user_media_subfolder {
                return Err("禁止覆盖写入 PinShot 内部应用数据目录".to_string());
            }
        }
    }
    if let Ok(exe_dir) = std::env::current_exe().and_then(|p| {
        p.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no exe dir"))
    }) {
        if let (Ok(canon_exe_dir), Some(resolved_target)) =
            (fs::canonicalize(&exe_dir), resolved_target_opt.as_ref())
        {
            if resolved_target.parent() == Some(canon_exe_dir.as_path()) {
                return Err("禁止覆盖写入程序安装目录".to_string());
            }
        }
    }

    Ok(path)
}

/// Sanitizes panic/error text before persisting locally so no file paths, emails, or tokens leak.
pub fn sanitize_crash_text(raw: &str) -> String {
    let mut cleaned = raw.replace(['\r', '\n'], " | ");
    for prefix in [
        "PINSHOT1.",
        "PS-",
        "FWP-",
        "FWPT-",
        "Bearer ",
        "Basic ",
        "DeepL-Auth-Key ",
        "X-Emby-Token",
        "AKIA",
        "ghp_",
        "github_pat_",
        "sk-",
        "eyJ",
        "api_key=",
        "access_token=",
        "refresh_token=",
    ] {
        while let Some(pos) = cleaned.find(prefix) {
            let mut value_start = pos + prefix.len();
            if prefix.ends_with(' ')
                || prefix.ends_with('=')
                || prefix == "X-Emby-Token"
            {
                while let Some(ch) = cleaned[value_start..].chars().next() {
                    if ch == ' ' || ch == '\t' || ch == ':' || ch == '=' {
                        value_start += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            }
            let end = cleaned[value_start..]
                .find(|c: char| {
                    c.is_whitespace() || c == ',' || c == '|' || c == '"' || c == '\'' || c == '&'
                })
                .map(|rel| value_start + rel)
                .unwrap_or(cleaned.len());
            cleaned.replace_range(pos..end, "<redacted>");
        }
    }
    let words: Vec<String> = cleaned
        .split_whitespace()
        .map(|w| {
            if w.contains('@') && w.contains('.') {
                "<email>".to_string()
            } else if w.starts_with('/')
                || (w.len() > 3
                    && w.as_bytes()[1] == b':'
                    && (w.as_bytes()[2] == b'\\' || w.as_bytes()[2] == b'/'))
            {
                "<path>".to_string()
            } else {
                w.to_string()
            }
        })
        .collect();
    let joined = words.join(" ");
    joined.chars().take(400).collect()
}

/// Installs a global panic hook recording sanitized crash summaries to `<app_data>/crash_log.txt`.
pub fn install_crash_guard_hook(crash_log_path: PathBuf) {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = sanitize_crash_text(&info.to_string());
        let line = format!("[{}] PANIC: {}", now_epoch_ms(), msg);
        let mut entries: Vec<String> = fs::read_to_string(&crash_log_path)
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(ToString::to_string)
            .collect();
        entries.push(line);
        if entries.len() > MAX_CRASH_ENTRIES {
            let drain = entries.len() - MAX_CRASH_ENTRIES;
            entries.drain(0..drain);
        }
        let _ = fs::write(&crash_log_path, format!("{}\n", entries.join("\n")));
        let _ = pinshot_platform::release_split_dock_work_area();
        let _ = pinshot_platform::restore_fitted_external_window();
        prev_hook(info);
    }));
}

/// Backfills any newly introduced `HotkeyAction` defaults into upgraded `settings.json`
/// without overwriting existing user customizations or hijacking already-assigned shortcuts.
pub fn backfill_missing_hotkeys(existing: &mut Vec<HotkeyBinding>) -> bool {
    let mut changed = false;
    for mut def in default_hotkeys() {
        if existing.iter().any(|b| b.action == def.action) {
            continue;
        }
        let default_sc = def.shortcut.trim();
        let collides = !default_sc.is_empty()
            && existing
                .iter()
                .any(|b| b.enabled && b.shortcut.trim().eq_ignore_ascii_case(default_sc));
        if collides {
            def.enabled = false;
            def.conflict_message =
                "默认快捷键与已有自定义快捷键冲突，已自动禁用，请按需手动绑定".to_string();
        }
        existing.push(def);
        changed = true;
    }
    changed
}

fn load_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|txt| serde_json::from_str::<T>(&txt).ok())
        .unwrap_or_default()
}

const YEARLY_LAST_SEEN_WRITE_INTERVAL_MS: u64 = 60_000;

fn should_persist_yearly_last_seen(prev_seen: u64, now: u64) -> bool {
    now > prev_seen
        && (prev_seen == 0 || now.saturating_sub(prev_seen) >= YEARLY_LAST_SEEN_WRITE_INTERVAL_MS)
}

fn is_valid_thumb_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn resolve_storage_dir_from_setting(custom: &str, default_dir: &Path) -> PathBuf {
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        default_dir.to_path_buf()
    } else {
        PathBuf::from(trimmed)
    }
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.bin");
    let tmp = path.with_file_name(format!("{file_name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    if fs::write(&tmp, bytes).is_err() || fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

fn save_json_atomic<T: Serialize + ?Sized>(path: &Path, value: &T) {
    let Ok(json) = serde_json::to_string_pretty(value) else {
        return;
    };
    write_bytes_atomic(path, json.as_bytes());
}

/// Extracts the leaf filename from a stored path regardless of whether it was serialized on
/// Windows (`\`) or macOS/Linux (`/`), enabling cross-OS Cloud/NAS folder synchronization.
pub(crate) fn extract_cross_platform_file_name(raw: &str) -> Option<&str> {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let leaf = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        None
    } else {
        Some(leaf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_sanitizer_strips_paths_emails_and_tokens() {
        let raw = "panic at C:\\Users\\alice\\secret.png for alice@example.com PINSHOT1.abc.def PS-ABCD-1234-EFGH-5678";
        let clean = sanitize_crash_text(raw);
        assert!(!clean.contains("secret.png"));
        assert!(!clean.contains("alice@example.com"));
        assert!(!clean.contains("PINSHOT1."));
        assert!(!clean.contains("PS-ABCD"));
    }

    #[test]
    fn pixel_frame_store_evicts_unpinned_and_protects_pinned_frames() {
        let mut store = PixelFrameStore::new();
        let frame = RgbaFrame::new(2, 2, vec![255u8; 16]).expect("frame");
        let pinned_id = store.insert_pinned(frame.clone(), "pin");
        for _ in 0..60 {
            store.insert(frame.clone(), "cap");
        }
        assert!(store.get(&pinned_id).is_some());
        assert!(store.frames.len() <= MAX_IN_MEMORY_FRAMES);

        // Lock-free OnceLock fast-PNG cache returns valid PNG and reuses the same cached buffer.
        let entry = store.get_entry(&pinned_id).expect("stored entry");
        let first_png = entry.encoded_png().expect("encoded fast png");
        assert!(first_png.starts_with(b"\x89PNG"));
        let second_png = entry.encoded_png().expect("cached fast png");
        assert_eq!(first_png.as_ptr(), second_png.as_ptr());
    }

    #[test]
    fn pixel_frame_store_enforces_byte_budget_keeping_pinned_and_newest() {
        let mut store = PixelFrameStore::with_budget(48, 40);
        let small = RgbaFrame::new(2, 2, vec![255u8; 16]).expect("16B frame");
        let pinned = store.insert_pinned(small.clone(), "pin");
        let u1 = store.insert(small.clone(), "cap");
        assert!(store.get(&pinned).is_some());
        assert!(store.get(&u1).is_some());
        assert_eq!(store.total_bytes, 32);

        // Inserting u2 pushes total_bytes to 48 > 40 -> evicts oldest unpinned u1, retains pinned & u2
        let u2 = store.insert(small.clone(), "cap");
        assert!(store.get(&pinned).is_some());
        assert!(store.get(&u1).is_none());
        assert!(store.get(&u2).is_some());
        assert_eq!(store.total_bytes, 32);

        // Inserting an oversized frame (64B > 40B budget) evicts u2, keeps pinned AND the newly inserted frame
        let big = RgbaFrame::new(4, 4, vec![128u8; 64]).expect("64B frame");
        let big_id = store.insert(big, "cap");
        assert!(store.get(&pinned).is_some());
        assert!(store.get(&u2).is_none());
        assert!(store.get(&big_id).is_some());
        assert_eq!(store.total_bytes, 80);
    }

    #[test]
    fn history_media_and_ocr_fallback_survive_empty_frame_store_restart() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_hist_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let state = AppState::initialize(base.clone());
        let sample_frame = RgbaFrame::new(4, 4, [12u8, 34, 56, 255].repeat(16)).expect("frame");
        let saved = state
            .save_capture_to_history_if_enabled(
                &sample_frame,
                "Restart Test",
                CaptureHistoryKind::Screenshot,
                "",
            )
            .expect("saved history");
        assert_eq!(saved.frame_id, saved.id);

        // Generate & cache JPEG thumbnail, then flush debounced JSON before simulated restart
        let (thumb_bytes, thumb_mime) = state
            .resolve_thumbnail_bytes(&saved.frame_id)
            .expect("generated jpeg thumbnail");
        assert_eq!(thumb_mime, "image/jpeg");
        assert!(thumb_bytes.starts_with(&[0xFF, 0xD8]));
        assert!(state
            .effective_images_thumbs_dir()
            .join(format!("{}.jpg", saved.frame_id))
            .is_file());
        state.flush_pending_persistence();

        // Simulate app restart with fresh AppState and empty in-memory PixelFrameStore
        drop(state);
        let restarted = AppState::initialize(base.clone());
        // Cached thumbnail must survive startup orphan pruning!
        assert!(restarted
            .effective_images_thumbs_dir()
            .join(format!("{}.jpg", saved.frame_id))
            .is_file());
        assert!(restarted.resolve_thumbnail_bytes("../escape").is_none());
        let (bytes, mime) = restarted
            .resolve_history_media_bytes(&saved.frame_id)
            .expect("disk fallback thumbnail bytes");
        assert_eq!(mime, "image/png");
        assert!(bytes.starts_with(b"\x89PNG"));

        let decoded = restarted
            .load_frame_or_history(&saved.frame_id)
            .expect("disk fallback RGBA decode for OCR");
        assert_eq!(decoded.width, 4);
        assert_eq!(decoded.height, 4);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn media_registry_registers_deduplicates_and_resolves_video_files() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_media_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let state = AppState::initialize(base.clone());
        let mp4_path = state.effective_videos_recordings_dir().join("clip.mp4");
        fs::write(&mp4_path, b"0000ftypisom12345678").expect("write mock mp4");

        let id1 = state.register_media_file(&mp4_path);
        let id2 = state.register_media_file(&mp4_path);
        assert_eq!(id1, id2);
        assert_eq!(state.resolve_media_file_path(&id1), Some(mp4_path));
        assert_eq!(state.resolve_media_file_path("nonexistent"), None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn initialize_backfills_missing_repeat_hotkey_from_legacy_v102_settings() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_hk_mig_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&base).expect("mkdir");

        // Legacy v1.0.2 settings.json containing only the original 9 hotkeys (missing newer defaults)
        let mut legacy_hotkeys: Vec<HotkeyBinding> = default_hotkeys()
            .into_iter()
            .filter(|h| {
                !matches!(
                    h.action,
                    pinshot_core::HotkeyAction::RepeatLastCapture
                        | pinshot_core::HotkeyAction::RecordRegion
                        | pinshot_core::HotkeyAction::RecordingMarker
                        | pinshot_core::HotkeyAction::DelayCapture
                        | pinshot_core::HotkeyAction::ToggleAllPins
                        | pinshot_core::HotkeyAction::ToggleSplitDock
                        | pinshot_core::HotkeyAction::ClipboardHistory
                        | pinshot_core::HotkeyAction::PasteStackNext
                        | pinshot_core::HotkeyAction::ToggleTeleprompter
                        | pinshot_core::HotkeyAction::CaptureWindow
                        | pinshot_core::HotkeyAction::CaptureTextSilent
                )
            })
            .collect();
        assert_eq!(legacy_hotkeys.len(), 9);
        assert_eq!(default_hotkeys().len(), 20);
        let legacy_settings = AppSettings {
            hotkeys: legacy_hotkeys.clone(),
            ..AppSettings::default()
        };
        let settings_path = base.join("settings.json");
        fs::write(
            &settings_path,
            serde_json::to_string_pretty(&legacy_settings).expect("serialize legacy"),
        )
        .expect("write legacy settings.json");

        let state = AppState::initialize(base.clone());
        let migrated = state
            .settings
            .lock()
            .expect("settings lock")
            .hotkeys
            .clone();
        assert_eq!(migrated.len(), default_hotkeys().len());
        let repeat = migrated
            .iter()
            .find(|h| h.action == pinshot_core::HotkeyAction::RepeatLastCapture)
            .expect("RepeatLastCapture must be backfilled");
        assert!(repeat.enabled);
        assert_eq!(repeat.shortcut, "CommandOrControl+Alt+R");
        let rec_region = migrated
            .iter()
            .find(|h| h.action == pinshot_core::HotkeyAction::RecordRegion)
            .expect("RecordRegion must be backfilled");
        assert!(rec_region.enabled);
        assert_eq!(rec_region.shortcut, "Alt+Shift+R");

        // Conflict case: if user already bound Capture to CommandOrControl+Alt+R, backfill disabled
        legacy_hotkeys[0].shortcut = "CommandOrControl+Alt+R".to_string();
        let changed = backfill_missing_hotkeys(&mut legacy_hotkeys);
        assert!(changed);
        let conflicted = legacy_hotkeys
            .iter()
            .find(|h| h.action == pinshot_core::HotkeyAction::RepeatLastCapture)
            .expect("RepeatLastCapture appended");
        assert!(!conflicted.enabled);
        assert_eq!(legacy_hotkeys[0].shortcut, "CommandOrControl+Alt+R");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn yearly_last_seen_keyring_write_throttles_to_60s_without_weakening_rollback_check() {
        // Initial observation (prev_seen == 0) persists immediately
        assert!(should_persist_yearly_last_seen(0, 1_700_000_000_000));
        // Within 60s window -> throttled
        assert!(!should_persist_yearly_last_seen(
            1_700_000_000_000,
            1_700_000_059_999
        ));
        // Exactly at 60s boundary -> persists
        assert!(should_persist_yearly_last_seen(
            1_700_000_000_000,
            1_700_000_060_000
        ));
        // Clock rollback -> never overwrites stored high-water mark
        assert!(!should_persist_yearly_last_seen(
            1_700_000_060_000,
            1_700_000_000_000
        ));
        assert!(!should_persist_yearly_last_seen(
            1_700_000_060_000,
            1_700_000_060_000
        ));
    }

    #[test]
    fn save_json_atomic_writes_concurrently_without_leaving_temp_files() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_atomic_json_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&base).expect("mkdir");
        let target = base.join("settings.json");

        save_json_atomic(&target, &serde_json::json!({ "version": 1 }));
        save_json_atomic(&target, &serde_json::json!({ "version": 2, "ok": true }));

        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&target).expect("read target"))
                .expect("valid json");
        assert_eq!(parsed["version"], 2);
        assert_eq!(parsed["ok"], true);

        let leftover_tmps: Vec<_> = fs::read_dir(&base)
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftover_tmps.is_empty(), "must not leave .tmp artifacts");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn clipboard_entries_persist_resolve_media_and_survive_orphan_pruning() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_cb_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let state = AppState::initialize(base.clone());
        let txt = state
            .ingest_clipboard_text("#2563EB".to_string(), "主色".to_string(), true)
            .expect("color entry");
        assert_eq!(txt.kind, ClipboardItemKind::Color);
        assert_eq!(txt.color_hex.as_deref(), Some("#2563EB"));

        let sample_frame = RgbaFrame::new(4, 3, [20u8, 80, 200, 255].repeat(12)).expect("frame");
        let img = state
            .ingest_clipboard_image(&sample_frame)
            .expect("img entry");
        assert_eq!(img.kind, ClipboardItemKind::Image);
        assert_eq!(img.image_width, 4);
        assert_eq!(img.image_height, 3);
        state.flush_pending_persistence();

        drop(state);
        let restarted = AppState::initialize(base.clone());
        let (png_bytes, mime) = restarted
            .resolve_clipboard_media_bytes(&img.frame_id)
            .expect("persisted clipboard image bytes");
        assert_eq!(mime, "image/png");
        assert!(png_bytes.starts_with(b"\x89PNG"));
        let decoded = restarted
            .load_clipboard_frame(&img.id)
            .expect("decoded clipboard frame");
        assert_eq!(decoded.width, 4);
        assert_eq!(decoded.height, 3);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn shared_frame_ref_counting_retains_until_last_consumer_releases() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_refcount_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let state = AppState::initialize(base.clone());
        let sample = RgbaFrame::new(2, 2, [10u8, 20, 30, 255].repeat(4)).expect("frame");
        let fid = state
            .frames
            .lock()
            .expect("frames lock")
            .insert_pinned(sample, "pin");

        // Shared across Pin + SplitDock + SplitCompare
        state.pins.lock().expect("pins").push(PinWindowMeta {
            pin_id: "pin_1".to_string(),
            window_label: "pin-1".to_string(),
            frame_id: fid.clone(),
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            original_width: 2,
            original_height: 2,
            scale: 1.0,
            opacity: 1.0,
            collapsed: false,
            topmost: true,
            created_at: 0,
            group_id: DEFAULT_PIN_GROUP_ID.to_string(),
            click_through: false,
            rotation_deg: 0,
            flip_horizontal: false,
            flip_vertical: false,
            grayscale: false,
            thumbnail_mode: false,
            locked: false,
            is_text_card: false,
            card_text: None,
        });
        state
            .split_dock
            .lock()
            .expect("dock")
            .items
            .push(pinshot_core::SplitDockItem {
                id: "dock_1".to_string(),
                kind: pinshot_core::SplitDockItemKind::Image,
                title: "Ref".to_string(),
                frame_id: fid.clone(),
                width: 2,
                height: 2,
                text_content: String::new(),
                created_at: 0,
            });
        state.split_compare.lock().expect("cmp").left = Some(pinshot_core::CompareImageSlot {
            label: "A".to_string(),
            frame_id: fid.clone(),
            width: 2,
            height: 2,
            source_kind: "pin".to_string(),
        });

        // Closing Pin must NOT drop frame while Dock & Compare hold it
        state.pins.lock().expect("pins").clear();
        assert!(!state.release_frame_if_unreferenced(&fid));
        assert!(state.frames.lock().expect("frames").get(&fid).is_some());

        // Clearing Dock must NOT drop frame while Compare holds it
        state.split_dock.lock().expect("dock").items.clear();
        assert!(!state.release_frame_if_unreferenced(&fid));
        assert!(state.frames.lock().expect("frames").get(&fid).is_some());

        // Clearing Compare releases the last reference and frees memory immediately
        state.split_compare.lock().expect("cmp").left = None;
        assert!(state.release_frame_if_unreferenced(&fid));
        assert!(state.frames.lock().expect("frames").get(&fid).is_none());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn exe_sibling_storage_root_preserves_user_files_and_resolves_moved_media() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_state_exe_root_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let app_data = base.join("appdata");
        let exe_root = base.join("portable_exe").join("PinShot_Data");
        let state =
            AppState::initialize_with_storage_root(app_data.clone(), exe_root.clone(), true);

        assert_eq!(state.effective_images_dir(), exe_root.join("images"));
        assert_eq!(state.effective_videos_dir(), exe_root.join("videos"));
        assert_eq!(state.effective_clipboard_dir(), exe_root.join("clipboard"));

        // Non-PinShot user files inside custom/default dirs must NEVER be removed by orphan pruning
        let user_file = state
            .effective_images_captures_dir()
            .join("my_family_photo.png");
        fs::write(&user_file, b"keep-me").expect("write user file");
        let orphan_cache = state
            .effective_images_captures_dir()
            .join("hist_0123456789abcdef.png");
        fs::write(&orphan_cache, b"orphan").expect("write orphan");
        let removed = state.prune_orphaned_history_files();
        assert_eq!(removed, 1);
        assert!(
            user_file.is_file(),
            "non-PinShot user file must be preserved"
        );
        assert!(
            !orphan_cache.is_file(),
            "orphan hist_* cache file must be pruned"
        );

        // Portable relative-filename fallback resolves clipboard image even if old path had another drive/user
        let frame = RgbaFrame::new(2, 2, [40u8, 80, 120, 255].repeat(4)).expect("frame");
        let entry = state.ingest_clipboard_image(&frame).expect("cb img");
        let fname = Path::new(entry.image_path.as_deref().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let fake_other_pc_path = format!(r"Z:\OtherPC\OneDrive\PinShot\clipboard\images\{fname}");
        let resolved = state
            .resolve_existing_clipboard_image_path(&fake_other_pc_path)
            .expect("must resolve via filename fallback");
        assert!(resolved.is_file());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn security_helpers_guard_origins_exports_crash_logs_and_sensitive_clipboard() {
        assert!(is_trusted_fwpt_license_origin("https://fwpt.cn"));
        assert!(is_trusted_fwpt_license_origin("https://auth.fwpt.cn/api"));
        assert!(!is_trusted_fwpt_license_origin("https://evil.example.com"));
        assert!(!is_trusted_fwpt_license_origin("https://fwpt.cn.evil.com"));
        assert!(!is_trusted_fwpt_license_origin("http://fwpt.cn"));
        assert!(!is_trusted_fwpt_license_origin("https://user@fwpt.cn"));

        let base = std::env::temp_dir().join(format!(
            "pinshot_state_sec_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let app_data = base.join("appdata");
        let storage_root = base.join("storage");
        let state =
            AppState::initialize_with_storage_root(app_data.clone(), storage_root.clone(), true);

        // Export target path validation
        let good_export = base.join("notes.txt");
        assert!(validate_export_target_path(
            &good_export.to_string_lossy(),
            &["txt", "md"],
            &app_data,
        )
        .is_ok());
        assert!(validate_export_target_path(
            &base.join("payload.exe").to_string_lossy(),
            &["txt", "md"],
            &app_data,
        )
        .is_err());
        assert!(validate_export_target_path(
            r"\\attacker\share\out.txt",
            &["txt"],
            &app_data,
        )
        .is_err());
        assert!(validate_export_target_path(
            &app_data.join("settings.json").to_string_lossy(),
            &["json"],
            &app_data,
        )
        .is_err());
        assert!(validate_export_target_path(
            &app_data
                .join("videos")
                .join("demo.pinshot-video.json")
                .to_string_lossy(),
            &["json"],
            &app_data,
        )
        .is_ok());

        // Crash log redaction
        let sanitized = sanitize_crash_text(
            "Authorization: Bearer abc.def.ghi Basic dXNlcjpwYXNz X-Emby-Token: tok123 api_key=mysecret AKIA1234567890ABCD",
        );
        assert!(!sanitized.contains("abc.def.ghi"));
        assert!(!sanitized.contains("dXNlcjpwYXNz"));
        assert!(!sanitized.contains("tok123"));
        assert!(!sanitized.contains("mysecret"));
        assert!(!sanitized.contains("AKIA1234567890ABCD"));

        // Sensitive clipboard entries stay RAM-only and are never written to clipboard.json
        let sensitive_text = "sk-proj-supersecretkey1234567890abcdef";
        let _ = state.ingest_clipboard_text_with_source(
            sensitive_text.to_string(),
            String::new(),
            false,
            "Terminal".to_string(),
            "shell".to_string(),
        );
        state.flush_pending_persistence();
        let persisted = fs::read_to_string(state.effective_clipboard_dir().join("clipboard.json"))
            .unwrap_or_default();
        assert!(!persisted.contains(sensitive_text));

        // Export target directory validation blocks UNC / sensitive / app_data root
        let good_dir = base.join("exports");
        let app_data_videos = app_data.join("videos");
        fs::create_dir_all(&good_dir).expect("create good dir");
        fs::create_dir_all(&app_data_videos).expect("create app_data videos dir");
        assert!(validate_export_target_dir(&good_dir.to_string_lossy(), &app_data).is_ok());
        assert!(validate_export_target_dir(r"\\attacker\share\out", &app_data).is_err());
        assert!(validate_export_target_dir(&app_data.to_string_lossy(), &app_data).is_err());
        assert!(validate_export_target_dir(&app_data_videos.to_string_lossy(), &app_data).is_ok());

        // FIFO media_files registry preserves newest 32 entries and drops oldest deterministically
        let media_dir = base.join("media_fifo");
        fs::create_dir_all(&media_dir).expect("create media dir");
        let mut ids = Vec::new();
        for idx in 0..35usize {
            let p = media_dir.join(format!("clip_{idx:02}.mp4"));
            fs::write(&p, b"mp4").expect("write clip");
            ids.push(state.register_media_file(&p));
        }
        assert!(state.resolve_media_file_path(&ids[0]).is_none());
        assert!(state.resolve_media_file_path(&ids[2]).is_none());
        assert!(state.resolve_media_file_path(&ids[3]).is_some());
        assert!(state.resolve_media_file_path(&ids[34]).is_some());

        let _ = fs::remove_dir_all(&base);
    }
}
