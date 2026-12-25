//! Lightweight, zero-hook-DLL, antivirus-safe OS input observer for Live Recording Assist HUD.
//!
//! Emits rising-edge mouse click ripples (`"click"`) and privacy-filtered shortcut/action
//! keystroke badges (`"key"`). Plain un-modified letter/digit typing is strictly suppressed so
//! user passwords or private text are never displayed on screen.

use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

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
}
