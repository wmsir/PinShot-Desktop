//! Desktop environment guards for clean recording & screenshot sessions:
//! - Temporary solid-color clean wallpaper override with automatic RAII restore on Drop.
//! - Recording Do-Not-Disturb / Quiet Mode notification suppression with automatic RAII restore.

use crate::common::{PlatformError, PlatformResult};
use image::{ImageFormat, Rgba, RgbaImage};
use std::path::{Path, PathBuf};

const DEFAULT_WALLPAPER_RGB: [u8; 3] = [0x0F, 0x17, 0x2A]; // #0F172A

/// Parses a `#RRGGBB`, `RRGGBB`, or `#RGB` hex color string into `[r, g, b]`.
/// Falls back safely to `#0F172A` (`[15, 23, 42]`) on any malformed input.
pub fn parse_hex_rgb(hex_color: &str) -> [u8; 3] {
    let cleaned = hex_color.trim().trim_start_matches('#');
    if cleaned.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..2], 16),
            u8::from_str_radix(&cleaned[2..4], 16),
            u8::from_str_radix(&cleaned[4..6], 16),
        ) {
            return [r, g, b];
        }
    } else if cleaned.len() == 3 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..1], 16),
            u8::from_str_radix(&cleaned[1..2], 16),
            u8::from_str_radix(&cleaned[2..3], 16),
        ) {
            return [r * 17, g * 17, b * 17];
        }
    }
    DEFAULT_WALLPAPER_RGB
}

/// Generates a crisp 64×64 solid-color PNG file suitable as a clean desktop wallpaper.
pub fn generate_solid_wallpaper_png(hex_color: &str, out_path: &Path) -> PlatformResult<()> {
    let [r, g, b] = parse_hex_rgb(hex_color);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| PlatformError::Image(format!("创建壁纸缓存目录失败: {e}")))?;
        }
    }
    let img = RgbaImage::from_pixel(64, 64, Rgba([r, g, b, 255]));
    img.save_with_format(out_path, ImageFormat::Png)
        .map_err(|e| PlatformError::Image(format!("生成纯色壁纸图片失败: {e}")))?;
    Ok(())
}

/// Queries the current OS desktop wallpaper file path when available.
pub fn get_current_desktop_wallpaper() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(
                ui_action: u32,
                ui_param: u32,
                pv_param: *mut std::ffi::c_void,
                f_win_ini: u32,
            ) -> i32;
        }
        const SPI_GETDESKWALLPAPER: u32 = 0x0073;
        let mut buf = [0u16; 1024];
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                buf.as_mut_ptr().cast(),
                0,
            )
        };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let raw = String::from_utf16_lossy(&buf[..end]);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("osascript")
            .args([
                "-e",
                "tell application \"Finder\" to get POSIX path of (desktop picture as alias)",
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.background", "picture-uri"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let unquoted = raw.trim().trim_matches(['\'', '"']).trim();
        let stripped = unquoted
            .strip_prefix("file://")
            .unwrap_or(unquoted)
            .replace("%20", " ");
        if stripped.is_empty() {
            None
        } else {
            Some(PathBuf::from(stripped))
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// RAII guard that temporarily switches the desktop wallpaper to a clean solid color during
/// capture/recording and automatically restores the user's previous wallpaper on drop.
#[derive(Debug)]
pub struct TempCleanWallpaperGuard {
    previous_wallpaper: Option<PathBuf>,
    temp_file: Option<PathBuf>,
    active: bool,
}

impl TempCleanWallpaperGuard {
    /// Engages a temporary solid-color clean wallpaper if `enabled` is `true`.
    /// Any failure degrades gracefully into a no-op guard so capture/recording is never blocked.
    pub fn engage(enabled: bool, hex_color: &str, cache_dir: &Path) -> Self {
        if !enabled {
            return Self {
                previous_wallpaper: None,
                temp_file: None,
                active: false,
            };
        }

        let previous_wallpaper = get_current_desktop_wallpaper();
        let temp_path = cache_dir.join(format!(
            "pinshot_clean_wall_{}.png",
            uuid::Uuid::new_v4().simple()
        ));

        if generate_solid_wallpaper_png(hex_color, &temp_path).is_err() {
            return Self {
                previous_wallpaper: None,
                temp_file: None,
                active: false,
            };
        }

        if crate::set_desktop_wallpaper(&temp_path).is_err() {
            let _ = std::fs::remove_file(&temp_path);
            return Self {
                previous_wallpaper: None,
                temp_file: None,
                active: false,
            };
        }

        Self {
            previous_wallpaper,
            temp_file: Some(temp_path),
            active: true,
        }
    }

    /// Returns `true` if a temporary clean wallpaper is currently active and pending restore.
    pub fn is_active(&self) -> bool {
        self.active
    }
}

impl Drop for TempCleanWallpaperGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        if let Some(ref prev) = self.previous_wallpaper {
            if !prev.as_os_str().is_empty() && prev.exists() {
                let _ = crate::set_desktop_wallpaper(prev);
            }
        }
        if let Some(ref temp) = self.temp_file {
            let _ = std::fs::remove_file(temp);
        }
    }
}

/// RAII guard that suppresses distracting desktop toast notifications during screen recording
/// and cleanly restores the user's previous notification setting when recording ends.
#[derive(Debug)]
pub struct RecordingDndGuard {
    active: bool,
    #[cfg(target_os = "windows")]
    previous_toast_enabled: Option<u32>,
}

impl RecordingDndGuard {
    /// Engages quiet/do-not-disturb notification suppression when `enabled` is `true`.
    pub fn engage(enabled: bool) -> Self {
        if !enabled {
            return Self::inactive();
        }

        #[cfg(target_os = "windows")]
        {
            win_dnd::engage_windows_dnd()
        }

        #[cfg(not(target_os = "windows"))]
        {
            Self::inactive()
        }
    }

    fn inactive() -> Self {
        Self {
            active: false,
            #[cfg(target_os = "windows")]
            previous_toast_enabled: None,
        }
    }

    /// Returns `true` if quiet mode was applied and will be restored on drop.
    pub fn is_active(&self) -> bool {
        self.active
    }
}

impl Drop for RecordingDndGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;

        #[cfg(target_os = "windows")]
        {
            win_dnd::restore_windows_dnd(self.previous_toast_enabled);
        }
    }
}

#[cfg(target_os = "windows")]
mod win_dnd {
    use super::RecordingDndGuard;
    use std::ptr;
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD,
    };

    const NOTIFICATIONS_SUBKEY: PCWSTR =
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings");
    const TOASTS_VALUE_NAME: PCWSTR = w!("NOC_GLOBAL_SETTING_TOASTS_ENABLED");

    fn read_current_toast_setting() -> Option<u32> {
        let mut val: u32 = 0;
        let mut cb: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                NOTIFICATIONS_SUBKEY,
                TOASTS_VALUE_NAME,
                RRF_RT_REG_DWORD,
                None,
                Some(ptr::from_mut(&mut val).cast()),
                Some(ptr::from_mut(&mut cb)),
            )
        };
        if status.is_ok() {
            Some(val)
        } else {
            None
        }
    }

    fn open_or_create_notifications_key() -> Option<HKEY> {
        let mut hkey = HKEY::default();
        let open_res = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                NOTIFICATIONS_SUBKEY,
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_res.is_ok() {
            return Some(hkey);
        }
        let create_res =
            unsafe { RegCreateKeyW(HKEY_CURRENT_USER, NOTIFICATIONS_SUBKEY, &mut hkey) };
        if create_res.is_ok() {
            Some(hkey)
        } else {
            None
        }
    }

    pub fn engage_windows_dnd() -> RecordingDndGuard {
        let prev = read_current_toast_setting();
        // If user already disabled toast notifications manually, leave the setting untouched.
        if prev == Some(0) {
            return RecordingDndGuard::inactive();
        }
        let Some(hkey) = open_or_create_notifications_key() else {
            return RecordingDndGuard::inactive();
        };
        let zero_bytes = 0u32.to_le_bytes();
        let set_res = unsafe {
            RegSetValueExW(
                hkey,
                TOASTS_VALUE_NAME,
                0,
                REG_DWORD,
                Some(&zero_bytes),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_res.is_ok() {
            RecordingDndGuard {
                active: true,
                previous_toast_enabled: prev,
            }
        } else {
            RecordingDndGuard::inactive()
        }
    }

    pub fn restore_windows_dnd(previous_toast_enabled: Option<u32>) {
        let mut hkey = HKEY::default();
        let open_res = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                NOTIFICATIONS_SUBKEY,
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_res.is_ok() {
            unsafe {
                match previous_toast_enabled {
                    Some(prev) => {
                        let bytes = prev.to_le_bytes();
                        let _ =
                            RegSetValueExW(hkey, TOASTS_VALUE_NAME, 0, REG_DWORD, Some(&bytes));
                    }
                    None => {
                        let _ = RegDeleteValueW(hkey, TOASTS_VALUE_NAME);
                    }
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_rgb_defaults_safely() {
        assert_eq!(parse_hex_rgb("#38BDF8"), [0x38, 0xBD, 0xF8]);
        assert_eq!(parse_hex_rgb("  ff00aa "), [0xFF, 0x00, 0xAA]);
        assert_eq!(parse_hex_rgb("#0f8"), [0x00, 0xFF, 0x88]);
        assert_eq!(parse_hex_rgb(""), [0x0F, 0x17, 0x2A]);
        assert_eq!(parse_hex_rgb("not-a-color"), [0x0F, 0x17, 0x2A]);
        assert_eq!(parse_hex_rgb("#ZZZZZZ"), [0x0F, 0x17, 0x2A]);
    }

    #[test]
    fn generate_solid_wallpaper_png_writes_valid_png() {
        let dir = std::env::temp_dir().join(format!(
            "pinshot_wall_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let out = dir.join("clean_bg.png");
        generate_solid_wallpaper_png("#1E293B", &out).expect("generate solid png");

        let bytes = std::fs::read(&out).expect("read png");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let decoded = image::load_from_memory(&bytes)
            .expect("decode png")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (64, 64));
        assert_eq!(decoded.get_pixel(0, 0).0, [0x1E, 0x29, 0x3B, 255]);
        assert_eq!(decoded.get_pixel(63, 63).0, [0x1E, 0x29, 0x3B, 255]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_guards_are_safe_noops() {
        let wall_guard = TempCleanWallpaperGuard::engage(false, "#0F172A", &std::env::temp_dir());
        assert!(!wall_guard.is_active());
        drop(wall_guard);

        let dnd_guard = RecordingDndGuard::engage(false);
        assert!(!dnd_guard.is_active());
        drop(dnd_guard);
    }
}
