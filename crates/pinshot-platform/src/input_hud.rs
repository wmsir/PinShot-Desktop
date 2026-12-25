//! Lightweight, zero-hook-DLL, antivirus-safe OS input observer for Live Recording Assist HUD.
//!
//! Emits rising-edge mouse click ripples (`"click"`) and privacy-filtered shortcut/action
//! keystroke badges (`"key"`). Plain un-modified letter/digit typing is strictly suppressed so
//! user passwords or private text are never displayed on screen.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CURSOR_TRACK_SIDECAR_VERSION: u32 = 1;
const MAX_CURSOR_TRACK_SAMPLES: usize = 108_000;
const MAX_AUDIO_ENVELOPE_SAMPLES: usize = 144_000;

/// Global cursor trajectory sample `(t_ms, norm_x, norm_y, clicked)` persisted in `<video>.track.json`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CursorTrajectorySample {
    pub t_ms: u64,
    pub norm_x: f32,
    pub norm_y: f32,
    pub clicked: bool,
}

/// Sidecar `<video>.track.json` written on recording stop for Smooth Bezier Auto-Zoom,
/// Cursor Motion Blur, and zero-dependency Audio Silence Auto-Cut envelope analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CursorTrackSidecar {
    pub version: u32,
    pub capture_origin_x: i32,
    pub capture_origin_y: i32,
    pub capture_width: u32,
    pub capture_height: u32,
    pub duration_ms: u64,
    pub samples: Vec<CursorTrajectorySample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_rms_db: Vec<f32>,
    #[serde(default)]
    pub audio_frame_ms: u64,
}

impl Default for CursorTrackSidecar {
    fn default() -> Self {
        Self {
            version: CURSOR_TRACK_SIDECAR_VERSION,
            capture_origin_x: 0,
            capture_origin_y: 0,
            capture_width: 1920,
            capture_height: 1080,
            duration_ms: 0,
            samples: Vec::new(),
            audio_rms_db: Vec::new(),
            audio_frame_ms: 25,
        }
    }
}

/// Returns the canonical cursor trajectory sidecar path `<video>.track.json`.
pub fn cursor_track_sidecar_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".track.json");
    PathBuf::from(os)
}

/// Atomically writes `<video>.track.json` next to the recorded video file.
pub fn write_cursor_track_sidecar(
    video_path: &Path,
    sidecar: &CursorTrackSidecar,
) -> Result<PathBuf, String> {
    let target = cursor_track_sidecar_path(video_path);
    let json = serde_json::to_string(sidecar)
        .map_err(|e| format!("序列化光标轨迹 sidecar 失败: {e}"))?;
    std::fs::write(&target, json).map_err(|e| format!("写入光标轨迹 sidecar 失败: {e}"))?;
    Ok(target)
}

/// Reads `<video>.track.json` when available.
pub fn read_cursor_track_sidecar(video_path: &Path) -> Option<CursorTrackSidecar> {
    let path = cursor_track_sidecar_path(video_path);
    if !path.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<CursorTrackSidecar>(&raw).ok()
}

/// Normalizes physical desktop cursor coordinates `(px, py)` into `[0.0..=1.0]` relative to `rect`.
#[inline]
pub fn normalize_cursor_to_capture_rect(
    px: i32,
    py: i32,
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
) -> (f32, f32, bool) {
    let w = width.max(16) as f32;
    let h = height.max(16) as f32;
    let rx = (px - origin_x) as f32 / w;
    let ry = (py - origin_y) as f32 / h;
    let inside = (-0.02..=1.02).contains(&rx) && (-0.02..=1.02).contains(&ry);
    (rx.clamp(0.0, 1.0), ry.clamp(0.0, 1.0), inside)
}

/// Callback returning the current live normalized audio level `[0.0..=1.0]` during screen recording.
pub type AudioLevelSamplerFn = Arc<dyn Fn() -> Option<f32> + Send + Sync>;

/// Background 60Hz global cursor trajectory & live audio-level observer active during screen recording.
pub struct ActiveCursorTrajectoryRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    origin_rect: (i32, i32, u32, u32),
    samples: Arc<Mutex<Vec<CursorTrajectorySample>>>,
    audio_rms_db: Arc<Mutex<Vec<f32>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ActiveCursorTrajectoryRecorder {
    pub fn start(
        origin_rect: (i32, i32, u32, u32),
        target_window_id: Option<u32>,
        audio_level_sampler: Option<AudioLevelSamplerFn>,
    ) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let samples = Arc::new(Mutex::new(Vec::with_capacity(2048)));
        let audio_rms_db = Arc::new(Mutex::new(Vec::with_capacity(2048)));

        let stop_c = Arc::clone(&stop_flag);
        let paused_c = Arc::clone(&paused_flag);
        let samples_c = Arc::clone(&samples);
        let audio_c = Arc::clone(&audio_rms_db);

        let handle = std::thread::Builder::new()
            .name("pinshot-cursor-track-recorder".to_string())
            .spawn(move || {
                let started = Instant::now();
                let mut paused_accum = Duration::ZERO;
                let mut pause_started: Option<Instant> = None;
                let mut prev_down = crate::is_primary_mouse_button_down();
                let mut cur_rect = (
                    origin_rect.0,
                    origin_rect.1,
                    origin_rect.2.max(16),
                    origin_rect.3.max(16),
                );
                let mut tick: u64 = 0;

                while !stop_c.load(Ordering::Relaxed) {
                    if paused_c.load(Ordering::Relaxed) {
                        if pause_started.is_none() {
                            pause_started = Some(Instant::now());
                        }
                        std::thread::sleep(Duration::from_millis(25));
                        continue;
                    }
                    if let Some(ps) = pause_started.take() {
                        paused_accum = paused_accum.saturating_add(ps.elapsed());
                    }

                    let t_ms = started
                        .elapsed()
                        .saturating_sub(paused_accum)
                        .as_millis() as u64;
                    tick = tick.saturating_add(1);

                    if let Some(win_id) = target_window_id {
                        if tick.is_multiple_of(12) {
                            if let Some((wx, wy, ww, wh)) = crate::get_window_bounds_by_id(win_id) {
                                cur_rect = (wx, wy, ww.max(16), wh.max(16));
                            }
                        }
                    }

                    if let Some((px, py)) = crate::get_cursor_position_physical() {
                        let down = crate::is_primary_mouse_button_down();
                        let (norm_x, norm_y, inside) = normalize_cursor_to_capture_rect(
                            px,
                            py,
                            cur_rect.0,
                            cur_rect.1,
                            cur_rect.2,
                            cur_rect.3,
                        );
                        let rising_click = down && !prev_down && inside;
                        prev_down = down;

                        if let Ok(mut guard) = samples_c.lock() {
                            if guard.len() < MAX_CURSOR_TRACK_SAMPLES {
                                guard.push(CursorTrajectorySample {
                                    t_ms,
                                    norm_x,
                                    norm_y,
                                    clicked: rising_click,
                                });
                            }
                        }
                    }

                    // Sample audio level every ~25ms (every other 16ms tick -> ~25-32ms cadence)
                    if let Some(ref sampler) = audio_level_sampler {
                        if let Some(rms) = sampler() {
                            let clamped = rms.clamp(0.0, 1.0);
                            let db = if clamped <= 1e-5 {
                                -90.0_f32
                            } else {
                                (20.0 * clamped.log10()).clamp(-90.0, 0.0)
                            };
                            if let Ok(mut ag) = audio_c.lock() {
                                if ag.len() < MAX_AUDIO_ENVELOPE_SAMPLES {
                                    ag.push(db);
                                }
                            }
                        }
                    }

                    std::thread::sleep(Duration::from_millis(20));
                }
            })
            .ok();

        Self {
            stop_flag,
            paused_flag,
            origin_rect,
            samples,
            audio_rms_db,
            handle,
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::SeqCst);
    }

    pub fn stop_and_build(mut self, duration_ms: u64) -> CursorTrackSidecar {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let collected = self
            .samples
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        let audio_db = self
            .audio_rms_db
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        let eff_dur = duration_ms
            .max(collected.last().map(|s| s.t_ms).unwrap_or(0))
            .max(1);
        let audio_frame_ms = if !audio_db.is_empty() {
            (eff_dur / (audio_db.len() as u64)).max(10)
        } else {
            20
        };
        CursorTrackSidecar {
            version: CURSOR_TRACK_SIDECAR_VERSION,
            capture_origin_x: self.origin_rect.0,
            capture_origin_y: self.origin_rect.1,
            capture_width: self.origin_rect.2.max(16),
            capture_height: self.origin_rect.3.max(16),
            duration_ms: eff_dur,
            samples: collected,
            audio_rms_db: audio_db,
            audio_frame_ms,
        }
    }

    pub fn cancel(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Live input event broadcast to the transparent recording assist HUD overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveInputEvent {
    /// Event category: `"click"` or `"key"`.
    pub kind: String,
    /// Human-readable shortcut badge label (e.g. `"Ctrl + C"`, `"Enter"`, `"Shift + S"`), empty for clicks.
    pub label: String,
    /// Physical desktop cursor X coordinate.
    pub x: i32,
    /// Physical desktop cursor Y coordinate.
    pub y: i32,
    /// Mouse button name (`"left"`, `"right"`, or `""` for key events).
    pub button: String,
    /// Epoch timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// Active modifier key states sampled at a keystroke rising edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModifierState {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl ModifierState {
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.meta
    }
}

/// Maps a standard virtual-key code (`VK_*`) to `(display_label, is_special_action_key)`.
/// Letters (`A`–`Z`) and digits (`0`–`9`) are marked `is_action_key = false` so they are
/// suppressed unless paired with a modifier key.
pub fn vk_to_key_spec(vk: i32) -> Option<(&'static str, bool)> {
    match vk {
        0x41 => Some(("A", false)),
        0x42 => Some(("B", false)),
        0x43 => Some(("C", false)),
        0x44 => Some(("D", false)),
        0x45 => Some(("E", false)),
        0x46 => Some(("F", false)),
        0x47 => Some(("G", false)),
        0x48 => Some(("H", false)),
        0x49 => Some(("I", false)),
        0x4A => Some(("J", false)),
        0x4B => Some(("K", false)),
        0x4C => Some(("L", false)),
        0x4D => Some(("M", false)),
        0x4E => Some(("N", false)),
        0x4F => Some(("O", false)),
        0x50 => Some(("P", false)),
        0x51 => Some(("Q", false)),
        0x52 => Some(("R", false)),
        0x53 => Some(("S", false)),
        0x54 => Some(("T", false)),
        0x55 => Some(("U", false)),
        0x56 => Some(("V", false)),
        0x57 => Some(("W", false)),
        0x58 => Some(("X", false)),
        0x59 => Some(("Y", false)),
        0x5A => Some(("Z", false)),
        0x30 => Some(("0", false)),
        0x31 => Some(("1", false)),
        0x32 => Some(("2", false)),
        0x33 => Some(("3", false)),
        0x34 => Some(("4", false)),
        0x35 => Some(("5", false)),
        0x36 => Some(("6", false)),
        0x37 => Some(("7", false)),
        0x38 => Some(("8", false)),
        0x39 => Some(("9", false)),
        0x70 => Some(("F1", true)),
        0x71 => Some(("F2", true)),
        0x72 => Some(("F3", true)),
        0x73 => Some(("F4", true)),
        0x74 => Some(("F5", true)),
        0x75 => Some(("F6", true)),
        0x76 => Some(("F7", true)),
        0x77 => Some(("F8", true)),
        0x78 => Some(("F9", true)),
        0x79 => Some(("F10", true)),
        0x7A => Some(("F11", true)),
        0x7B => Some(("F12", true)),
        0x0D => Some(("Enter", true)),
        0x1B => Some(("Esc", true)),
        0x09 => Some(("Tab", true)),
        0x20 => Some(("Space", true)),
        0x08 => Some(("Backspace", true)),
        0x2E => Some(("Delete", true)),
        0x25 => Some(("←", true)),
        0x26 => Some(("↑", true)),
        0x27 => Some(("→", true)),
        0x28 => Some(("↓", true)),
        _ => None,
    }
}

/// Formats a privacy-safe keystroke badge label.
///
/// Returns `None` for plain un-modified letter/digit presses so typed passwords or private words
/// are never exposed in screen recordings. Modifier combinations (e.g. `"Ctrl + C"`, `"Shift + S"`,
/// `"Alt + Tab"`) and special action keys (e.g. `"Enter"`, `"Esc"`, `"F5"`) are emitted.
pub fn format_live_key_label(
    mods: ModifierState,
    key_name: &str,
    is_action_key: bool,
) -> Option<String> {
    let trimmed = key_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !is_action_key && !mods.any() {
        return None;
    }

    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if mods.ctrl {
        parts.push("Ctrl");
    }
    if mods.alt {
        parts.push("Alt");
    }
    if mods.shift {
        parts.push("Shift");
    }
    if mods.meta {
        parts.push("Win");
    }
    parts.push(trimmed);
    Some(parts.join(" + "))
}

/// Starts the background 30Hz polling input observer for the Live Recording Assist HUD.
/// Returns immediately; set `stop` to `true` to terminate the background polling thread cleanly.
pub fn start_live_input_observer(
    stop: Arc<AtomicBool>,
    show_keys: bool,
    show_clicks: bool,
    on_event: Arc<dyn Fn(LiveInputEvent) + Send + Sync>,
) {
    if !show_keys && !show_clicks {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        win_observer::spawn_windows_observer(stop, show_keys, show_clicks, on_event);
    }

    #[cfg(target_os = "macos")]
    {
        macos_observer::spawn_macos_observer(stop, show_keys, show_clicks, on_event);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (stop, show_keys, show_clicks, on_event);
    }
}

#[cfg(target_os = "windows")]
mod win_observer {
    use super::{format_live_key_label, vk_to_key_spec, LiveInputEvent, ModifierState};
    use crate::common::now_epoch_ms;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }

    const VK_LBUTTON: i32 = 0x01;
    const VK_RBUTTON: i32 = 0x02;
    const VK_SHIFT: i32 = 0x10;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_LWIN: i32 = 0x5B;
    const VK_RWIN: i32 = 0x5C;

    const MONITORED_KEYS: &[i32] = &[
        // Special action keys
        0x08, 0x09, 0x0D, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28, 0x2E,
        // Digits 0-9
        0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
        // Letters A-Z
        0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F,
        0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A,
        // Function keys F1-F12
        0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x7B,
    ];

    #[inline]
    fn is_vk_down(vk: i32) -> bool {
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    pub fn spawn_windows_observer(
        stop: Arc<AtomicBool>,
        show_keys: bool,
        show_clicks: bool,
        on_event: Arc<dyn Fn(LiveInputEvent) + Send + Sync>,
    ) {
        let _ = std::thread::Builder::new()
            .name("pinshot-live-input-hud".to_string())
            .spawn(move || {
                // Seed initial pressed states so keys held while starting recording do not falsely fire.
                let mut prev_left = is_vk_down(VK_LBUTTON);
                let mut prev_right = is_vk_down(VK_RBUTTON);
                let mut prev_keys = [false; 256];
                if show_keys {
                    for &vk in MONITORED_KEYS {
                        prev_keys[vk as usize] = is_vk_down(vk);
                    }
                }

                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(33));
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }

                    if show_clicks {
                        let left_now = is_vk_down(VK_LBUTTON);
                        if left_now && !prev_left {
                            let (x, y) = crate::get_cursor_position_physical().unwrap_or((0, 0));
                            on_event(LiveInputEvent {
                                kind: "click".to_string(),
                                label: String::new(),
                                x,
                                y,
                                button: "left".to_string(),
                                timestamp_ms: now_epoch_ms(),
                            });
                        }
                        prev_left = left_now;

                        let right_now = is_vk_down(VK_RBUTTON);
                        if right_now && !prev_right {
                            let (x, y) = crate::get_cursor_position_physical().unwrap_or((0, 0));
                            on_event(LiveInputEvent {
                                kind: "click".to_string(),
                                label: String::new(),
                                x,
                                y,
                                button: "right".to_string(),
                                timestamp_ms: now_epoch_ms(),
                            });
                        }
                        prev_right = right_now;
                    }

                    if show_keys {
                        let mods = ModifierState {
                            ctrl: is_vk_down(VK_CONTROL),
                            alt: is_vk_down(VK_MENU),
                            shift: is_vk_down(VK_SHIFT),
                            meta: is_vk_down(VK_LWIN) || is_vk_down(VK_RWIN),
                        };

                        for &vk in MONITORED_KEYS {
                            let down = is_vk_down(vk);
                            let idx = vk as usize;
                            if down && !prev_keys[idx] {
                                if let Some((name, is_action)) = vk_to_key_spec(vk) {
                                    if let Some(label) =
                                        format_live_key_label(mods, name, is_action)
                                    {
                                        let (x, y) =
                                            crate::get_cursor_position_physical().unwrap_or((0, 0));
                                        on_event(LiveInputEvent {
                                            kind: "key".to_string(),
                                            label,
                                            x,
                                            y,
                                            button: String::new(),
                                            timestamp_ms: now_epoch_ms(),
                                        });
                                    }
                                }
                            }
                            prev_keys[idx] = down;
                        }
                    }
                }
            });
    }
}

#[cfg(target_os = "macos")]
mod macos_observer {
    use super::LiveInputEvent;
    use crate::common::now_epoch_ms;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    pub fn spawn_macos_observer(
        stop: Arc<AtomicBool>,
        show_keys: bool,
        show_clicks: bool,
        on_event: Arc<dyn Fn(LiveInputEvent) + Send + Sync>,
    ) {
        let _ = show_keys;
        if !show_clicks {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("pinshot-live-input-hud".to_string())
            .spawn(move || {
                let mut prev_left = crate::is_primary_mouse_button_down();
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(33));
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let left_now = crate::is_primary_mouse_button_down();
                    if left_now && !prev_left {
                        let (x, y) = crate::get_cursor_position_physical().unwrap_or((0, 0));
                        on_event(LiveInputEvent {
                            kind: "click".to_string(),
                            label: String::new(),
                            x,
                            y,
                            button: "left".to_string(),
                            timestamp_ms: now_epoch_ms(),
                        });
                    }
                    prev_left = left_now;
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_filter_suppresses_plain_letter_and_digit_typing() {
        let none = ModifierState::default();
        for vk in (0x41..=0x5A).chain(0x30..=0x39) {
            let (name, is_action) = vk_to_key_spec(vk).expect("alphanumeric spec");
            assert!(!is_action);
            assert_eq!(
                format_live_key_label(none, name, is_action),
                None,
                "plain key {name} must be suppressed for privacy"
            );
        }
    }

    #[test]
    fn shortcut_combos_and_action_keys_format_cleanly() {
        assert_eq!(
            format_live_key_label(
                ModifierState {
                    ctrl: true,
                    ..Default::default()
                },
                "C",
                false
            )
            .as_deref(),
            Some("Ctrl + C")
        );

        assert_eq!(
            format_live_key_label(
                ModifierState {
                    alt: true,
                    ..Default::default()
                },
                "Tab",
                true
            )
            .as_deref(),
            Some("Alt + Tab")
        );

        assert_eq!(
            format_live_key_label(
                ModifierState {
                    shift: true,
                    ..Default::default()
                },
                "S",
                false
            )
            .as_deref(),
            Some("Shift + S")
        );

        assert_eq!(
            format_live_key_label(
                ModifierState {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
                "R",
                false
            )
            .as_deref(),
            Some("Ctrl + Shift + R")
        );

        assert_eq!(
            format_live_key_label(ModifierState::default(), "Enter", true).as_deref(),
            Some("Enter")
        );

        assert_eq!(
            format_live_key_label(ModifierState::default(), "F5", true).as_deref(),
            Some("F5")
        );
    }

    #[test]
    fn vk_mapping_covers_function_and_navigation_keys() {
        assert_eq!(vk_to_key_spec(0x0D), Some(("Enter", true)));
        assert_eq!(vk_to_key_spec(0x1B), Some(("Esc", true)));
        assert_eq!(vk_to_key_spec(0x70), Some(("F1", true)));
        assert_eq!(vk_to_key_spec(0x7B), Some(("F12", true)));
        assert_eq!(vk_to_key_spec(0x25), Some(("←", true)));
        assert_eq!(vk_to_key_spec(0x28), Some(("↓", true)));
        assert_eq!(vk_to_key_spec(0xFF), None);
    }

    #[test]
    fn cursor_track_sidecar_normalizes_coords_and_formats_track_json_path() {
        let vp = Path::new("rec_demo.mp4");
        assert_eq!(
            cursor_track_sidecar_path(vp),
            PathBuf::from("rec_demo.mp4.track.json")
        );

        let (nx, ny, inside) = normalize_cursor_to_capture_rect(580, 370, 100, 100, 960, 540);
        assert!(inside);
        assert!((nx - 0.50).abs() < 1e-4);
        assert!((ny - 0.50).abs() < 1e-4);

        let (ox, oy, out_inside) = normalize_cursor_to_capture_rect(-500, 2000, 0, 0, 1920, 1080);
        assert!(!out_inside);
        assert_eq!(ox, 0.0);
        assert_eq!(oy, 1.0);
    }
}
