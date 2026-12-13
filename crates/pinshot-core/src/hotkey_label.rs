//! Human-readable hotkey labels for native menus (tray), kept in sync with user rebinding.

use crate::types::{HotkeyAction, HotkeyBinding};

/// Turns a Tauri accelerator such as `CommandOrControl+Shift+V` into `Ctrl+Shift+V`
/// (or `Cmd+Shift+V` on macOS).
pub fn format_shortcut_for_menu(shortcut: &str, mac: bool) -> String {
    shortcut
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "commandorcontrol" | "cmdorctrl" | "commandorctrl" | "cmdorcontrol" => {
                if mac {
                    "Cmd".to_string()
                } else {
                    "Ctrl".to_string()
                }
            }
            "command" | "cmd" | "super" | "meta" => {
                if mac {
                    "Cmd".to_string()
                } else {
                    "Win".to_string()
                }
            }
            "control" | "ctrl" => "Ctrl".to_string(),
            "alt" | "option" => {
                if mac {
                    "Option".to_string()
                } else {
                    "Alt".to_string()
                }
            }
            "shift" => "Shift".to_string(),
            _ => {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Builds a tray menu label such as `区域截图 (F1)` from the user's current binding for `action`.
/// Disabled or empty bindings show just the base label.
pub fn tray_menu_label(
    base: &str,
    action: HotkeyAction,
    hotkeys: &[HotkeyBinding],
    mac: bool,
) -> String {
    hotkeys
        .iter()
        .find(|binding| binding.action == action)
        .filter(|binding| binding.enabled && !binding.shortcut.trim().is_empty())
        .map(|binding| {
            format!(
                "{base} ({})",
                format_shortcut_for_menu(binding.shortcut.trim(), mac)
            )
        })
        .unwrap_or_else(|| base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::default_hotkeys;

    #[test]
    fn formats_accelerators_per_platform() {
        assert_eq!(
            format_shortcut_for_menu("CommandOrControl+Shift+V", false),
            "Ctrl+Shift+V"
        );
        assert_eq!(
            format_shortcut_for_menu("CommandOrControl+Alt+V", true),
            "Cmd+Option+V"
        );
        assert_eq!(format_shortcut_for_menu("F1", false), "F1");
        assert_eq!(
            format_shortcut_for_menu("alt+shift+r", false),
            "Alt+Shift+R"
        );
    }

    #[test]
    fn tray_label_follows_rebinding_and_disabling() {
        let mut hotkeys = default_hotkeys();
        assert_eq!(
            tray_menu_label("区域截图", HotkeyAction::Capture, &hotkeys, false),
            "区域截图 (F1)"
        );
        for binding in &mut hotkeys {
            if binding.action == HotkeyAction::Capture {
                binding.shortcut = "CommandOrControl+Alt+A".to_string();
            }
            if binding.action == HotkeyAction::QrScan {
                binding.enabled = false;
            }
        }
        assert_eq!(
            tray_menu_label("区域截图", HotkeyAction::Capture, &hotkeys, false),
            "区域截图 (Ctrl+Alt+A)"
        );
        assert_eq!(
            tray_menu_label("离线屏幕扫码", HotkeyAction::QrScan, &hotkeys, false),
            "离线屏幕扫码"
        );
    }
}
