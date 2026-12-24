//! Hookless click-driven SOP workflow auto-recorder.
//!
//! Watches primary mouse button press edges via OS-native polling (`GetAsyncKeyState` on Windows,
//! `CGEventSourceButtonState` on macOS) without installing global hooks, captures each clicked
//! window or display, stamps a crimson focus ring + numbered step badge, persists the step into
//! History, and auto-opens the Operation Guide Builder on finish.

use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    stamp_sop_click_callout, stamp_sop_step_badge_only, CaptureHistoryKind, ProFeatureKey,
    SopRecorderState, SopRecordingStatus, MAX_PDF_PAGES,
};
use pinshot_platform::{
    active_foreground_app_info, capture_display, crop_rgba, get_cursor_position_physical,
    is_pinshot_internal_chrome_title, is_primary_mouse_button_down, list_displays,
    list_visible_window_rects, now_epoch_ms, select_display_for_cursor,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const CLICK_POLL_INTERVAL_MS: u64 = 32;
const INITIAL_GRACE_MS: u64 = 450;
const MIN_STEP_DEBOUNCE_MS: u64 = 420;

#[derive(Debug, Default)]
struct SopClock {
    started_at_ms: u64,
    paused_accum_ms: u64,
    pause_started_ms: Option<u64>,
}

impl SopClock {
    fn new(started_at_ms: u64) -> Self {
        Self {
            started_at_ms,
            paused_accum_ms: 0,
            pause_started_ms: None,
        }
    }

    fn elapsed_ms(&self) -> u64 {
        let now = now_epoch_ms();
        let active_pause = self
            .pause_started_ms
            .map(|p| now.saturating_sub(p))
            .unwrap_or(0);
        now.saturating_sub(self.started_at_ms)
            .saturating_sub(self.paused_accum_ms.saturating_add(active_pause))
    }

    fn set_paused(&mut self, paused: bool) {
        let now = now_epoch_ms();
        if paused {
            if self.pause_started_ms.is_none() {
                self.pause_started_ms = Some(now);
            }
        } else if let Some(start) = self.pause_started_ms.take() {
            self.paused_accum_ms = self.paused_accum_ms.saturating_add(now.saturating_sub(start));
        }
    }
}

pub struct ActiveSopRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    snapshot: Arc<Mutex<SopRecorderState>>,
    capture_active_window: Arc<AtomicBool>,
    clock: Arc<Mutex<SopClock>>,
    next_step_seq: Arc<std::sync::atomic::AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

impl ActiveSopRecorder {
    fn elapsed_ms(&self) -> u64 {
        self.clock.lock().map(|c| c.elapsed_ms()).unwrap_or(0)
    }

    fn current_state(&self) -> SopRecorderState {
        let mut st = self.snapshot.lock().map(|g| g.clone()).unwrap_or_default();
        if matches!(
            st.status,
            SopRecordingStatus::Recording | SopRecordingStatus::Paused
        ) {
            st.elapsed_ms = self.elapsed_ms();
        }
        st
    }

    pub(crate) fn stop_and_join(&mut self) -> SopRecorderState {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let mut st = self.current_state();
        st.status = SopRecordingStatus::Completed;
        st.elapsed_ms = self.elapsed_ms();
        st
    }
}

impl Drop for ActiveSopRecorder {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

fn format_sop_step_title(step_number: u32, app_name: &str, window_title: &str) -> String {
    let app_clean = app_name.trim();
    let title_clean = window_title.trim();
    if !title_clean.is_empty() && !app_clean.is_empty() {
        let short_title: String = title_clean.chars().take(28).collect();
        return format!("步骤 {step_number} · 在 {app_clean} 中操作（{short_title}）");
    }
    if !app_clean.is_empty() {
        return format!("步骤 {step_number} · 点击 {app_clean}");
    }
    if !title_clean.is_empty() {
        let short_title: String = title_clean.chars().take(32).collect();
        return format!("步骤 {step_number} · {short_title}");
    }
    format!("步骤 {step_number} · 点击操作")
}

fn discard_history_item_by_id(st: &AppState, history_id: &str) {
    let removed = {
        let Ok(mut guard) = st.history.lock() else {
            return;
        };
        let Some(pos) = guard.iter().position(|item| item.id == history_id) else {
            return;
        };
        let item = guard.remove(pos);
        st.persist_history();
        item
    };
    st.delete_history_item_files(&removed);
}

fn capture_and_record_sop_step(
    app: &AppHandle,
    click_xy: Option<(i32, i32)>,
    step_number: u32,
    capture_active_window: bool,
) -> Result<(String, String), String> {
    let manual_mode = click_xy.is_none();
    let cursor = click_xy.or_else(get_cursor_position_physical);
    let displays = list_displays().unwrap_or_default();
    let target_display_id = select_display_for_cursor(&displays, cursor);
    let (disp, full_frame) =
        capture_display(target_display_id).map_err(|e| format!("捕获步骤画面失败: {e}"))?;

    let (mut fg_app, mut fg_title) = active_foreground_app_info().unwrap_or_default();
    if is_pinshot_internal_chrome_title(&fg_title) {
        fg_app.clear();
        fg_title.clear();
    }

    let mut frame = full_frame;
    if manual_mode {
        let windows_on_disp = list_visible_window_rects(
            disp.x,
            disp.y,
            disp.width_px,
            disp.height_px,
            disp.scale_factor,
        );
        if let Some(top_ext) = windows_on_disp.into_iter().find(|w| {
            w.rect.width >= 160
                && w.rect.height >= 120
                && !is_pinshot_internal_chrome_title(&w.title)
        }) {
            if fg_app.trim().is_empty() {
                fg_app = top_ext.app_name;
            }
            if fg_title.trim().is_empty() {
                fg_title = top_ext.title;
            }
            if let Some(cropped) = capture_active_window
                .then(|| crop_rgba(&frame, top_ext.rect).ok())
                .flatten()
            {
                frame = cropped;
            }
        }
        stamp_sop_step_badge_only(&mut frame.rgba, frame.width, frame.height, step_number);
    } else {
        let mut local_x = cursor
            .map(|(cx, _)| cx.saturating_sub(disp.x))
            .unwrap_or((frame.width / 2) as i32)
            .clamp(0, frame.width.saturating_sub(1) as i32);
        let mut local_y = cursor
            .map(|(_, cy)| cy.saturating_sub(disp.y))
            .unwrap_or((frame.height / 2) as i32)
            .clamp(0, frame.height.saturating_sub(1) as i32);

        if capture_active_window {
            let windows_on_disp = list_visible_window_rects(
                disp.x,
                disp.y,
                disp.width_px,
                disp.height_px,
                disp.scale_factor,
            );
            if let Some((hit, cropped)) = windows_on_disp
                .into_iter()
                .find(|w| {
                    w.rect.width >= 160
                        && w.rect.height >= 120
                        && !is_pinshot_internal_chrome_title(&w.title)
                        && local_x >= w.rect.x
                        && local_x < w.rect.x.saturating_add(w.rect.width as i32)
                        && local_y >= w.rect.y
                        && local_y < w.rect.y.saturating_add(w.rect.height as i32)
                })
                .and_then(|hit| crop_rgba(&frame, hit.rect).ok().map(|c| (hit, c)))
            {
                local_x = (local_x - hit.rect.x).clamp(0, cropped.width.saturating_sub(1) as i32);
                local_y = (local_y - hit.rect.y).clamp(0, cropped.height.saturating_sub(1) as i32);
                if fg_app.trim().is_empty() {
                    fg_app = hit.app_name;
                }
                if fg_title.trim().is_empty() {
                    fg_title = hit.title;
                }
                frame = cropped;
            }
        }

        stamp_sop_click_callout(
            &mut frame.rgba,
            frame.width,
            frame.height,
            local_x,
            local_y,
            step_number,
        );
    }

    let step_title = format_sop_step_title(step_number, &fg_app, &fg_title);
    let st = app.state::<AppState>();
    let saved = st
        .save_capture_to_history_always(&frame, &step_title, CaptureHistoryKind::Screenshot, "")
        .ok_or_else(|| "写入 SOP 步骤截图失败".to_string())?;
    let _ = app.emit("history-updated", true);
    Ok((saved.id, step_title))
}

/// Immediately signals any running SOP click-watcher thread to stop without blocking the UI thread,
/// and cleans up any temporary step screenshots captured during the aborted session.
pub fn abort_sop_recorder_nonblocking(app: &AppHandle, state: &AppState) {
    let taken = state.sop_recorder.lock().ok().and_then(|mut g| g.take());
    if let Some(mut rec) = taken {
        rec.stop_flag.store(true, Ordering::SeqCst);
        let app_bg = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let final_st = rec.stop_and_join();
            if !final_st.captured_history_ids.is_empty() {
                let st = app_bg.state::<AppState>();
                for hid in &final_st.captured_history_ids {
                    let _ = st.remove_history_item_and_files(hid);
                }
                let _ = app_bg.emit("history-updated", true);
            }
        });
    }
    let _ = app.emit("sop-recorder-updated", &SopRecorderState::default());
}

#[tauri::command]
pub async fn start_sop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    title: Option<String>,
    capture_active_window: Option<bool>,
) -> Result<SopRecorderState, String> {
    let app_chk = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_chk
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::GuideExport)
    })
    .await
    .map_err(|e| format!("校验专业版授权失败: {e}"))?;

    if !unlocked {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::GuideExport));
        })
        .await;
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::GuideExport);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("鼠标点击自动生成 SOP 手册为专业版功能，请先升级专业版".to_string());
    }

    // Cleanly stop any stale SOP recording session off the async worker thread first
    let existing_sop = {
        state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?
            .take()
    };
    if let Some(mut existing) = existing_sop {
        let _ = tauri::async_runtime::spawn_blocking(move || existing.stop_and_join()).await;
    }

    let doc_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            format!(
                "操作步骤手册 {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M")
            )
        });
    let active_win_mode = capture_active_window.unwrap_or(true);
    let started_at_ms = now_epoch_ms();
    let init_state = SopRecorderState {
        status: SopRecordingStatus::Recording,
        session_id: format!("sop_{}", uuid::Uuid::new_v4().simple()),
        title: doc_title,
        step_count: 0,
        elapsed_ms: 0,
        capture_active_window: active_win_mode,
        captured_history_ids: Vec::new(),
        last_step_title: String::new(),
        status_message: "点击任意目标界面自动记录步骤，完成后自动生成 SOP 手册".to_string(),
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let active_win_flag = Arc::new(AtomicBool::new(active_win_mode));
    let snapshot = Arc::new(Mutex::new(init_state.clone()));
    let clock = Arc::new(Mutex::new(SopClock::new(started_at_ms)));
    let next_step_seq = Arc::new(std::sync::atomic::AtomicU32::new(0));

    let displays = tauri::async_runtime::spawn_blocking(|| list_displays().unwrap_or_default())
        .await
        .unwrap_or_default();
    let cursor = get_cursor_position_physical();
    let target_disp_id = select_display_for_cursor(&displays, cursor);
    let target_disp = target_disp_id
        .and_then(|id| displays.iter().find(|d| d.display_id == id))
        .or_else(|| displays.first());

    let any_hidden = windows::hide_windows_for_screen_capture(&app);
    windows::wait_for_compositor_after_hide(any_hidden).await;
    windows::open_sop_bar_window(&app, target_disp)?;

    let app_bg = app.clone();
    let stop_c = Arc::clone(&stop_flag);
    let paused_c = Arc::clone(&paused_flag);
    let active_win_c = Arc::clone(&active_win_flag);
    let snap_c = Arc::clone(&snapshot);
    let clock_c = Arc::clone(&clock);
    let seq_c = Arc::clone(&next_step_seq);

    let handle = thread::Builder::new()
        .name("pinshot-sop-click-watcher".to_string())
        .spawn(move || {
            let started_instant = Instant::now();
            let mut last_capture: Option<Instant> = None;
            let mut was_down = is_primary_mouse_button_down();

            while !stop_c.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(CLICK_POLL_INTERVAL_MS));
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }
                let now_down = is_primary_mouse_button_down();
                let rising_edge = now_down && !was_down;
                was_down = now_down;

                if !rising_edge || paused_c.load(Ordering::SeqCst) {
                    continue;
                }
                if started_instant.elapsed() < Duration::from_millis(INITIAL_GRACE_MS) {
                    continue;
                }
                if last_capture.is_some_and(|prev| {
                    prev.elapsed() < Duration::from_millis(MIN_STEP_DEBOUNCE_MS)
                }) {
                    continue;
                }

                let cursor_xy = get_cursor_position_physical();
                if cursor_xy
                    .is_some_and(|xy| windows::is_cursor_on_visible_pinshot_window(&app_bg, xy))
                {
                    continue;
                }

                let at_limit = snap_c
                    .lock()
                    .map(|g| g.captured_history_ids.len() >= MAX_PDF_PAGES)
                    .unwrap_or(true);
                if at_limit {
                    continue;
                }
                let next_step = seq_c.fetch_add(1, Ordering::SeqCst).saturating_add(1);

                // Brief settle window so button active feedback & OS window activation finish before grabbing pixels
                thread::sleep(Duration::from_millis(45));
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }

                let crop_win = active_win_c.load(Ordering::SeqCst);
                if let Ok((hist_id, step_title)) =
                    capture_and_record_sop_step(&app_bg, cursor_xy, next_step, crop_win)
                {
                    if stop_c.load(Ordering::SeqCst) {
                        discard_history_item_by_id(&app_bg.state::<AppState>(), &hist_id);
                        break;
                    }
                    last_capture = Some(Instant::now());
                    let elapsed = clock_c.lock().map(|c| c.elapsed_ms()).unwrap_or(0);
                    let updated_opt = if let Ok(mut g) = snap_c.lock() {
                        g.step_count = g.step_count.saturating_add(1);
                        g.elapsed_ms = elapsed;
                        g.captured_history_ids.push(hist_id);
                        g.last_step_title = step_title;
                        g.status_message = format!("已自动捕获第 {} 步", g.step_count);
                        Some(g.clone())
                    } else {
                        None
                    };
                    if let Some(updated) = updated_opt {
                        let _ = app_bg.emit("sop-recorder-updated", &updated);
                    }
                }
            }
        })
        .map_err(|e| format!("启动 SOP 点击监听线程失败: {e}"))?;

    let recorder = ActiveSopRecorder {
        stop_flag,
        paused_flag,
        snapshot,
        capture_active_window: active_win_flag,
        clock,
        next_step_seq,
        handle: Some(handle),
    };

    let displaced = {
        let mut guard = state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?;
        guard.replace(recorder)
    };
    if let Some(mut old_rec) = displaced {
        let _ = tauri::async_runtime::spawn_blocking(move || old_rec.stop_and_join()).await;
    }

    let _ = app.emit("sop-recorder-updated", &init_state);
    Ok(init_state)
}

/// Polled by its HUD a few times a second; async so the poll never queues on the UI thread.
#[tauri::command]
pub async fn get_sop_recording_state(
    state: State<'_, AppState>,
) -> Result<SopRecorderState, String> {
    let guard = state
        .sop_recorder
        .lock()
        .map_err(|_| "sop_recorder lock poisoned".to_string())?;
    Ok(guard
        .as_ref()
        .map(ActiveSopRecorder::current_state)
        .unwrap_or_default())
}

#[tauri::command]
pub fn pause_or_resume_sop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SopRecorderState, String> {
    let (paused_flag, snap_arc, clock_arc) = {
        let guard = state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?;
        let Some(rec) = guard.as_ref() else {
            return Ok(SopRecorderState::default());
        };
        (
            Arc::clone(&rec.paused_flag),
            Arc::clone(&rec.snapshot),
            Arc::clone(&rec.clock),
        )
    };
    let now_paused = !paused_flag.load(Ordering::SeqCst);
    paused_flag.store(now_paused, Ordering::SeqCst);
    let elapsed = if let Ok(mut clk) = clock_arc.lock() {
        clk.set_paused(now_paused);
        clk.elapsed_ms()
    } else {
        0
    };
    let mut g = snap_arc
        .lock()
        .map_err(|_| "sop snapshot lock poisoned".to_string())?;
    g.status = if now_paused {
        SopRecordingStatus::Paused
    } else {
        SopRecordingStatus::Recording
    };
    g.elapsed_ms = elapsed;
    g.status_message = if now_paused {
        "已暂停自动捕获，点击「继续」恢复".to_string()
    } else {
        "继续监听点击操作中…".to_string()
    };
    let next = g.clone();
    drop(g);
    let _ = app.emit("sop-recorder-updated", &next);
    Ok(next)
}

#[tauri::command]
pub async fn capture_sop_manual_step(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SopRecorderState, String> {
    let (next_step, active_win_mode, snap_arc, clock_arc, stop_flag) = {
        let guard = state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?;
        let Some(rec) = guard.as_ref() else {
            return Err("当前没有进行中的 SOP 步骤录制".to_string());
        };
        let at_limit = rec
            .snapshot
            .lock()
            .map(|g| g.captured_history_ids.len() >= MAX_PDF_PAGES)
            .unwrap_or(true);
        if at_limit {
            return Err(format!("单份 SOP 手册最多支持 {MAX_PDF_PAGES} 个步骤"));
        }
        let step_num = rec
            .next_step_seq
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        (
            step_num,
            rec.capture_active_window.load(Ordering::SeqCst),
            Arc::clone(&rec.snapshot),
            Arc::clone(&rec.clock),
            Arc::clone(&rec.stop_flag),
        )
    };

    let app_bg = app.clone();
    let (hist_id, step_title) = tauri::async_runtime::spawn_blocking(move || {
        capture_and_record_sop_step(&app_bg, None, next_step, active_win_mode)
    })
    .await
    .map_err(|e| format!("手动捕获 SOP 步骤线程异常: {e}"))??;

    // If the user canceled or finished SOP recording while the manual screenshot was being
    // captured, discard the orphan history item and never emit a stale `Recording` update.
    if stop_flag.load(Ordering::SeqCst) {
        let app_del = app.clone();
        let hid_del = hist_id.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            discard_history_item_by_id(&app_del.state::<AppState>(), &hid_del);
        })
        .await;
        return Err("SOP 录制已结束".to_string());
    }

    let elapsed = clock_arc.lock().map(|c| c.elapsed_ms()).unwrap_or(0);
    let updated = {
        let mut g = snap_arc
            .lock()
            .map_err(|_| "sop snapshot lock poisoned".to_string())?;
        g.step_count = g.step_count.saturating_add(1);
        g.elapsed_ms = elapsed;
        g.captured_history_ids.push(hist_id);
        g.last_step_title = step_title;
        g.status_message = format!("已手动补录第 {} 步", g.step_count);
        g.clone()
    };

    let _ = app.emit("sop-recorder-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn undo_last_sop_step(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SopRecorderState, String> {
    let (snap_arc, clock_arc, next_seq_arc) = {
        let guard = state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?;
        let Some(rec) = guard.as_ref() else {
            return Err("当前没有进行中的 SOP 步骤录制".to_string());
        };
        (
            Arc::clone(&rec.snapshot),
            Arc::clone(&rec.clock),
            Arc::clone(&rec.next_step_seq),
        )
    };

    let elapsed = clock_arc.lock().map(|c| c.elapsed_ms()).unwrap_or(0);
    let (popped_id, updated) = {
        let mut g = snap_arc
            .lock()
            .map_err(|_| "sop snapshot lock poisoned".to_string())?;
        let Some(last_id) = g.captured_history_ids.pop() else {
            return Err("当前还没有可撤回的步骤".to_string());
        };
        g.step_count = g.captured_history_ids.len() as u32;
        next_seq_arc.store(g.step_count, Ordering::SeqCst);
        g.elapsed_ms = elapsed;
        g.last_step_title = if g.step_count == 0 {
            String::new()
        } else {
            format!("已回退至第 {} 步", g.step_count)
        };
        g.status_message = format!("已撤回上一步，当前共 {} 步", g.step_count);
        (last_id, g.clone())
    };

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = app_bg
            .state::<AppState>()
            .remove_history_item_and_files(&popped_id);
    })
    .await
    .map_err(|e| format!("清理已撤回 SOP 步骤文件异常: {e}"))?;

    let _ = app.emit("history-updated", true);
    let _ = app.emit("sop-recorder-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn set_sop_capture_active_window(
    app: AppHandle,
    state: State<'_, AppState>,
    capture_active_window: bool,
) -> Result<SopRecorderState, String> {
    let (active_win_flag, snap_arc, clock_arc) = {
        let guard = state
            .sop_recorder
            .lock()
            .map_err(|_| "sop_recorder lock poisoned".to_string())?;
        let Some(rec) = guard.as_ref() else {
            return Ok(SopRecorderState::default());
        };
        (
            Arc::clone(&rec.capture_active_window),
            Arc::clone(&rec.snapshot),
            Arc::clone(&rec.clock),
        )
    };
    active_win_flag.store(capture_active_window, Ordering::SeqCst);
    let elapsed = clock_arc.lock().map(|c| c.elapsed_ms()).unwrap_or(0);
    let mut g = snap_arc
        .lock()
        .map_err(|_| "sop snapshot lock poisoned".to_string())?;
    g.capture_active_window = capture_active_window;
    g.elapsed_ms = elapsed;
    g.status_message = if capture_active_window {
        "已切换为「仅捕获目标窗口」模式".to_string()
    } else {
        "已切换为「捕获完整屏幕」模式".to_string()
    };
    let next = g.clone();
    drop(g);
    let _ = app.emit("sop-recorder-updated", &next);
    Ok(next)
}

#[tauri::command]
pub async fn finish_sop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SopRecorderState, String> {
    let recorder_opt = state
        .sop_recorder
        .lock()
        .map_err(|_| "sop_recorder lock poisoned".to_string())?
        .take();

    windows::close_sop_bar_window(&app);

    let final_state = match recorder_opt {
        Some(mut rec) => tauri::async_runtime::spawn_blocking(move || rec.stop_and_join())
            .await
            .map_err(|e| format!("结束 SOP 录制线程异常: {e}"))?,
        None => SopRecorderState::default(),
    };

    windows::show_main_window(&app);
    let _ = app.emit("sop-recorder-updated", &SopRecorderState::default());
    let _ = app.emit("sop-recording-finished", &final_state);
    Ok(final_state)
}

#[tauri::command]
pub async fn cancel_sop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let recorder_opt = state
        .sop_recorder
        .lock()
        .map_err(|_| "sop_recorder lock poisoned".to_string())?
        .take();

    windows::close_sop_bar_window(&app);

    if let Some(mut rec) = recorder_opt {
        let app_bg = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let final_st = rec.stop_and_join();
            if !final_st.captured_history_ids.is_empty() {
                let st = app_bg.state::<AppState>();
                for hid in &final_st.captured_history_ids {
                    let _ = st.remove_history_item_and_files(hid);
                }
                let _ = app_bg.emit("history-updated", true);
            }
        })
        .await;
    }

    windows::show_main_window(&app);
    let _ = app.emit("sop-recorder-updated", &SopRecorderState::default());
    Ok(())
}
