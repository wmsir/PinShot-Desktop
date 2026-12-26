use crate::common::{
    encode_rgba_png_fast, now_epoch_ms, resolve_unique_file_path, PlatformError, PlatformResult,
    RgbaFrame,
};
use crate::ppocr_engine::{inspect_ppocr_install, recognize_rgba_ppocr};
use crate::PlatformPermissions;
use pinshot_core::types::{
    DisplayTargetInfo, OcrLanguageOption, OcrRecognizeOptions, OcrResultData, OcrTextBlock,
    RectArea,
};
use pinshot_core::SplitDockEdge;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
struct RecordedExternalWindow {
    window_id: String,
    original_rect: Option<RectArea>,
}

static RECORDED_EXTERNAL_WINDOW: OnceLock<Mutex<Option<RecordedExternalWindow>>> = OnceLock::new();
static ACTIVE_DOCK_STRUT_WINDOW: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn recorded_external_window_slot() -> &'static Mutex<Option<RecordedExternalWindow>> {
    RECORDED_EXTERNAL_WINDOW.get_or_init(|| Mutex::new(None))
}

fn active_dock_strut_slot() -> &'static Mutex<Option<String>> {
    ACTIVE_DOCK_STRUT_WINDOW.get_or_init(|| Mutex::new(None))
}

fn find_program_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn locate_installed_ppocr_app_data_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(data_local) = dirs::data_local_dir() {
        candidates.push(data_local.join("cn.fwpt.pinshot.desktop"));
        candidates.push(data_local.join("pinshot-desktop"));
        candidates.push(data_local.join("pinshot"));
    }
    if let Some(data_dir) = dirs::data_dir() {
        candidates.push(data_dir.join("cn.fwpt.pinshot.desktop"));
        candidates.push(data_dir.join("pinshot-desktop"));
        candidates.push(data_dir.join("pinshot"));
    }
    candidates
        .into_iter()
        .find(|dir| inspect_ppocr_install(dir).installed)
}

fn has_linux_offline_ocr_available() -> bool {
    locate_installed_ppocr_app_data_dir().is_some()
        || find_program_in_path("tesseract").is_some()
        || find_program_in_path("ppocr").is_some()
}

fn detect_desktop_env_lower() -> String {
    let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("DESKTOP_SESSION").unwrap_or_default();
    format!("{current}:{session}").to_ascii_lowercase()
}

pub fn check_permissions() -> PlatformPermissions {
    PlatformPermissions {
        screen_capture_granted: true,
        accessibility_granted: true,
        native_ocr_available: has_linux_offline_ocr_available(),
        platform_name: "linux".to_string(),
    }
}

pub fn request_screen_capture_permission() -> bool {
    true
}

pub fn is_primary_mouse_button_down() -> bool {
    false
}

/// Reads the Linux machine identifier from `/etc/machine-id` (fallback `/var/lib/dbus/machine-id`).
/// Raw machine IDs are never stored or transmitted; callers hash them via `hash_hardware_fingerprint`.
pub fn raw_os_machine_id() -> Option<String> {
    for path in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(contents) = fs::read_to_string(path) {
            let trimmed = contents.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn query_tesseract_installed_langs() -> Vec<String> {
    let Ok(output) = Command::new("tesseract").arg("--list-langs").output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case("osd"))
        .map(ToString::to_string)
        .collect()
}

pub fn list_native_ocr_languages() -> Vec<OcrLanguageOption> {
    let mut out = vec![OcrLanguageOption {
        code: "auto".to_string(),
        label: "自动".to_string(),
    }];
    let installed = query_tesseract_installed_langs();
    let known: &[(&str, &str)] = &[
        ("chi_sim", "简体中文"),
        ("chi_tra", "繁体中文"),
        ("eng", "English"),
        ("jpn", "日本語"),
        ("kor", "한국어"),
        ("fra", "Français"),
        ("deu", "Deutsch"),
        ("spa", "Español"),
    ];
    for &(code, label) in known {
        if installed.iter().any(|l| l == code) {
            out.push(OcrLanguageOption {
                code: code.to_string(),
                label: label.to_string(),
            });
        }
    }
    out
}

fn resolve_tesseract_lang_arg(preferred: &str, installed: &[String]) -> String {
    let pref = preferred.trim().to_ascii_lowercase();
    let has = |code: &str| installed.iter().any(|l| l.eq_ignore_ascii_case(code));
    let auto_lang = || {
        if has("chi_sim") && has("eng") {
            "chi_sim+eng".to_string()
        } else if has("chi_sim") {
            "chi_sim".to_string()
        } else if has("eng") {
            "eng".to_string()
        } else if let Some(first) = installed.first() {
            first.clone()
        } else {
            "chi_sim+eng".to_string()
        }
    };

    if pref.is_empty() || pref == "auto" {
        return auto_lang();
    }
    match pref.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "chi_sim" => {
            if has("chi_sim") && has("eng") {
                "chi_sim+eng".to_string()
            } else if has("chi_sim") {
                "chi_sim".to_string()
            } else {
                auto_lang()
            }
        }
        "zh-tw" | "zh-hk" | "zh-hant" | "chi_tra" => {
            if has("chi_tra") && has("eng") {
                "chi_tra+eng".to_string()
            } else if has("chi_tra") {
                "chi_tra".to_string()
            } else {
                auto_lang()
            }
        }
        "en" | "en-us" | "en-gb" | "eng" => {
            if has("eng") {
                "eng".to_string()
            } else {
                auto_lang()
            }
        }
        "ja" | "ja-jp" | "jpn" => {
            if has("jpn") && has("eng") {
                "jpn+eng".to_string()
            } else if has("jpn") {
                "jpn".to_string()
            } else {
                auto_lang()
            }
        }
        "ko" | "ko-kr" | "kor" => {
            if has("kor") && has("eng") {
                "kor+eng".to_string()
            } else if has("kor") {
                "kor".to_string()
            } else {
                auto_lang()
            }
        }
        other => {
            if has(other) {
                other.to_string()
            } else {
                auto_lang()
            }
        }
    }
}

fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
    )
}

fn join_ocr_line_tokens(tokens: &[String]) -> String {
    let mut out = String::new();
    for tok in tokens {
        let trimmed = tok.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let (Some(prev), Some(next)) = (out.chars().last(), trimmed.chars().next()) {
            if !is_cjk_char(prev) && !is_cjk_char(next) {
                out.push(' ');
            }
        }
        out.push_str(trimmed);
    }
    out
}

fn parse_tesseract_tsv_blocks(tsv: &str, max_w: u32, max_h: u32) -> Vec<OcrTextBlock> {
    type LineKey = (i32, i32, i32, i32);
    struct LineAccum {
        tokens: Vec<String>,
        min_x: i32,
        min_y: i32,
        max_x: i32,
        max_y: i32,
        conf_sum: f32,
        conf_count: u32,
    }

    let mut grouped: BTreeMap<LineKey, LineAccum> = BTreeMap::new();
    for line in tsv.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        let Ok(level) = cols[0].trim().parse::<i32>() else {
            continue;
        };
        if level != 5 {
            continue;
        }
        let text = cols[11].trim();
        if text.is_empty() {
            continue;
        }
        let page = cols[1].trim().parse::<i32>().unwrap_or(1);
        let block = cols[2].trim().parse::<i32>().unwrap_or(0);
        let par = cols[3].trim().parse::<i32>().unwrap_or(0);
        let ln = cols[4].trim().parse::<i32>().unwrap_or(0);
        let left = cols[6].trim().parse::<i32>().unwrap_or(0).max(0);
        let top = cols[7].trim().parse::<i32>().unwrap_or(0).max(0);
        let w = cols[8].trim().parse::<i32>().unwrap_or(0).max(1);
        let h = cols[9].trim().parse::<i32>().unwrap_or(0).max(1);
        let conf_raw = cols[10].trim().parse::<f32>().unwrap_or(80.0);
        let conf = if conf_raw < 0.0 {
            0.75
        } else {
            (conf_raw / 100.0).clamp(0.0, 1.0)
        };

        let key = (page, block, par, ln);
        let entry = grouped.entry(key).or_insert_with(|| LineAccum {
            tokens: Vec::new(),
            min_x: left,
            min_y: top,
            max_x: left.saturating_add(w),
            max_y: top.saturating_add(h),
            conf_sum: 0.0,
            conf_count: 0,
        });
        entry.tokens.push(text.to_string());
        entry.min_x = entry.min_x.min(left);
        entry.min_y = entry.min_y.min(top);
        entry.max_x = entry.max_x.max(left.saturating_add(w));
        entry.max_y = entry.max_y.max(top.saturating_add(h));
        entry.conf_sum += conf;
        entry.conf_count = entry.conf_count.saturating_add(1);
    }

    let mut blocks = Vec::new();
    for (idx, (_, acc)) in grouped.into_iter().enumerate() {
        let joined = join_ocr_line_tokens(&acc.tokens);
        if joined.trim().is_empty() {
            continue;
        }
        let x = acc.min_x.clamp(0, max_w as i32);
        let y = acc.min_y.clamp(0, max_h as i32);
        let width = (acc.max_x.saturating_sub(acc.min_x).max(1) as u32)
            .min(max_w.saturating_sub(x as u32).max(1));
        let height = (acc.max_y.saturating_sub(acc.min_y).max(1) as u32)
            .min(max_h.saturating_sub(y as u32).max(1));
        let avg_conf = if acc.conf_count > 0 {
            (acc.conf_sum / (acc.conf_count as f32)).clamp(0.0, 1.0)
        } else {
            0.8
        };
        blocks.push(OcrTextBlock {
            id: format!("ocr_ln_{}", idx + 1),
            text: joined,
            bounds: RectArea {
                x,
                y,
                width,
                height,
            },
            confidence: avg_conf,
        });
    }
    blocks
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn recognize_rgba_offline_with_options(
    frame: &RgbaFrame,
    source_frame_id: &str,
    opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    let started = Instant::now();

    // 1. Prefer locally installed PP-OCRv5 engine pack when available
    if let Some(res) = locate_installed_ppocr_app_data_dir()
        .and_then(|dir| recognize_rgba_ppocr(&dir, frame, source_frame_id).ok())
    {
        return Ok(res);
    }

    // Write temporary PNG for CLI OCR invocation (cleaned up automatically on Drop)
    let tmp_path = std::env::temp_dir().join(format!(
        "pinshot_linux_ocr_{}.png",
        uuid::Uuid::new_v4().simple()
    ));
    let png_bytes = encode_rgba_png_fast(frame)
        .map_err(|e| PlatformError::Ocr(format!("编码离线识字临时图像失败: {e}")))?;
    fs::write(&tmp_path, png_bytes)
        .map_err(|e| PlatformError::Ocr(format!("写入离线识字临时图像失败: {e}")))?;
    let _cleanup = TempFileGuard(tmp_path.clone());

    // 2. Try installed standalone `ppocr` CLI if present
    let ppocr_stdout = find_program_in_path("ppocr")
        .and_then(|ppocr_bin| {
            Command::new(ppocr_bin)
                .args([
                    "--image_dir",
                    &tmp_path.to_string_lossy(),
                    "--use_angle_cls",
                    "true",
                ])
                .output()
                .ok()
        })
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    if let Some(raw) = ppocr_stdout {
        let lines: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('[') && !l.starts_with("ppocr"))
            .map(ToString::to_string)
            .collect();
        if !lines.is_empty() {
            let full_text = lines.join("\n");
            let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
            let line_count = lines.len();
            let row_h = (frame.height / (line_count as u32).max(1)).max(16);
            let blocks = lines
                .into_iter()
                .enumerate()
                .map(|(i, text)| OcrTextBlock {
                    id: format!("ocr_pp_{}", i + 1),
                    text,
                    bounds: RectArea {
                        x: 0,
                        y: ((i as u32) * row_h).min(frame.height.saturating_sub(1)) as i32,
                        width: frame.width,
                        height: row_h.min(frame.height),
                    },
                    confidence: 0.9,
                })
                .collect();
            return Ok(OcrResultData {
                result_id: format!("ocr_{}", uuid::Uuid::new_v4().simple()),
                source_frame_id: source_frame_id.to_string(),
                source_width: frame.width,
                source_height: frame.height,
                full_text,
                blocks,
                char_count,
                line_count,
                elapsed_ms: started.elapsed().as_millis() as u64,
                engine_name: "Linux PP-OCRv5 离线引擎".to_string(),
                language_used: opts.preferred_language.clone(),
                enhanced_applied: opts.enhance_preprocessing,
                created_at: now_epoch_ms(),
            });
        }
    }

    // 3. System `tesseract` CLI with chi_sim+eng support & bounding-box TSV parsing
    if let Some(tess_bin) = find_program_in_path("tesseract") {
        let installed = query_tesseract_installed_langs();
        let lang_arg = resolve_tesseract_lang_arg(&opts.preferred_language, &installed);
        let tsv_out = Command::new(&tess_bin)
            .arg(&tmp_path)
            .arg("stdout")
            .args(["-l", &lang_arg, "--psm", "6", "tsv"])
            .output()
            .map_err(|e| PlatformError::Ocr(format!("调用系统 tesseract 离线识字失败: {e}")))?;

        let mut blocks = if tsv_out.status.success() {
            parse_tesseract_tsv_blocks(
                &String::from_utf8_lossy(&tsv_out.stdout),
                frame.width,
                frame.height,
            )
        } else {
            Vec::new()
        };

        // Fallback to plain text mode if TSV yielded no blocks
        if blocks.is_empty() {
            if let Some(out) = Command::new(&tess_bin)
                .arg(&tmp_path)
                .arg("stdout")
                .args(["-l", &lang_arg])
                .output()
                .ok()
                .filter(|o| o.status.success())
            {
                let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(ToString::to_string)
                    .collect();
                let row_h = (frame.height / (lines.len() as u32).max(1)).max(16);
                for (i, text) in lines.into_iter().enumerate() {
                    blocks.push(OcrTextBlock {
                        id: format!("ocr_ln_{}", i + 1),
                        text,
                        bounds: RectArea {
                            x: 0,
                            y: ((i as u32) * row_h).min(frame.height.saturating_sub(1)) as i32,
                            width: frame.width,
                            height: row_h.min(frame.height),
                        },
                        confidence: 0.82,
                    });
                }
            }
        }

        let full_text = blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
        let line_count = blocks.len();
        return Ok(OcrResultData {
            result_id: format!("ocr_{}", uuid::Uuid::new_v4().simple()),
            source_frame_id: source_frame_id.to_string(),
            source_width: frame.width,
            source_height: frame.height,
            full_text,
            blocks,
            char_count,
            line_count,
            elapsed_ms: started.elapsed().as_millis() as u64,
            engine_name: format!("Linux Tesseract 离线识字 ({lang_arg})"),
            language_used: lang_arg,
            enhanced_applied: opts.enhance_preprocessing,
            created_at: now_epoch_ms(),
        });
    }

    Err(PlatformError::Ocr(
        "未检测到本机离线识字引擎，请在设置中下载高精度 PP-OCRv5 离线包或安装系统 tesseract（含 chi_sim 语言包）".to_string(),
    ))
}

fn query_x11_net_workarea() -> Option<RectArea> {
    let out = Command::new("xprop")
        .args(["-root", "_NET_WORKAREA"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let rhs = text.split('=').nth(1)?;
    let nums: Vec<i32> = rhs
        .split(',')
        .take(4)
        .filter_map(|tok| tok.trim().parse::<i32>().ok())
        .collect();
    if nums.len() < 4 || nums[2] <= 0 || nums[3] <= 0 {
        return None;
    }
    Some(RectArea {
        x: nums[0],
        y: nums[1],
        width: nums[2] as u32,
        height: nums[3] as u32,
    })
}

pub fn query_display_work_area(display: &DisplayTargetInfo) -> RectArea {
    let full = RectArea {
        x: display.x,
        y: display.y,
        width: display.width_px,
        height: display.height_px,
    };
    let Some(net_wa) = query_x11_net_workarea() else {
        return full;
    };
    let left = full.x.max(net_wa.x);
    let top = full.y.max(net_wa.y);
    let right = full
        .x
        .saturating_add(full.width as i32)
        .min(net_wa.x.saturating_add(net_wa.width as i32));
    let bottom = full
        .y
        .saturating_add(full.height as i32)
        .min(net_wa.y.saturating_add(net_wa.height as i32));
    if right > left.saturating_add(160) && bottom > top.saturating_add(120) {
        RectArea {
            x: left,
            y: top,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        }
    } else {
        full
    }
}

fn is_self_x11_window(win_id: &str) -> bool {
    let Ok(out) = Command::new("xprop")
        .args(["-id", win_id, "WM_CLASS", "_NET_WM_NAME"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    text.contains("pinshot") || text.contains("瞬贴")
}

fn run_command_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn query_x11_window_geometry(win_id: &str) -> Option<RectArea> {
    let body = run_command_stdout("xdotool", &["getwindowgeometry", "--shell", win_id])?;
    let mut x = None;
    let mut y = None;
    let mut w = None;
    let mut h = None;
    for line in body.lines() {
        if let Some(v) = line.strip_prefix("X=") {
            x = v.trim().parse::<i32>().ok();
        } else if let Some(v) = line.strip_prefix("Y=") {
            y = v.trim().parse::<i32>().ok();
        } else if let Some(v) = line.strip_prefix("WIDTH=") {
            w = v.trim().parse::<u32>().ok();
        } else if let Some(v) = line.strip_prefix("HEIGHT=") {
            h = v.trim().parse::<u32>().ok();
        }
    }
    match (x, y, w, h) {
        (Some(x), Some(y), Some(width), Some(height)) if width > 0 && height > 0 => Some(RectArea {
            x,
            y,
            width,
            height,
        }),
        _ => None,
    }
}

fn query_active_x11_window_id() -> Option<String> {
    if let Some(stdout) = run_command_stdout("xdotool", &["getactivewindow"]) {
        let id = stdout.trim().to_string();
        if !id.is_empty() && id != "0" {
            return Some(id);
        }
    }
    let txt = run_command_stdout("xprop", &["-root", "_NET_ACTIVE_WINDOW"])?;
    txt.split_whitespace()
        .rev()
        .find(|tok| tok.starts_with("0x"))
        .map(|hex| hex.trim_end_matches(','))
        .filter(|trimmed| *trimmed != "0x0")
        .map(ToString::to_string)
}

pub fn record_active_external_window() {
    let Some(wid) = query_active_x11_window_id() else {
        return;
    };
    if is_self_x11_window(&wid) {
        return;
    }
    let original_rect = query_x11_window_geometry(&wid);
    if let Ok(mut guard) = recorded_external_window_slot().lock() {
        *guard = Some(RecordedExternalWindow {
            window_id: wid,
            original_rect,
        });
    }
}

fn find_split_dock_x11_window_id(hwnd_raw: isize) -> Option<String> {
    if hwnd_raw > 0 {
        return Some(format!("0x{:x}", hwnd_raw as u64));
    }
    let out = Command::new("wmctrl").arg("-lx").output().ok()?;
    if !out.status.success() {
        return None;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("分屏参考栏") || lower.contains("split-dock") {
            if let Some(id) = line.split_whitespace().next() {
                return Some(id.to_string());
            }
        }
    }
    None
}

pub fn apply_split_dock_work_area(
    hwnd_raw: isize,
    display: &DisplayTargetInfo,
    edge: SplitDockEdge,
    dock_width_px: u32,
) -> Option<(RectArea, RectArea)> {
    let work = query_display_work_area(display);
    if work.width < 200 || work.height < 160 {
        return None;
    }
    let max_dock_w = (work.width / 2).max(160);
    let clamped_w = dock_width_px.clamp(160, max_dock_w);
    let rem_w = work.width.saturating_sub(clamped_w);

    let (dock_rect, rem_rect) = match edge {
        SplitDockEdge::Left => (
            RectArea {
                x: work.x,
                y: work.y,
                width: clamped_w,
                height: work.height,
            },
            RectArea {
                x: work.x.saturating_add(clamped_w as i32),
                y: work.y,
                width: rem_w,
                height: work.height,
            },
        ),
        SplitDockEdge::Right => (
            RectArea {
                x: work.x.saturating_add(rem_w as i32),
                y: work.y,
                width: clamped_w,
                height: work.height,
            },
            RectArea {
                x: work.x,
                y: work.y,
                width: rem_w,
                height: work.height,
            },
        ),
    };

    let win_id = find_split_dock_x11_window_id(hwnd_raw)?;
    let start_y = work.y.max(0) as u32;
    let end_y = start_y.saturating_add(work.height.saturating_sub(1));
    let (left, right, left_sy, left_ey, right_sy, right_ey) = match edge {
        SplitDockEdge::Left => (clamped_w, 0u32, start_y, end_y, 0u32, 0u32),
        SplitDockEdge::Right => (0u32, clamped_w, 0u32, 0u32, start_y, end_y),
    };
    let strut_partial = format!(
        "{left},{right},0,0,{left_sy},{left_ey},{right_sy},{right_ey},0,0,0,0"
    );
    let strut_legacy = format!("{left},{right},0,0");

    let st_partial = Command::new("xprop")
        .args([
            "-id",
            &win_id,
            "-f",
            "_NET_WM_STRUT_PARTIAL",
            "32c",
            "-set",
            "_NET_WM_STRUT_PARTIAL",
            &strut_partial,
        ])
        .status()
        .ok()?;
    if !st_partial.success() {
        return None;
    }
    let _ = Command::new("xprop")
        .args([
            "-id",
            &win_id,
            "-f",
            "_NET_WM_STRUT",
            "32c",
            "-set",
            "_NET_WM_STRUT",
            &strut_legacy,
        ])
        .status();
    if let Ok(mut guard) = active_dock_strut_slot().lock() {
        *guard = Some(win_id);
    }
    Some((dock_rect, rem_rect))
}

pub fn release_split_dock_work_area() -> bool {
    let win_id = active_dock_strut_slot()
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    let Some(id) = win_id else {
        return false;
    };
    let ok1 = Command::new("xprop")
        .args(["-id", &id, "-remove", "_NET_WM_STRUT_PARTIAL"])
        .status()
        .is_ok_and(|s| s.success());
    let ok2 = Command::new("xprop")
        .args(["-id", &id, "-remove", "_NET_WM_STRUT"])
        .status()
        .is_ok_and(|s| s.success());
    ok1 || ok2
}

fn move_resize_x11_window(win_id: &str, rect: RectArea) -> bool {
    if find_program_in_path("wmctrl").is_some() {
        let _ = Command::new("wmctrl")
            .args([
                "-i",
                "-r",
                win_id,
                "-b",
                "remove,maximized_vert,maximized_horz",
            ])
            .status();
        let geom = format!("0,{},{},{},{}", rect.x, rect.y, rect.width, rect.height);
        if Command::new("wmctrl")
            .args(["-i", "-r", win_id, "-e", &geom])
            .status()
            .is_ok_and(|s| s.success())
        {
            return true;
        }
    }
    if find_program_in_path("xdotool").is_some() {
        let mv = Command::new("xdotool")
            .args([
                "windowmove",
                "--sync",
                win_id,
                &rect.x.to_string(),
                &rect.y.to_string(),
            ])
            .status()
            .is_ok_and(|s| s.success());
        let sz = Command::new("xdotool")
            .args([
                "windowsize",
                "--sync",
                win_id,
                &rect.width.to_string(),
                &rect.height.to_string(),
            ])
            .status()
            .is_ok_and(|s| s.success());
        return mv && sz;
    }
    false
}

pub fn fit_external_window_to_rect(target: RectArea, _scale_factor: f64) -> bool {
    if target.width < 120 || target.height < 120 {
        return false;
    }
    let recorded = recorded_external_window_slot()
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(win) = recorded else {
        return false;
    };
    move_resize_x11_window(&win.window_id, target)
}

pub fn restore_fitted_external_window() -> bool {
    let recorded = recorded_external_window_slot()
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    let Some(win) = recorded else {
        return false;
    };
    let Some(orig) = win.original_rect else {
        return false;
    };
    move_resize_x11_window(&win.window_id, orig)
}

fn try_set_wallpaper_gnome(uri: &str) -> bool {
    let mut ok = false;
    for key in ["picture-uri", "picture-uri-dark"] {
        if Command::new("gsettings")
            .args(["set", "org.gnome.desktop.background", key, uri])
            .status()
            .is_ok_and(|s| s.success())
        {
            ok = true;
        }
    }
    ok
}

fn try_set_wallpaper_kde(canonical_str: &str) -> bool {
    if Command::new("plasma-apply-wallpaperimage")
        .arg(canonical_str)
        .status()
        .is_ok_and(|s| s.success())
    {
        return true;
    }
    let escaped = canonical_str.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "var allDesktops = desktops(); for (var i = 0; i < allDesktops.length; i++) {{ var d = allDesktops[i]; d.wallpaperPlugin = \"org.kde.image\"; d.currentConfigGroup = Array(\"Wallpaper\", \"org.kde.image\", \"General\"); d.writeConfig(\"Image\", \"file://{escaped}\"); }}"
    );
    for qdbus in ["qdbus6", "qdbus", "qdbus-qt5"] {
        if find_program_in_path(qdbus).is_some()
            && Command::new(qdbus)
                .args([
                    "org.kde.plasmashell",
                    "/PlasmaShell",
                    "org.kde.PlasmaShell.evaluateScript",
                    &script,
                ])
                .status()
                .is_ok_and(|s| s.success())
        {
            return true;
        }
    }
    false
}

fn try_set_wallpaper_xfce(canonical_str: &str) -> bool {
    let Ok(out) = Command::new("xfconf-query")
        .args(["-c", "xfce4-desktop", "-l"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let mut updated = false;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let prop = line.trim();
        if (prop.ends_with("/last-image") || prop.ends_with("/image-path"))
            && Command::new("xfconf-query")
                .args(["-c", "xfce4-desktop", "-p", prop, "-s", canonical_str])
                .status()
                .is_ok_and(|s| s.success())
        {
            updated = true;
        }
    }
    updated
}

fn try_set_wallpaper_cinnamon_or_mate(uri: &str, canonical_str: &str) -> bool {
    if Command::new("gsettings")
        .args(["set", "org.cinnamon.desktop.background", "picture-uri", uri])
        .status()
        .is_ok_and(|s| s.success())
    {
        return true;
    }
    Command::new("gsettings")
        .args(["set", "org.mate.background", "picture-filename", canonical_str])
        .status()
        .is_ok_and(|s| s.success())
}

fn try_set_wallpaper_wlroots(canonical_str: &str) -> bool {
    if find_program_in_path("swww").is_some()
        && Command::new("swww")
            .args(["img", canonical_str])
            .status()
            .is_ok_and(|s| s.success())
    {
        return true;
    }
    if find_program_in_path("swaymsg").is_some()
        && Command::new("swaymsg")
            .args(["output", "*", "bg", canonical_str, "fill"])
            .status()
            .is_ok_and(|s| s.success())
    {
        return true;
    }
    if find_program_in_path("hyprctl").is_some() {
        let _ = Command::new("hyprctl")
            .args(["hyprpaper", "preload", canonical_str])
            .status();
        let wallpaper_arg = format!(",{canonical_str}");
        if Command::new("hyprctl")
            .args(["hyprpaper", "wallpaper", &wallpaper_arg])
            .status()
            .is_ok_and(|s| s.success())
        {
            return true;
        }
    }
    if find_program_in_path("swaybg").is_some() {
        let _ = Command::new("pkill").args(["-x", "swaybg"]).status();
        if Command::new("swaybg")
            .args(["-i", canonical_str, "-m", "fill"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return true;
        }
    }
    false
}

/// Sets desktop wallpaper across GNOME, KDE Plasma, XFCE, Cinnamon/MATE, and Sway/Hyprland.
pub fn set_desktop_wallpaper(path: &Path) -> PlatformResult<()> {
    let canonical = fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("壁纸图片路径无效: {e}")))?;
    let canonical_str = canonical.to_string_lossy().into_owned();
    let uri = format!("file://{canonical_str}");
    let de = detect_desktop_env_lower();

    let preferred_ok = if de.contains("kde") || de.contains("plasma") {
        try_set_wallpaper_kde(&canonical_str)
    } else if de.contains("xfce") {
        try_set_wallpaper_xfce(&canonical_str)
    } else if de.contains("cinnamon") || de.contains("mate") {
        try_set_wallpaper_cinnamon_or_mate(&uri, &canonical_str)
    } else if de.contains("sway") || de.contains("hyprland") {
        try_set_wallpaper_wlroots(&canonical_str)
    } else if de.contains("gnome") || de.contains("ubuntu") || de.contains("budgie") {
        try_set_wallpaper_gnome(&uri)
    } else {
        false
    };

    if preferred_ok
        || try_set_wallpaper_gnome(&uri)
        || try_set_wallpaper_kde(&canonical_str)
        || try_set_wallpaper_xfce(&canonical_str)
        || try_set_wallpaper_cinnamon_or_mate(&uri, &canonical_str)
        || try_set_wallpaper_wlroots(&canonical_str)
    {
        Ok(())
    } else {
        Err(PlatformError::Image(
            "当前桌面环境暂不支持自动切换壁纸".to_string(),
        ))
    }
}

fn percent_encode_trash_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let b = *byte;
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Formats current UTC timestamp as FreeDesktop Trash `YYYY-MM-DDTHH:MM:SS`.
fn format_trash_deletion_date(now: SystemTime) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Civil calendar conversion from Unix epoch days (Howard Hinnant algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

/// Moves a local file into the FreeDesktop Trash (`~/.local/share/Trash/files`) with compliant
/// `info/<name>.trashinfo` metadata so desktop file managers can inspect or restore it cleanly.
pub fn move_file_to_trash(path: &Path) -> PlatformResult<()> {
    let canonical = fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("目标文件不存在或无法访问: {e}")))?;
    let data_home = dirs::data_local_dir()
        .ok_or_else(|| PlatformError::Image("无法定位本地数据目录".to_string()))?;
    let trash_root = data_home.join("Trash");
    let files_dir = trash_root.join("files");
    let info_dir = trash_root.join("info");
    fs::create_dir_all(&files_dir)
        .map_err(|e| PlatformError::Image(format!("创建回收站目录失败: {e}")))?;
    fs::create_dir_all(&info_dir)
        .map_err(|e| PlatformError::Image(format!("创建回收站元数据目录失败: {e}")))?;

    let file_name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("photo");
    let mut dest = resolve_unique_file_path(&files_dir, file_name);
    let mut dest_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("photo")
        .to_string();
    let mut info_path = info_dir.join(format!("{dest_name}.trashinfo"));
    let mut suffix = 1u32;
    while info_path.exists() || dest.exists() {
        let candidate_name = format!("{file_name}.{suffix}");
        dest = files_dir.join(&candidate_name);
        dest_name = candidate_name;
        info_path = info_dir.join(format!("{dest_name}.trashinfo"));
        suffix = suffix.saturating_add(1);
    }

    let encoded_orig = percent_encode_trash_path(&canonical.to_string_lossy());
    let deletion_date = format_trash_deletion_date(SystemTime::now());
    let trashinfo_body = format!(
        "[Trash Info]\nPath={encoded_orig}\nDeletionDate={deletion_date}\n"
    );
    fs::write(&info_path, trashinfo_body)
        .map_err(|e| PlatformError::Image(format!("写入回收站元数据失败: {e}")))?;

    if fs::rename(&canonical, &dest).is_err() {
        if let Err(copy_err) = fs::copy(&canonical, &dest) {
            let _ = fs::remove_file(&info_path);
            return Err(PlatformError::Image(format!("移入回收站失败: {copy_err}")));
        }
        let _ = fs::remove_file(&canonical);
    }
    Ok(())
}

/// Queries whether desktop icons are hidden across GNOME, Cinnamon, MATE, XFCE, and KDE Plasma.
pub fn are_desktop_icons_hidden() -> bool {
    let de = detect_desktop_env_lower();
    if de.contains("xfce") {
        if let Some(out) =
            run_command_stdout("xfconf-query", &["-c", "xfce4-desktop", "-p", "/desktop-icons/style"])
        {
            return out.trim() == "0";
        }
    }
    if de.contains("cinnamon") {
        if let Some(out) =
            run_command_stdout("gsettings", &["get", "org.nemo.desktop", "show-desktop-icons"])
        {
            return out.trim().eq_ignore_ascii_case("false");
        }
    }
    if de.contains("mate") {
        if let Some(out) =
            run_command_stdout("gsettings", &["get", "org.mate.background", "show-desktop-icons"])
        {
            return out.trim().eq_ignore_ascii_case("false");
        }
    }
    run_command_stdout(
        "gsettings",
        &["get", "org.gnome.desktop.background", "show-desktop-icons"],
    )
    .is_some_and(|out| out.trim().eq_ignore_ascii_case("false"))
}

/// Hides or reveals desktop icons across GNOME, Cinnamon, MATE, XFCE, and KDE Plasma.
pub fn set_desktop_icons_hidden(hidden: bool) -> PlatformResult<bool> {
    let val = if hidden { "false" } else { "true" };
    let de = detect_desktop_env_lower();

    if de.contains("xfce")
        && Command::new("xfconf-query")
            .args([
                "-c",
                "xfce4-desktop",
                "-p",
                "/desktop-icons/style",
                "-s",
                if hidden { "0" } else { "2" },
            ])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Ok(hidden);
    }

    if de.contains("cinnamon")
        && Command::new("gsettings")
            .args(["set", "org.nemo.desktop", "show-desktop-icons", val])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Ok(hidden);
    }

    if de.contains("mate")
        && Command::new("gsettings")
            .args(["set", "org.mate.background", "show-desktop-icons", val])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Ok(hidden);
    }

    if de.contains("kde") || de.contains("plasma") {
        let plugin = if hidden {
            "org.kde.desktopcontainment"
        } else {
            "org.kde.plasma.folder"
        };
        let kde_script = format!(
            "var ds = desktops(); for (var i = 0; i < ds.length; i++) {{ ds[i].currentConfigGroup = ['General']; ds[i].writeConfig('positions', ''); ds[i].type = '{plugin}'; }}"
        );
        for qdbus in ["qdbus6", "qdbus"] {
            if find_program_in_path(qdbus).is_some()
                && Command::new(qdbus)
                    .args([
                        "org.kde.plasmashell",
                        "/PlasmaShell",
                        "org.kde.PlasmaShell.evaluateScript",
                        &kde_script,
                    ])
                    .status()
                    .is_ok_and(|s| s.success())
            {
                return Ok(hidden);
            }
        }
    }

    // GNOME (classic schema + Ubuntu/GNOME DING extension toggle)
    let gnome_ok = Command::new("gsettings")
        .args(["set", "org.gnome.desktop.background", "show-desktop-icons", val])
        .status()
        .is_ok_and(|s| s.success());
    let ding_action = if hidden { "disable" } else { "enable" };
    let ding_ok = find_program_in_path("gnome-extensions").is_some()
        && Command::new("gnome-extensions")
            .args([ding_action, "ding@rastersoft.com"])
            .status()
            .is_ok_and(|s| s.success());

    if gnome_ok || ding_ok {
        Ok(hidden)
    } else {
        Err(PlatformError::Image(
            "当前桌面环境暂不支持切换桌面图标显示".to_string(),
        ))
    }
}
