pub mod common;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
mod linux;

use pinshot_core::types::OcrResultData;
use serde::{Deserialize, Serialize};

pub use common::{
    build_pixel_color_sample, capture_display, capture_display_region, capture_window_by_id,
    compute_ocr_downscale_dims, copy_file_to_download_dir, copy_rgba_to_clipboard,
    copy_text_to_clipboard, create_color_swatch, crop_rgba, decode_image_bytes, decode_image_file,
    encode_rgba_image, get_or_create_device_id, keyring_delete_secret, keyring_get_secret,
    keyring_set_secret, list_displays, list_visible_window_rects, now_epoch_ms,
    pinshot_download_dir, project_window_rect_to_display, read_clipboard_payload,
    render_text_card_rgba, rescale_ocr_bounds, resize_rgba_bilinear_platform,
    resolve_unique_file_path, rgb_to_hsl_string, sample_rgba_color, save_bytes_to_download_dir,
    save_rgba_to_download_dir, scale_monitor_origin_and_size_to_physical, scroll_wheel_down,
    ClipboardPayload, PlatformError, PlatformResult, RgbaFrame,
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

pub fn recognize_rgba_offline(
    frame: &RgbaFrame,
    source_frame_id: &str,
) -> PlatformResult<OcrResultData> {
    #[cfg(target_os = "windows")]
    {
        windows::recognize_rgba_offline(frame, source_frame_id)
    }
    #[cfg(target_os = "macos")]
    {
        macos::recognize_rgba_offline(frame, source_frame_id)
    }
    #[cfg(target_os = "linux")]
    {
        linux::recognize_rgba_offline(frame, source_frame_id)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (frame, source_frame_id);
        Err(PlatformError::Ocr("unsupported platform".to_string()))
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
}
