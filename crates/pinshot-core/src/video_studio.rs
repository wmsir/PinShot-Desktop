use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const STUDIO_PROJECT_VERSION: u32 = 1;
pub const TELEMETRY_SIDECAR_VERSION: u32 = 1;

fn default_true() -> bool {
    true
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_half_f32() -> f32 {
    0.5
}

fn default_bezier_p1_x() -> f32 {
    0.33
}

fn default_bezier_p1_y() -> f32 {
    0.0
}

fn default_bezier_p2_x() -> f32 {
    0.20
}

fn default_bezier_p2_y() -> f32 {
    1.0
}

fn default_motion_blur_f32() -> f32 {
    0.35
}

fn default_studio_version() -> u32 {
    STUDIO_PROJECT_VERSION
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecordingWorkflowMode {
    #[default]
    Studio,
    Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecordingTargetKind {
    #[default]
    Display,
    Window,
    Region,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordableWindowInfo {
    pub window_id: u32,
    pub title: String,
    pub app_name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub display_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CameraBubbleShape {
    #[default]
    Circle,
    Rounded,
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CameraBubbleSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CameraBubbleCorner {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CameraBubbleConfig {
    pub enabled: bool,
    pub shape: CameraBubbleShape,
    pub size: CameraBubbleSize,
    pub corner: CameraBubbleCorner,
    #[serde(default = "default_true")]
    pub mirrored: bool,
    pub exclude_from_capture: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

impl Default for CameraBubbleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shape: CameraBubbleShape::Circle,
            size: CameraBubbleSize::Medium,
            corner: CameraBubbleCorner::BottomLeft,
            mirrored: true,
            exclude_from_capture: false,
            device_id: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CursorSample {
    pub t_ms: u64,
    pub x: f32,
    pub y: f32,
    pub pressed: bool,
}

/// Global cursor trajectory sample persisted in `<video>.track.json` (`(t_ms, norm_x, norm_y, clicked)`).
/// Supports seamless serde round-trip with both `normX`/`normY`/`clicked` and `x`/`y`/`pressed`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CursorTrackPoint {
    pub t_ms: u64,
    #[serde(alias = "x")]
    pub norm_x: f32,
    #[serde(alias = "y")]
    pub norm_y: f32,
    #[serde(alias = "pressed")]
    pub clicked: bool,
}

impl From<CursorSample> for CursorTrackPoint {
    fn from(s: CursorSample) -> Self {
        Self {
            t_ms: s.t_ms,
            norm_x: s.x,
            norm_y: s.y,
            clicked: s.pressed,
        }
    }
}

impl From<CursorTrackPoint> for CursorSample {
    fn from(p: CursorTrackPoint) -> Self {
        Self {
            t_ms: p.t_ms,
            x: p.norm_x,
            y: p.norm_y,
            pressed: p.clicked,
        }
    }
}

/// Active audio keep-interval `[start_ms, end_ms]` produced by silence auto-cut analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioKeepRange {
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Result returned by `auto_cut_video_silences` containing kept active-speech ranges,
/// non-destructive `StudioClipSegment`s (silent intervals marked `deleted = true`), and
/// downsampled dBFS envelope bars for interactive Studio timeline visualization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SilenceAutoCutResult {
    pub keep_ranges: Vec<AudioKeepRange>,
    pub segments: Vec<StudioClipSegment>,
    pub envelope_db: Vec<f32>,
    pub frame_ms: u64,
    pub original_duration_ms: u64,
    pub kept_duration_ms: u64,
    pub removed_silence_ms: u64,
    pub removed_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ClickEvent {
    pub t_ms: u64,
    pub x: f32,
    pub y: f32,
    pub button: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordingMarker {
    pub id: String,
    pub t_ms: u64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordedKeystrokeEvent {
    pub timestamp_ms: u64,
    pub label: String,
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[serde(default)]
    pub is_shortcut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeystrokeHudPosition {
    #[default]
    BottomCenter,
    BottomLeft,
    BottomRight,
    TopCenter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeystrokeHudTheme {
    #[default]
    GlassDark,
    FrostLight,
    NeonAccent,
    MinimalMono,
}

fn default_keystroke_hold_ms() -> u64 {
    1400
}

fn default_keystroke_max_pills() -> u32 {
    3
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeystrokeHudConfig {
    pub enabled: bool,
    /// Privacy default is `false`: only modifier combos (e.g. `Ctrl + Shift + P`, `⌘ + S`)
    /// and navigation/function keys (`Enter`, `Esc`, `F1`..`F12`) are shown so typed passwords never leak.
    pub show_all_keys: bool,
    pub position: KeystrokeHudPosition,
    pub theme: KeystrokeHudTheme,
    #[serde(default = "default_keystroke_hold_ms")]
    pub hold_duration_ms: u64,
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    #[serde(default = "default_keystroke_max_pills")]
    pub max_visible_pills: u32,
}

impl Default for KeystrokeHudConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_all_keys: false,
            position: KeystrokeHudPosition::BottomCenter,
            theme: KeystrokeHudTheme::GlassDark,
            hold_duration_ms: 1400,
            scale: 1.0,
            max_visible_pills: 3,
        }
    }
}

/// Returns `true` when `key` is a navigation, control, or function key that is always safe to show.
pub fn is_safe_action_key(key: &str) -> bool {
    let norm = key.trim().to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "enter"
            | "return"
            | "esc"
            | "escape"
            | "tab"
            | "space"
            | "backspace"
            | "delete"
            | "del"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "pgup"
            | "pgdn"
            | "insert"
            | "capslock"
            | "printscreen"
            | "arrowup"
            | "arrowdown"
            | "arrowleft"
            | "arrowright"
            | "up"
            | "down"
            | "left"
            | "right"
            | "↑"
            | "↓"
            | "←"
            | "→"
            | "f1"
            | "f2"
            | "f3"
            | "f4"
            | "f5"
            | "f6"
            | "f7"
            | "f8"
            | "f9"
            | "f10"
            | "f11"
            | "f12"
    )
}

fn canonicalize_key_token(raw_key: &str) -> Option<(String, bool)> {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    // Ignore bare modifier-only presses
    if matches!(
        lower.as_str(),
        "control" | "ctrl" | "shift" | "alt" | "option" | "meta" | "cmd" | "command" | "win" | "super"
    ) {
        return None;
    }
    let display = match lower.as_str() {
        "enter" | "return" => "Enter".to_string(),
        "esc" | "escape" => "Esc".to_string(),
        "tab" => "Tab".to_string(),
        " " | "space" | "spacebar" => "Space".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" | "del" => "Delete".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" | "pgup" => "PgUp".to_string(),
        "pagedown" | "pgdn" => "PgDn".to_string(),
        "arrowup" | "up" | "↑" => "↑".to_string(),
        "arrowdown" | "down" | "↓" => "↓".to_string(),
        "arrowleft" | "left" | "←" => "←".to_string(),
        "arrowright" | "right" | "→" => "→".to_string(),
        "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12" => {
            lower.to_ascii_uppercase()
        }
        _ => {
            if trimmed.chars().count() == 1 {
                trimmed.to_ascii_uppercase()
            } else {
                trimmed.chars().take(16).collect()
            }
        }
    };
    let is_action = is_safe_action_key(&display);
    Some((display, is_action))
}

fn canonicalize_modifiers(modifiers: &[String], is_macos: bool) -> Vec<String> {
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut has_meta = false;
    for raw in modifiers {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "⌃" => has_ctrl = true,
            "alt" | "option" | "opt" | "⌥" => has_alt = true,
            "shift" | "⇧" => has_shift = true,
            "meta" | "cmd" | "command" | "win" | "super" | "⌘" => has_meta = true,
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(4);
    if is_macos {
        if has_ctrl {
            out.push("⌃".to_string());
        }
        if has_alt {
            out.push("⌥".to_string());
        }
        if has_shift {
            out.push("⇧".to_string());
        }
        if has_meta {
            out.push("⌘".to_string());
        }
    } else {
        if has_ctrl {
            out.push("Ctrl".to_string());
        }
        if has_alt {
            out.push("Alt".to_string());
        }
        if has_shift {
            out.push("Shift".to_string());
        }
        if has_meta {
            out.push("Win".to_string());
        }
    }
    out
}

/// Formats and privacy-filters a recorded keystroke event.
///
/// Privacy default (`show_all_keys == false`):
/// - Modifier combinations (`Ctrl + Shift + P`, `⌘ + S`, `Alt + Tab`) are allowed (`is_shortcut = true`).
/// - Navigation / function keys (`Enter`, `Esc`, `F5`, arrows) are allowed (`is_shortcut = true`).
/// - Plain single-character typing (including `Shift` + single letter/digit typing passwords) is
///   suppressed unless `show_all_keys == true` or paired with Ctrl/Alt/Meta!
pub fn format_recorded_keystroke(
    timestamp_ms: u64,
    modifiers: &[String],
    raw_key: &str,
    show_all_keys: bool,
    is_macos: bool,
) -> Option<RecordedKeystrokeEvent> {
    let (key_display, is_action) = canonicalize_key_token(raw_key)?;
    let norm_mods = canonicalize_modifiers(modifiers, is_macos);
    let has_command_mod = norm_mods
        .iter()
        .any(|m| !matches!(m.as_str(), "Shift" | "⇧"));
    let is_shortcut = has_command_mod || is_action || (norm_mods.len() >= 2);

    if !is_shortcut && !show_all_keys {
        return None;
    }

    let mut parts = norm_mods.clone();
    parts.push(key_display);
    Some(RecordedKeystrokeEvent {
        timestamp_ms,
        label: parts.join(" + "),
        modifiers: norm_mods,
        is_shortcut,
    })
}

/// Evaluates visible keystroke HUD pills at `src_ms` with smooth fade-in / fade-out alpha `[0..1]`.
pub fn active_keystrokes_at_ms<'a>(
    events: &'a [RecordedKeystrokeEvent],
    config: &KeystrokeHudConfig,
    src_ms: u64,
) -> Vec<(&'a RecordedKeystrokeEvent, f32)> {
    if !config.enabled || events.is_empty() {
        return Vec::new();
    }
    let hold_ms = config.hold_duration_ms.clamp(400, 5000);
    let max_pills = config.max_visible_pills.clamp(1, 5) as usize;
    let fade_in_ms = 110_u64;
    let fade_out_ms = 260_u64.min(hold_ms / 2);

    let mut active: Vec<(&'a RecordedKeystrokeEvent, f32)> = Vec::new();
    for ev in events {
        if ev.label.trim().is_empty() {
            continue;
        }
        if !config.show_all_keys && !ev.is_shortcut && !is_safe_action_key(&ev.label) {
            continue;
        }
        if src_ms < ev.timestamp_ms {
            continue;
        }
        let age = src_ms - ev.timestamp_ms;
        if age > hold_ms {
            continue;
        }
        let alpha = if age < fade_in_ms {
            (age as f32 / fade_in_ms as f32).clamp(0.15, 1.0)
        } else if age + fade_out_ms > hold_ms {
            let rem = hold_ms.saturating_sub(age);
            (rem as f32 / fade_out_ms.max(1) as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if alpha > 0.02 {
            active.push((ev, alpha));
        }
    }
    active.sort_by_key(|(ev, _)| ev.timestamp_ms);
    if active.len() > max_pills {
        let drop_cnt = active.len() - max_pills;
        active.drain(0..drop_cnt);
    }
    active
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordingTelemetrySidecar {
    pub version: u32,
    pub video_width: u32,
    pub video_height: u32,
    pub duration_ms: u64,
    pub fps: u32,
    pub cursor_samples: Vec<CursorSample>,
    pub clicks: Vec<ClickEvent>,
    pub markers: Vec<RecordingMarker>,
    #[serde(default)]
    pub keystrokes: Vec<RecordedKeystrokeEvent>,
}

impl Default for RecordingTelemetrySidecar {
    fn default() -> Self {
        Self {
            version: TELEMETRY_SIDECAR_VERSION,
            video_width: 0,
            video_height: 0,
            duration_ms: 0,
            fps: 30,
            cursor_samples: Vec::new(),
            clicks: Vec::new(),
            markers: Vec::new(),
            keystrokes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioAspectRatio {
    #[default]
    Auto,
    #[serde(rename = "16_9")]
    Ratio16x9,
    #[serde(rename = "9_16")]
    Ratio9x16,
    #[serde(rename = "4_3")]
    Ratio4x3,
    #[serde(rename = "1_1")]
    Ratio1x1,
    #[serde(rename = "4_5")]
    Ratio4x5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioBackgroundKind {
    #[default]
    Gradient,
    Solid,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioBackgroundConfig {
    pub kind: StudioBackgroundKind,
    pub preset_id: String,
    pub color_start: String,
    pub color_end: String,
    pub angle_deg: f32,
    pub padding_px: u32,
    pub corner_radius_px: u32,
    pub shadow_strength: f32,
    pub aspect_ratio: StudioAspectRatio,
    pub show_window_chrome: bool,
}

impl Default for StudioBackgroundConfig {
    fn default() -> Self {
        Self {
            kind: StudioBackgroundKind::Gradient,
            preset_id: "ocean_dusk".to_string(),
            color_start: "#1E3A8A".to_string(),
            color_end: "#0EA5E9".to_string(),
            angle_deg: 135.0,
            padding_px: 56,
            corner_radius_px: 18,
            shadow_strength: 0.45,
            aspect_ratio: StudioAspectRatio::Auto,
            show_window_chrome: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioCursorStyle {
    #[default]
    Arrow,
    Ring,
    Spotlight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioCursorConfig {
    pub enabled: bool,
    pub scale: f32,
    pub style: StudioCursorStyle,
    pub smoothing: f32,
    pub click_ripple: bool,
    pub ripple_color: String,
    pub hide_when_idle: bool,
    #[serde(default = "default_motion_blur_f32")]
    pub motion_blur: f32,
}

impl Default for StudioCursorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            scale: 1.35,
            style: StudioCursorStyle::Arrow,
            smoothing: 0.55,
            click_ripple: true,
            ripple_color: "#38BDF8".to_string(),
            hide_when_idle: false,
            motion_blur: 0.35,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioClipSegment {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default = "default_one_f32")]
    pub speed: f32,
    pub muted: bool,
    pub deleted: bool,
}

impl Default for StudioClipSegment {
    fn default() -> Self {
        Self {
            id: "seg_0".to_string(),
            start_ms: 0,
            end_ms: 0,
            speed: 1.0,
            muted: false,
            deleted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioZoomSegment {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub scale: f32,
    #[serde(default = "default_half_f32")]
    pub focus_x: f32,
    #[serde(default = "default_half_f32")]
    pub focus_y: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_focus_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_focus_y: Option<f32>,
    pub auto_follow: bool,
    pub easing_ms: u64,
    #[serde(default = "default_bezier_p1_x")]
    pub bezier_p1_x: f32,
    #[serde(default = "default_bezier_p1_y")]
    pub bezier_p1_y: f32,
    #[serde(default = "default_bezier_p2_x")]
    pub bezier_p2_x: f32,
    #[serde(default = "default_bezier_p2_y")]
    pub bezier_p2_y: f32,
    #[serde(default = "default_motion_blur_f32")]
    pub motion_blur: f32,
}

impl Default for StudioZoomSegment {
    fn default() -> Self {
        Self {
            id: "zoom_0".to_string(),
            start_ms: 0,
            end_ms: 2000,
            scale: 1.8,
            focus_x: 0.5,
            focus_y: 0.5,
            end_focus_x: None,
            end_focus_y: None,
            auto_follow: true,
            easing_ms: 420,
            bezier_p1_x: 0.33,
            bezier_p1_y: 0.0,
            bezier_p2_x: 0.20,
            bezier_p2_y: 1.0,
            motion_blur: 0.35,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioAnnotationKind {
    #[default]
    Arrow,
    Rect,
    Ellipse,
    Highlight,
    Blur,
    StepBadge,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioAnnotation {
    pub id: String,
    pub kind: StudioAnnotationKind,
    pub start_ms: u64,
    pub end_ms: u64,
    pub x: f32,
    pub y: f32,
    pub x2: f32,
    pub y2: f32,
    pub color: String,
    pub stroke_width: f32,
    pub text: String,
    pub step_number: u32,
}

impl Default for StudioAnnotation {
    fn default() -> Self {
        Self {
            id: "ann_0".to_string(),
            kind: StudioAnnotationKind::Arrow,
            start_ms: 0,
            end_ms: 3000,
            x: 0.35,
            y: 0.35,
            x2: 0.55,
            y2: 0.55,
            color: "#EF4444".to_string(),
            stroke_width: 4.0,
            text: String::new(),
            step_number: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioCaptionStyle {
    #[default]
    Pill,
    BoldOutline,
    Minimal,
    Karaoke,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioCaptionCue {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioCaptionConfig {
    pub enabled: bool,
    pub style: StudioCaptionStyle,
    pub font_size_px: u32,
    pub text_color: String,
    pub bg_color: String,
    pub position_y: f32,
    pub cues: Vec<StudioCaptionCue>,
}

impl Default for StudioCaptionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: StudioCaptionStyle::Pill,
            font_size_px: 28,
            text_color: "#FFFFFF".to_string(),
            bg_color: "#0F172A".to_string(),
            position_y: 0.88,
            cues: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioVoiceEqPreset {
    #[default]
    Natural,
    ClearVoice,
    WarmBroadcast,
    Bright,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioAudioConfig {
    pub muted: bool,
    #[serde(default = "default_one_f32")]
    pub gain: f32,
    pub voice_eq: StudioVoiceEqPreset,
    pub normalize: bool,
}

impl Default for StudioAudioConfig {
    fn default() -> Self {
        Self {
            muted: false,
            gain: 1.0,
            voice_eq: StudioVoiceEqPreset::Natural,
            normalize: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoStudioProject {
    #[serde(default = "default_studio_version")]
    pub version: u32,
    pub video_path: String,
    pub source_width: u32,
    pub source_height: u32,
    pub duration_ms: u64,
    pub background: StudioBackgroundConfig,
    pub cursor: StudioCursorConfig,
    pub segments: Vec<StudioClipSegment>,
    pub zoom_segments: Vec<StudioZoomSegment>,
    pub annotations: Vec<StudioAnnotation>,
    pub captions: StudioCaptionConfig,
    pub audio: StudioAudioConfig,
    pub markers: Vec<RecordingMarker>,
    #[serde(default)]
    pub keystroke_hud: KeystrokeHudConfig,
    #[serde(default)]
    pub keystrokes: Vec<RecordedKeystrokeEvent>,
    pub telemetry: RecordingTelemetrySidecar,
}

impl Default for VideoStudioProject {
    fn default() -> Self {
        Self {
            version: STUDIO_PROJECT_VERSION,
            video_path: String::new(),
            source_width: 1920,
            source_height: 1080,
            duration_ms: 0,
            background: StudioBackgroundConfig::default(),
            cursor: StudioCursorConfig::default(),
            segments: Vec::new(),
            zoom_segments: Vec::new(),
            annotations: Vec::new(),
            captions: StudioCaptionConfig::default(),
            audio: StudioAudioConfig::default(),
            markers: Vec::new(),
            keystroke_hud: KeystrokeHudConfig::default(),
            keystrokes: Vec::new(),
            telemetry: RecordingTelemetrySidecar::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioExportFormat {
    #[default]
    Mp4H264,
    Mp4H265,
    Gif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StudioExportResolution {
    Source,
    #[serde(rename = "720p")]
    Hd720p,
    #[default]
    #[serde(rename = "1080p")]
    Hd1080p,
    #[serde(rename = "4k")]
    Uhd4k,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioOverlayStamp {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioExportRequest {
    pub project: VideoStudioProject,
    pub format: StudioExportFormat,
    pub resolution: StudioExportResolution,
    pub fps: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    pub upload_after: bool,
    pub overlay_stamps: Vec<StudioOverlayStamp>,
}

impl Default for StudioExportRequest {
    fn default() -> Self {
        Self {
            project: VideoStudioProject::default(),
            format: StudioExportFormat::Mp4H264,
            resolution: StudioExportResolution::Hd1080p,
            fps: 30,
            target_path: None,
            upload_after: false,
            overlay_stamps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioExportProgress {
    pub percent: f32,
    pub stage: String,
    pub current_frame: u64,
    pub total_frames: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioExportResult {
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub file_size_bytes: u64,
    pub uploaded_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudioCameraState {
    pub zoom: f32,
    pub center_x: f32,
    pub center_y: f32,
}

impl Default for StudioCameraState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            center_x: 0.5,
            center_y: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudioCursorState {
    pub x: f32,
    pub y: f32,
    pub visible: bool,
    pub ripple_progress: Option<f32>,
    pub velocity_x: f32,
    pub velocity_y: f32,
    pub motion_blur_intensity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StudioCanvasLayout {
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub card_x: u32,
    pub card_y: u32,
    pub card_width: u32,
    pub card_height: u32,
    pub chrome_height: u32,
    pub video_x: u32,
    pub video_y: u32,
    pub video_width: u32,
    pub video_height: u32,
    pub corner_radius: u32,
}

/// Builds a fresh default `VideoStudioProject` with a single full-duration clip segment and
/// optional auto-generated click-driven zoom segments when telemetry is present.
pub fn build_default_studio_project(
    video_path: String,
    source_width: u32,
    source_height: u32,
    duration_ms: u64,
    telemetry: RecordingTelemetrySidecar,
    auto_generate_zooms: bool,
) -> VideoStudioProject {
    let safe_dur = duration_ms.max(telemetry.duration_ms).max(500);
    let has_telemetry = !telemetry.cursor_samples.is_empty() || !telemetry.clicks.is_empty();
    let zoom_segments = if auto_generate_zooms && !telemetry.clicks.is_empty() {
        generate_auto_zoom_segments(&telemetry, safe_dur, 1.85)
    } else {
        Vec::new()
    };
    let markers = telemetry.markers.clone();
    VideoStudioProject {
        version: STUDIO_PROJECT_VERSION,
        video_path,
        source_width: source_width.max(2),
        source_height: source_height.max(2),
        duration_ms: safe_dur,
        background: StudioBackgroundConfig::default(),
        cursor: StudioCursorConfig {
            enabled: has_telemetry,
            ..StudioCursorConfig::default()
        },
        segments: vec![StudioClipSegment {
            id: "seg_1".to_string(),
            start_ms: 0,
            end_ms: safe_dur,
            speed: 1.0,
            muted: false,
            deleted: false,
        }],
        zoom_segments,
        annotations: Vec::new(),
        captions: StudioCaptionConfig::default(),
        audio: StudioAudioConfig::default(),
        markers,
        keystroke_hud: KeystrokeHudConfig::default(),
        keystrokes: Vec::new(),
        telemetry,
    }
}

/// Clusters recorded mouse click events into smooth, non-overlapping Auto-Zoom segments.
/// Clicks occurring within `1800ms` of the previous click extend the same zoom window rather
/// than causing jarring zoom-in / zoom-out oscillation.
pub fn generate_auto_zoom_segments(
    telemetry: &RecordingTelemetrySidecar,
    duration_ms: u64,
    default_scale: f32,
) -> Vec<StudioZoomSegment> {
    if telemetry.clicks.is_empty() || duration_ms < 400 {
        return Vec::new();
    }
    let scale = default_scale.clamp(1.2, 3.0);
    let mut clicks = telemetry.clicks.clone();
    clicks.sort_by_key(|c| c.t_ms);

    let mut out: Vec<StudioZoomSegment> = Vec::new();
    let merge_gap_ms = 1800u64;
    let lead_in_ms = 260u64;
    let tail_ms = 1150u64;

    let mut i = 0usize;
    while i < clicks.len() {
        let first = &clicks[i];
        let mut last_t = first.t_ms;
        let mut sum_x = first.x.clamp(0.05, 0.95);
        let mut sum_y = first.y.clamp(0.05, 0.95);
        let mut count = 1.0f32;
        let mut j = i + 1;
        while j < clicks.len() && clicks[j].t_ms.saturating_sub(last_t) <= merge_gap_ms {
            last_t = clicks[j].t_ms;
            sum_x += clicks[j].x.clamp(0.05, 0.95);
            sum_y += clicks[j].y.clamp(0.05, 0.95);
            count += 1.0;
            j += 1;
        }

        let start_ms = first.t_ms.saturating_sub(lead_in_ms);
        let end_ms = last_t.saturating_add(tail_ms).min(duration_ms);
        if end_ms > start_ms.saturating_add(450) {
            let clamped_start = if let Some(prev) = out.last() {
                start_ms.max(prev.end_ms.saturating_add(120))
            } else {
                start_ms
            };
            if end_ms > clamped_start.saturating_add(400) {
                let idx = out.len() + 1;
                out.push(StudioZoomSegment {
                    id: format!("zoom_auto_{idx}"),
                    start_ms: clamped_start,
                    end_ms,
                    scale,
                    focus_x: (sum_x / count).clamp(0.05, 0.95),
                    focus_y: (sum_y / count).clamp(0.05, 0.95),
                    end_focus_x: None,
                    end_focus_y: None,
                    auto_follow: true,
                    easing_ms: 360,
                    bezier_p1_x: 0.33,
                    bezier_p1_y: 0.0,
                    bezier_p2_x: 0.20,
                    bezier_p2_y: 1.0,
                    motion_blur: 0.35,
                });
            }
        }
        i = j;
    }

    out.truncate(32);
    out
}

/// Solves a 1D monotonic cubic-Bezier curve `B(u)` with `P0=(0,0)`, `P1=(x1,y1)`, `P2=(x2,y2)`, `P3=(1,1)`
/// and blends it with a C²-continuous quintic boundary envelope so velocity and acceleration vanish at `t=0` & `t=1`.
pub fn evaluate_cubic_bezier_easing(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    if clamped <= 0.0 {
        return 0.0;
    }
    if clamped >= 1.0 {
        return 1.0;
    }
    let cx1 = x1.clamp(0.0, 1.0);
    let cx2 = x2.clamp(0.0, 1.0);
    let cy1 = y1.clamp(0.0, 1.0);
    let cy2 = y2.clamp(0.0, 1.0);

    let bezier_coord = |u: f32, p1: f32, p2: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    };
    let bezier_slope = |u: f32, p1: f32, p2: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    };

    // Newton-Raphson with bisection safeguard for B_x(u) = clamped
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut u = clamped;
    for _ in 0..8 {
        let bx = bezier_coord(u, cx1, cx2);
        let err = bx - clamped;
        if err.abs() < 1e-5 {
            break;
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let d = bezier_slope(u, cx1, cx2);
        if d.abs() > 1e-4 {
            let cand = u - err / d;
            u = if cand > lo && cand < hi {
                cand
            } else {
                0.5 * (lo + hi)
            };
        } else {
            u = 0.5 * (lo + hi);
        }
    }
    let by = bezier_coord(u, cy1, cy2).clamp(0.0, 1.0);
    let c2 = smootherstep(clamped);
    // C²-smooth blend preserving Bezier pacing while enforcing zero endpoint curvature jerk
    (0.65 * by + 0.35 * c2).clamp(0.0, 1.0)
}

/// Evaluates critically-damped 2D spring cursor follower `(x, y, vx, vy)` at `src_ms`
/// (`x'' + 2*omega*x' + omega^2*(x - target) = 0`), eliminating high-frequency hand jitter
/// with zero overshoot and exact C² continuity.
pub fn sample_critically_damped_cursor(
    samples: &[CursorSample],
    src_ms: u64,
    smoothing: f32,
) -> Option<(f32, f32, f32, f32)> {
    if samples.is_empty() {
        return None;
    }
    let lookback_ms = 650_u64;
    let start_t = src_ms.saturating_sub(lookback_ms);
    let start_idx = samples
        .partition_point(|s| s.t_ms < start_t)
        .saturating_sub(1);
    let slice = &samples[start_idx..];
    if slice.is_empty() {
        let last = samples[samples.len() - 1];
        return Some((last.x.clamp(0.0, 1.0), last.y.clamp(0.0, 1.0), 0.0, 0.0));
    }

    // Natural angular frequency omega (rad/s): lower omega = smoother cinematic glide
    let omega = (24.0 - smoothing.clamp(0.0, 1.0) * 14.5).clamp(7.5, 26.0);
    let mut px = slice[0].x.clamp(0.0, 1.0);
    let mut py = slice[0].y.clamp(0.0, 1.0);
    let mut vx = 0.0_f32;
    let mut vy = 0.0_f32;
    let mut prev_t = slice[0].t_ms.min(src_ms);

    let step_spring = |pos: f32, vel: f32, target: f32, dt: f32| -> (f32, f32) {
        if dt <= 1e-5 {
            return (pos, vel);
        }
        let exp_term = (-omega * dt).exp();
        let err = pos - target;
        let c1 = err;
        let c2 = vel + omega * err;
        let next_pos = target + (c1 + c2 * dt) * exp_term;
        let next_vel = (c2 - omega * (c1 + c2 * dt)) * exp_term;
        (next_pos.clamp(0.0, 1.0), next_vel)
    };

    for s in slice.iter().skip(1) {
        if s.t_ms >= src_ms {
            let span = s.t_ms.saturating_sub(prev_t).max(1) as f32;
            let frac = (src_ms.saturating_sub(prev_t) as f32 / span).clamp(0.0, 1.0);
            let tx = (px + (s.x.clamp(0.0, 1.0) - px) * frac).clamp(0.0, 1.0);
            let ty = (py + (s.y.clamp(0.0, 1.0) - py) * frac).clamp(0.0, 1.0);
            let dt = (src_ms.saturating_sub(prev_t) as f32 / 1000.0).clamp(0.0, 0.25);
            let (nx, nvx) = step_spring(px, vx, tx, dt);
            let (ny, nvy) = step_spring(py, vy, ty, dt);
            return Some((nx, ny, nvx, nvy));
        }
        let dt = (s.t_ms.saturating_sub(prev_t) as f32 / 1000.0).clamp(0.0, 0.25);
        let (nx, nvx) = step_spring(px, vx, s.x.clamp(0.0, 1.0), dt);
        let (ny, nvy) = step_spring(py, vy, s.y.clamp(0.0, 1.0), dt);
        px = nx;
        py = ny;
        vx = nvx;
        vy = nvy;
        prev_t = s.t_ms;
    }

    let tail_dt = (src_ms.saturating_sub(prev_t) as f32 / 1000.0).clamp(0.0, 0.25);
    let last_target = slice[slice.len() - 1];
    let (nx, nvx) = step_spring(px, vx, last_target.x.clamp(0.0, 1.0), tail_dt);
    let (ny, nvy) = step_spring(py, vy, last_target.y.clamp(0.0, 1.0), tail_dt);
    Some((nx, ny, nvx, nvy))
}

/// Clusters global cursor trajectory samples (`click` hotspots + active focus dwells after movement)
/// into non-overlapping C²-smooth cubic-Bezier / critically-damped pan-and-zoom segments with
/// velocity-adaptive cursor motion-blur intensity.
pub fn generate_cursor_bezier_auto_zooms(
    samples: &[CursorTrackPoint],
    duration_ms: u64,
    max_zoom: f32,
    sensitivity: f32,
) -> Vec<StudioZoomSegment> {
    if samples.is_empty() || duration_ms < 450 {
        return Vec::new();
    }
    let sens = sensitivity.clamp(0.0, 1.0);
    let target_max_zoom = max_zoom.clamp(1.2, 3.5);

    let mut ordered: Vec<CursorTrackPoint> = samples.to_vec();
    ordered.sort_by_key(|s| s.t_ms);

    #[derive(Debug, Clone, Copy)]
    struct FocusHotspot {
        start_ms: u64,
        end_ms: u64,
        x: f32,
        y: f32,
        weight: f32,
        peak_speed: f32,
    }

    let mut hotspots: Vec<FocusHotspot> = Vec::new();

    // 1. Extract rising-edge click hotspots
    let mut prev_clicked = false;
    let mut last_click_ms = 0_u64;
    for (idx, pt) in ordered.iter().enumerate() {
        if pt.clicked && (!prev_clicked || pt.t_ms.saturating_sub(last_click_ms) >= 140) {
            let speed = if idx > 0 {
                let prev = ordered[idx - 1];
                let dt_s = (pt.t_ms.saturating_sub(prev.t_ms).max(16) as f32) / 1000.0;
                ((pt.norm_x - prev.norm_x).hypot(pt.norm_y - prev.norm_y) / dt_s).clamp(0.0, 6.0)
            } else {
                0.0
            };
            hotspots.push(FocusHotspot {
                start_ms: pt.t_ms,
                end_ms: pt.t_ms,
                x: pt.norm_x.clamp(0.05, 0.95),
                y: pt.norm_y.clamp(0.05, 0.95),
                weight: 1.5,
                peak_speed: speed,
            });
            last_click_ms = pt.t_ms;
        }
        prev_clicked = pt.clicked;
    }

    // 2. Detect active focus dwells (rapid cursor transit followed by deliberate tight inspection)
    let min_dwell_ms = (1280.0 - sens * 760.0).round() as u64; // 1280ms @ 0.0 -> 520ms @ 1.0
    let max_dwell_radius = 0.025 + sens * 0.032; // 2.5% .. 5.7% screen radius
    let min_approach_travel = 0.11 - sens * 0.055; // 11% .. 5.5% approach travel

    let mut i = 0_usize;
    while i < ordered.len() {
        let anchor = ordered[i];
        let mut j = i + 1;
        let mut sum_x = anchor.norm_x;
        let mut sum_y = anchor.norm_y;
        let mut cnt = 1.0_f32;
        while j < ordered.len() {
            let cx = sum_x / cnt;
            let cy = sum_y / cnt;
            let dist = (ordered[j].norm_x - cx).hypot(ordered[j].norm_y - cy);
            if dist > max_dwell_radius {
                break;
            }
            sum_x += ordered[j].norm_x;
            sum_y += ordered[j].norm_y;
            cnt += 1.0;
            j += 1;
        }
        let last_pt = ordered[j - 1];
        let dwell_span = last_pt.t_ms.saturating_sub(anchor.t_ms);
        if dwell_span >= min_dwell_ms && dwell_span <= 5_500 {
            let cx = (sum_x / cnt).clamp(0.05, 0.95);
            let cy = (sum_y / cnt).clamp(0.05, 0.95);
            // Verify cursor traveled into or out of this dwell zone (ignores completely untouched idle mouse)
            let lookback_t = anchor.t_ms.saturating_sub(900);
            let pre_idx = ordered.partition_point(|s| s.t_ms < lookback_t);
            let pre_dist = ordered
                .get(pre_idx)
                .map(|p| (p.norm_x - cx).hypot(p.norm_y - cy))
                .unwrap_or(0.0);
            let post_dist = ordered
                .get(j)
                .map(|p| (p.norm_x - cx).hypot(p.norm_y - cy))
                .unwrap_or(0.0);
            let travel = pre_dist.max(post_dist);
            if travel >= min_approach_travel {
                hotspots.push(FocusHotspot {
                    start_ms: anchor.t_ms,
                    end_ms: last_pt.t_ms.min(anchor.t_ms + 2_200),
                    x: cx,
                    y: cy,
                    weight: 1.0,
                    peak_speed: (travel / 0.45).clamp(0.2, 5.0),
                });
            }
            i = j;
        } else {
            i += 1;
        }
    }

    if hotspots.is_empty() {
        return Vec::new();
    }
    hotspots.sort_by_key(|h| h.start_ms);

    // 3. Merge temporally close hotspots into smooth Bezier pan-and-zoom segments
    let merge_gap_ms = (2050.0 - sens * 650.0).round() as u64;
    let lead_in_ms = 300_u64;
    let tail_ms = 1050_u64;
    let mut segments: Vec<StudioZoomSegment> = Vec::new();

    let mut k = 0_usize;
    while k < hotspots.len() {
        let first = hotspots[k];
        let mut cluster_end_ms = first.end_ms;
        let mut start_wx = first.x * first.weight;
        let mut start_wy = first.y * first.weight;
        let mut start_w = first.weight;
        let mut end_x = first.x;
        let mut end_y = first.y;
        let mut min_x = first.x;
        let mut max_x = first.x;
        let mut min_y = first.y;
        let mut max_y = first.y;
        let mut max_speed = first.peak_speed;

        let mut m = k + 1;
        while m < hotspots.len()
            && hotspots[m].start_ms.saturating_sub(cluster_end_ms) <= merge_gap_ms
        {
            let h = hotspots[m];
            cluster_end_ms = cluster_end_ms.max(h.end_ms);
            if m == k + 1 {
                start_wx += h.x * (h.weight * 0.35);
                start_wy += h.y * (h.weight * 0.35);
                start_w += h.weight * 0.35;
            }
            end_x = h.x;
            end_y = h.y;
            min_x = min_x.min(h.x);
            max_x = max_x.max(h.x);
            min_y = min_y.min(h.y);
            max_y = max_y.max(h.y);
            max_speed = max_speed.max(h.peak_speed);
            m += 1;
        }

        let raw_start = first.start_ms.saturating_sub(lead_in_ms);
        let clamped_start = if let Some(prev) = segments.last() {
            raw_start.max(prev.end_ms.saturating_add(140))
        } else {
            raw_start
        };
        let seg_end = cluster_end_ms.saturating_add(tail_ms).min(duration_ms);

        if seg_end > clamped_start.saturating_add(440) {
            let fx0 = (start_wx / start_w.max(0.01)).clamp(0.05, 0.95);
            let fy0 = (start_wy / start_w.max(0.01)).clamp(0.05, 0.95);
            let pan_dist = (end_x - fx0).hypot(end_y - fy0);
            let spread = (max_x - min_x).hypot(max_y - min_y);
            // Adapt zoom scale so wide pans stay comfortably framed without jarring edge clipping
            let adaptive_scale =
                (target_max_zoom / (1.0 + spread * 0.55)).clamp(1.25, target_max_zoom);
            let easing_ms = (400.0 + pan_dist * 320.0).round().clamp(360.0, 640.0) as u64;
            let blur_intensity = (0.18 + (max_speed / 4.5) * 0.58).clamp(0.15, 0.85);
            let has_pan = pan_dist >= 0.04;
            let idx = segments.len() + 1;

            segments.push(StudioZoomSegment {
                id: format!("zoom_bezier_{idx}"),
                start_ms: clamped_start,
                end_ms: seg_end,
                scale: (adaptive_scale * 100.0).round() / 100.0,
                focus_x: fx0,
                focus_y: fy0,
                end_focus_x: has_pan.then_some(end_x.clamp(0.05, 0.95)),
                end_focus_y: has_pan.then_some(end_y.clamp(0.05, 0.95)),
                auto_follow: true,
                easing_ms,
                bezier_p1_x: 0.33,
                bezier_p1_y: 0.0,
                bezier_p2_x: 0.20,
                bezier_p2_y: 1.0,
                motion_blur: (blur_intensity * 100.0).round() / 100.0,
            });
        }
        k = m;
    }

    segments.truncate(32);
    segments
}

/// Detects active speech / non-silent `[start_ms, end_ms]` keep intervals from fixed-step
/// RMS dBFS audio envelope frames (`rms_db_frames`, e.g. `-90.0..=0.0`).
///
/// - Only contiguous silent stretches (`db < threshold_db`) lasting at least `min_silence_ms`
///   are cut; shorter natural breathing pauses are preserved seamlessly.
/// - Each kept speech interval is symmetrically padded by `pad_ms` and overlapping/adjacent
///   intervals are merged cleanly.
pub fn detect_audio_silence_keep_segments(
    rms_db_frames: &[f32],
    frame_ms: u64,
    threshold_db: f32,
    min_silence_ms: u64,
    pad_ms: u64,
) -> Vec<AudioKeepRange> {
    let step_ms = frame_ms.max(1);
    if rms_db_frames.is_empty() {
        return Vec::new();
    }
    let total_ms = (rms_db_frames.len() as u64).saturating_mul(step_ms);
    let min_silent_frames = min_silence_ms.max(step_ms).div_ceil(step_ms) as usize;

    // 1. Mark each frame active (true) vs silent (false)
    let mut active_mask: Vec<bool> = rms_db_frames
        .iter()
        .map(|&db| db.is_finite() && db >= threshold_db)
        .collect();
    if !active_mask.iter().any(|&v| v) {
        return Vec::new();
    }

    // 2. Bridge short interior silent gaps (< min_silent_frames) between active speech frames
    let mut idx = 0_usize;
    while idx < active_mask.len() {
        if !active_mask[idx] {
            let run_start = idx;
            while idx < active_mask.len() && !active_mask[idx] {
                idx += 1;
            }
            let run_len = idx - run_start;
            let touches_edge = run_start == 0 || idx == active_mask.len();
            if !touches_edge && run_len < min_silent_frames {
                for slot in &mut active_mask[run_start..idx] {
                    *slot = true;
                }
            }
        } else {
            idx += 1;
        }
    }
    // Also keep leading/trailing silences if shorter than min_silent_frames so short clips aren't clipped unnecessarily
    let first_active = active_mask.iter().position(|&v| v).unwrap_or(0);
    if first_active > 0 && first_active < min_silent_frames {
        for slot in &mut active_mask[..first_active] {
            *slot = true;
        }
    }
    if let Some(last_active) = active_mask.iter().rposition(|&v| v) {
        let trailing_len = active_mask.len().saturating_sub(last_active + 1);
        if trailing_len > 0 && trailing_len < min_silent_frames {
            for slot in &mut active_mask[last_active + 1..] {
                *slot = true;
            }
        }
    }

    // 3. Extract contiguous active runs, apply symmetric `pad_ms`, and merge overlapping ranges
    let mut merged: Vec<AudioKeepRange> = Vec::new();
    let merge_bridge_ms = 60_u64;
    let mut pos = 0_usize;
    while pos < active_mask.len() {
        if !active_mask[pos] {
            pos += 1;
            continue;
        }
        let s_frame = pos;
        while pos < active_mask.len() && active_mask[pos] {
            pos += 1;
        }
        let e_frame = pos;
        let raw_start = (s_frame as u64).saturating_mul(step_ms);
        let raw_end = (e_frame as u64).saturating_mul(step_ms).min(total_ms);
        let padded_start = raw_start.saturating_sub(pad_ms);
        let padded_end = raw_end.saturating_add(pad_ms).min(total_ms);
        if padded_end <= padded_start {
            continue;
        }
        if let Some(prev) = merged.last_mut() {
            if padded_start <= prev.end_ms.saturating_add(merge_bridge_ms) {
                prev.end_ms = prev.end_ms.max(padded_end);
                continue;
            }
        }
        merged.push(AudioKeepRange {
            start_ms: padded_start,
            end_ms: padded_end,
        });
    }

    merged
}

/// Converts detected `AudioKeepRange`s into a complete non-destructive `StudioClipSegment` timeline
/// covering `0..total_duration_ms`, marking silent gaps `deleted = true` so users can visually inspect
/// or restore any auto-cut pause on the Studio timeline.
pub fn apply_keep_ranges_to_clip_segments(
    keep_ranges: &[AudioKeepRange],
    total_duration_ms: u64,
) -> Vec<StudioClipSegment> {
    let safe_total = total_duration_ms.max(100);
    if keep_ranges.is_empty() {
        return vec![StudioClipSegment {
            id: "seg_keep_1".to_string(),
            start_ms: 0,
            end_ms: safe_total,
            speed: 1.0,
            muted: false,
            deleted: false,
        }];
    }

    let mut out = Vec::new();
    let mut cursor = 0_u64;
    let mut seq = 1_usize;

    for kr in keep_ranges {
        let s = kr.start_ms.min(safe_total);
        let e = kr.end_ms.min(safe_total);
        if e <= s {
            continue;
        }
        if s > cursor.saturating_add(40) {
            out.push(StudioClipSegment {
                id: format!("seg_silence_{seq}"),
                start_ms: cursor,
                end_ms: s,
                speed: 1.0,
                muted: false,
                deleted: true,
            });
            seq += 1;
        }
        let seg_start = if s > cursor && s <= cursor.saturating_add(40) {
            cursor
        } else {
            s
        };
        if e > seg_start.saturating_add(20) {
            out.push(StudioClipSegment {
                id: format!("seg_keep_{seq}"),
                start_ms: seg_start,
                end_ms: e,
                speed: 1.0,
                muted: false,
                deleted: false,
            });
            seq += 1;
            cursor = e;
        }
    }

    if safe_total > cursor.saturating_add(40) {
        out.push(StudioClipSegment {
            id: format!("seg_silence_{seq}"),
            start_ms: cursor,
            end_ms: safe_total,
            speed: 1.0,
            muted: false,
            deleted: true,
        });
    } else if let Some(last) = out.last_mut() {
        last.end_ms = safe_total;
    }

    if !out.iter().any(|s| !s.deleted) {
        return vec![StudioClipSegment {
            id: "seg_keep_1".to_string(),
            start_ms: 0,
            end_ms: safe_total,
            speed: 1.0,
            muted: false,
            deleted: false,
        }];
    }
    out
}

#[derive(Debug, Clone)]
struct MappedSegment {
    src_start_ms: u64,
    src_end_ms: u64,
    out_start_ms: u64,
    out_end_ms: u64,
    speed: f64,
    muted: bool,
}

/// Maps between edited multi-segment output timeline (`out_ms`, skipping deleted cuts and applying
/// per-segment speed multipliers) and source recording timestamps (`src_ms`).
#[derive(Debug, Clone)]
pub struct TimelineMapper {
    segments: Vec<MappedSegment>,
    total_output_ms: u64,
}

impl TimelineMapper {
    pub fn new(raw_segments: &[StudioClipSegment], source_duration_ms: u64) -> Self {
        let mut active: Vec<StudioClipSegment> = raw_segments
            .iter()
            .filter(|s| !s.deleted && s.end_ms > s.start_ms.saturating_add(20))
            .cloned()
            .collect();
        if active.is_empty() && source_duration_ms > 0 {
            active.push(StudioClipSegment {
                id: "seg_full".to_string(),
                start_ms: 0,
                end_ms: source_duration_ms,
                speed: 1.0,
                muted: false,
                deleted: false,
            });
        }
        active.sort_by_key(|s| s.start_ms);

        let mut mapped = Vec::with_capacity(active.len());
        let mut out_cursor = 0u64;
        for seg in active {
            let s0 = seg.start_ms.min(source_duration_ms);
            let s1 = seg.end_ms.min(source_duration_ms);
            if s1 <= s0 {
                continue;
            }
            let speed = if seg.speed.is_finite() {
                f64::from(seg.speed).clamp(0.25, 8.0)
            } else {
                1.0
            };
            let src_span = (s1 - s0) as f64;
            let out_span = (src_span / speed).round().max(1.0) as u64;
            mapped.push(MappedSegment {
                src_start_ms: s0,
                src_end_ms: s1,
                out_start_ms: out_cursor,
                out_end_ms: out_cursor.saturating_add(out_span),
                speed,
                muted: seg.muted,
            });
            out_cursor = out_cursor.saturating_add(out_span);
        }

        Self {
            segments: mapped,
            total_output_ms: out_cursor,
        }
    }

    pub fn total_output_ms(&self) -> u64 {
        self.total_output_ms
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Maps an output timeline timestamp `out_ms` to `(src_ms, speed, muted)`.
    pub fn output_to_source(&self, out_ms: u64) -> Option<(u64, f64, bool)> {
        for seg in &self.segments {
            if out_ms >= seg.out_start_ms && out_ms <= seg.out_end_ms {
                let rel_out = (out_ms - seg.out_start_ms) as f64;
                let src = seg
                    .src_start_ms
                    .saturating_add((rel_out * seg.speed).round() as u64)
                    .min(seg.src_end_ms);
                return Some((src, seg.speed, seg.muted));
            }
        }
        None
    }

    /// Maps a source video timestamp `src_ms` to `(out_ms, speed, muted)`. Returns `None` if cut.
    pub fn source_to_output(&self, src_ms: u64) -> Option<(u64, f64, bool)> {
        for seg in &self.segments {
            if src_ms >= seg.src_start_ms && src_ms <= seg.src_end_ms {
                let rel_src = (src_ms - seg.src_start_ms) as f64;
                let out = seg
                    .out_start_ms
                    .saturating_add((rel_src / seg.speed).round() as u64)
                    .min(seg.out_end_ms);
                return Some((out, seg.speed, seg.muted));
            }
        }
        None
    }
}

#[inline]
fn smootherstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

/// Evaluates smoothly filtered cursor coordinates `(x, y)` in `[0..1]` at `src_ms`.
pub fn sample_smooth_cursor_pos(
    samples: &[CursorSample],
    src_ms: u64,
    smoothing: f32,
) -> Option<(f32, f32, bool)> {
    if samples.is_empty() {
        return None;
    }
    let idx = samples.partition_point(|s| s.t_ms <= src_ms);
    let window_ms = (smoothing.clamp(0.0, 1.0) * 180.0).round() as u64;
    if window_ms < 12 {
        if idx == 0 {
            let s = samples[0];
            return Some((s.x.clamp(0.0, 1.0), s.y.clamp(0.0, 1.0), s.pressed));
        }
        if idx >= samples.len() {
            let s = samples[samples.len() - 1];
            return Some((s.x.clamp(0.0, 1.0), s.y.clamp(0.0, 1.0), s.pressed));
        }
        let a = samples[idx - 1];
        let b = samples[idx];
        let span = b.t_ms.saturating_sub(a.t_ms).max(1) as f32;
        let alpha = ((src_ms.saturating_sub(a.t_ms)) as f32 / span).clamp(0.0, 1.0);
        return Some((
            (a.x + (b.x - a.x) * alpha).clamp(0.0, 1.0),
            (a.y + (b.y - a.y) * alpha).clamp(0.0, 1.0),
            a.pressed,
        ));
    }

    // Gaussian-like weighted average over `[src_ms - window_ms, src_ms + window_ms / 3]`
    let min_t = src_ms.saturating_sub(window_ms);
    let max_t = src_ms.saturating_add(window_ms / 3);
    let start_idx = samples.partition_point(|s| s.t_ms < min_t);
    let mut w_sum = 0.0f32;
    let mut x_sum = 0.0f32;
    let mut y_sum = 0.0f32;
    let mut any_pressed = false;
    let sigma = (window_ms as f32 * 0.45).max(12.0);
    for s in &samples[start_idx..] {
        if s.t_ms > max_t {
            break;
        }
        let dt = (s.t_ms as f32 - src_ms as f32) / sigma;
        let w = (-0.5 * dt * dt).exp().max(0.01);
        w_sum += w;
        x_sum += s.x.clamp(0.0, 1.0) * w;
        y_sum += s.y.clamp(0.0, 1.0) * w;
        if s.pressed && s.t_ms.abs_diff(src_ms) <= 80 {
            any_pressed = true;
        }
    }
    if w_sum > 0.0 {
        Some((
            (x_sum / w_sum).clamp(0.0, 1.0),
            (y_sum / w_sum).clamp(0.0, 1.0),
            any_pressed,
        ))
    } else {
        let fallback = samples[idx.min(samples.len() - 1)];
        Some((
            fallback.x.clamp(0.0, 1.0),
            fallback.y.clamp(0.0, 1.0),
            fallback.pressed,
        ))
    }
}

/// Evaluates Studio camera zoom & pan center `(zoom, cx, cy)` at source timestamp `src_ms`
/// using C²-smooth cubic-Bezier easing and critically-damped cursor tracking.
pub fn evaluate_camera_at_ms(project: &VideoStudioProject, src_ms: u64) -> StudioCameraState {
    for z in &project.zoom_segments {
        if src_ms < z.start_ms || src_ms > z.end_ms || z.end_ms <= z.start_ms {
            continue;
        }
        let target_zoom = z.scale.clamp(1.0, 3.5);
        let span = z.end_ms - z.start_ms;
        let ease = z.easing_ms.clamp(80, 900).clamp(1, (span / 2).max(1));

        let weight = if src_ms < z.start_ms + ease {
            let phase = (src_ms - z.start_ms) as f32 / ease as f32;
            evaluate_cubic_bezier_easing(
                phase,
                z.bezier_p1_x,
                z.bezier_p1_y,
                z.bezier_p2_x,
                z.bezier_p2_y,
            )
        } else if src_ms > z.end_ms - ease {
            let phase = (z.end_ms - src_ms) as f32 / ease as f32;
            evaluate_cubic_bezier_easing(
                phase,
                z.bezier_p1_x,
                z.bezier_p1_y,
                z.bezier_p2_x,
                z.bezier_p2_y,
            )
        } else {
            1.0
        };

        let seg_progress = ((src_ms - z.start_ms) as f32 / (span.max(1) as f32)).clamp(0.0, 1.0);
        let pan_alpha = smootherstep(seg_progress);
        let planned_fx = match z.end_focus_x {
            Some(ex) => z.focus_x + (ex - z.focus_x) * pan_alpha,
            None => z.focus_x,
        };
        let planned_fy = match z.end_focus_y {
            Some(ey) => z.focus_y + (ey - z.focus_y) * pan_alpha,
            None => z.focus_y,
        };

        let (fx, fy) = if z.auto_follow {
            sample_critically_damped_cursor(&project.telemetry.cursor_samples, src_ms, 0.85)
                .map(|(cx, cy, _, _)| (0.72 * cx + 0.28 * planned_fx, 0.72 * cy + 0.28 * planned_fy))
                .unwrap_or((planned_fx, planned_fy))
        } else {
            (planned_fx, planned_fy)
        };

        let zoom = 1.0 + (target_zoom - 1.0) * weight;
        let half_view = 0.5 / zoom;
        let cx = (0.5 + (fx - 0.5) * weight).clamp(half_view, 1.0 - half_view);
        let cy = (0.5 + (fy - 0.5) * weight).clamp(half_view, 1.0 - half_view);
        return StudioCameraState {
            zoom,
            center_x: cx,
            center_y: cy,
        };
    }
    StudioCameraState::default()
}

/// Evaluates smooth cursor display, velocity vector, directional motion-blur intensity,
/// and click ripple phase (`0..1` over 420ms) at `src_ms`.
pub fn evaluate_cursor_at_ms(
    project: &VideoStudioProject,
    src_ms: u64,
) -> Option<StudioCursorState> {
    if !project.cursor.enabled {
        return None;
    }
    let (x, y, vx, vy) = sample_critically_damped_cursor(
        &project.telemetry.cursor_samples,
        src_ms,
        project.cursor.smoothing,
    )
    .or_else(|| {
        sample_smooth_cursor_pos(
            &project.telemetry.cursor_samples,
            src_ms,
            project.cursor.smoothing,
        )
        .map(|(sx, sy, _)| (sx, sy, 0.0, 0.0))
    })?;

    let mut visible = true;
    if project.cursor.hide_when_idle && project.telemetry.cursor_samples.len() >= 2 {
        let lookback_ms = 2200u64;
        if let Some((ox, oy, _)) = sample_smooth_cursor_pos(
            &project.telemetry.cursor_samples,
            src_ms.saturating_sub(lookback_ms),
            0.2,
        ) {
            let dist = ((x - ox).powi(2) + (y - oy).powi(2)).sqrt();
            let recent_click = project
                .telemetry
                .clicks
                .iter()
                .any(|c| c.t_ms <= src_ms && src_ms - c.t_ms <= lookback_ms);
            if dist < 0.004 && !recent_click && src_ms > lookback_ms {
                visible = false;
            }
        }
    }

    let ripple_progress = if project.cursor.click_ripple {
        project
            .telemetry
            .clicks
            .iter()
            .rev()
            .find(|c| c.t_ms <= src_ms && src_ms - c.t_ms <= 420)
            .map(|c| ((src_ms - c.t_ms) as f32 / 420.0).clamp(0.0, 1.0))
    } else {
        None
    };

    let speed = vx.hypot(vy);
    let active_zoom_blur = project
        .zoom_segments
        .iter()
        .find(|z| src_ms >= z.start_ms && src_ms <= z.end_ms)
        .map(|z| z.motion_blur)
        .unwrap_or(project.cursor.motion_blur);
    let blur_cfg = project.cursor.motion_blur.max(active_zoom_blur * 0.65).clamp(0.0, 1.0);
    let motion_blur_intensity = if speed > 0.18 && blur_cfg > 0.01 {
        ((speed - 0.18) / 2.4 * blur_cfg).clamp(0.0, 0.92)
    } else {
        0.0
    };

    Some(StudioCursorState {
        x,
        y,
        visible,
        ripple_progress,
        velocity_x: vx,
        velocity_y: vy,
        motion_blur_intensity,
    })
}

/// Computes even-dimensioned export canvas layout (compatible with H.264/H.265 4:2:0 encoders).
pub fn compute_studio_canvas_layout(
    src_w: u32,
    src_h: u32,
    bg: &StudioBackgroundConfig,
    resolution: StudioExportResolution,
) -> StudioCanvasLayout {
    let sw = src_w.max(16);
    let sh = src_h.max(16);
    let (target_w, target_h) = match bg.aspect_ratio {
        StudioAspectRatio::Auto => {
            let max_long = match resolution {
                StudioExportResolution::Source => sw.max(sh).min(3840),
                StudioExportResolution::Hd720p => 1280,
                StudioExportResolution::Hd1080p => 1920,
                StudioExportResolution::Uhd4k => 3840,
            };
            let pad = if bg.kind == StudioBackgroundKind::None {
                0
            } else {
                bg.padding_px.min(180)
            };
            let raw_w = sw.saturating_add(pad * 2);
            let raw_h = sh.saturating_add(pad * 2);
            let long = raw_w.max(raw_h).max(1);
            let scale = (f64::from(max_long) / f64::from(long)).min(1.0);
            let cw = ((f64::from(raw_w) * scale).round() as u32).max(64) & !1;
            let ch = ((f64::from(raw_h) * scale).round() as u32).max(64) & !1;
            (cw, ch)
        }
        ratio => {
            let (rw, rh) = match ratio {
                StudioAspectRatio::Ratio16x9 => (16.0, 9.0),
                StudioAspectRatio::Ratio9x16 => (9.0, 16.0),
                StudioAspectRatio::Ratio4x3 => (4.0, 3.0),
                StudioAspectRatio::Ratio1x1 => (1.0, 1.0),
                StudioAspectRatio::Ratio4x5 => (4.0, 5.0),
                StudioAspectRatio::Auto => (16.0, 9.0),
            };
            let base = match resolution {
                StudioExportResolution::Hd720p => 720.0,
                StudioExportResolution::Hd1080p => 1080.0,
                StudioExportResolution::Uhd4k => 2160.0,
                StudioExportResolution::Source => f64::from(sh.clamp(720, 2160)),
            };
            let (cw, ch) = if rw >= rh {
                ((base * (rw / rh)).round() as u32, base.round() as u32)
            } else {
                (base.round() as u32, (base * (rh / rw)).round() as u32)
            };
            (cw.clamp(64, 3840) & !1, ch.clamp(64, 3840) & !1)
        }
    };

    let pad_px = if bg.kind == StudioBackgroundKind::None {
        0
    } else {
        let scale_factor = f64::from(target_w.min(target_h)) / 1080.0;
        ((f64::from(bg.padding_px.min(180)) * scale_factor).round() as u32)
            .min(target_w / 4)
            .min(target_h / 4)
    };
    let chrome_h = if bg.show_window_chrome && bg.kind != StudioBackgroundKind::None {
        ((f64::from(target_h) * 0.032).round() as u32).clamp(20, 44)
    } else {
        0
    };

    let avail_w = target_w.saturating_sub(pad_px * 2).max(16);
    let avail_h = target_h
        .saturating_sub(pad_px * 2)
        .saturating_sub(chrome_h)
        .max(16);

    let fit_scale =
        (f64::from(avail_w) / f64::from(sw)).min(f64::from(avail_h) / f64::from(sh));
    let video_w = ((f64::from(sw) * fit_scale).round() as u32).clamp(16, avail_w);
    let video_h = ((f64::from(sh) * fit_scale).round() as u32).clamp(16, avail_h);
    let card_w = video_w;
    let card_h = video_h + chrome_h;
    let card_x = (target_w.saturating_sub(card_w)) / 2;
    let card_y = (target_h.saturating_sub(card_h)) / 2;

    let corner_radius = if bg.kind == StudioBackgroundKind::None {
        0
    } else {
        let scale_factor = f64::from(target_w.min(target_h)) / 1080.0;
        ((f64::from(bg.corner_radius_px.min(48)) * scale_factor).round() as u32)
            .min(card_w / 4)
            .min(card_h / 4)
    };

    StudioCanvasLayout {
        canvas_width: target_w,
        canvas_height: target_h,
        card_x,
        card_y,
        card_width: card_w,
        card_height: card_h,
        chrome_height: chrome_h,
        video_x: card_x,
        video_y: card_y + chrome_h,
        video_width: video_w,
        video_height: video_h,
        corner_radius,
    }
}

pub fn parse_hex_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    fallback
}

struct DecodedStamp {
    start_ms: u64,
    end_ms: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// High-speed reusable RGBA frame compositor for Studio Video Export (MP4 & GIF).
/// Precomputes the static gradient/solid background, soft drop shadow, macOS window chrome header,
/// and rounded-corner alpha mask once so per-frame export runs at near-realtime speed.
pub struct StudioFrameCompositor {
    project: VideoStudioProject,
    layout: StudioCanvasLayout,
    base_canvas: Vec<u8>,
    corner_alpha_lut: Vec<u8>,
    stamps: Vec<DecodedStamp>,
}

impl StudioFrameCompositor {
    pub fn new(
        project: VideoStudioProject,
        resolution: StudioExportResolution,
        overlay_stamps: &[StudioOverlayStamp],
    ) -> Self {
        let layout = compute_studio_canvas_layout(
            project.source_width,
            project.source_height,
            &project.background,
            resolution,
        );
        let cw = layout.canvas_width as usize;
        let ch = layout.canvas_height as usize;
        let mut base_canvas = vec![0u8; cw * ch * 4];

        // 1. Render static background (gradient / solid / black)
        let c1 = parse_hex_rgb(&project.background.color_start, [30, 58, 138]);
        let c2 = parse_hex_rgb(&project.background.color_end, [14, 165, 233]);
        let rad = f64::from(project.background.angle_deg).to_radians();
        let dir_x = rad.cos() as f32;
        let dir_y = rad.sin() as f32;
        let inv_w = 1.0 / (cw.max(1) as f32);
        let inv_h = 1.0 / (ch.max(1) as f32);

        for y in 0..ch {
            let ny = (y as f32) * inv_h - 0.5;
            for x in 0..cw {
                let nx = (x as f32) * inv_w - 0.5;
                let off = (y * cw + x) * 4;
                match project.background.kind {
                    StudioBackgroundKind::None => {
                        base_canvas[off] = 15;
                        base_canvas[off + 1] = 23;
                        base_canvas[off + 2] = 42;
                        base_canvas[off + 3] = 255;
                    }
                    StudioBackgroundKind::Solid => {
                        base_canvas[off] = c1[0];
                        base_canvas[off + 1] = c1[1];
                        base_canvas[off + 2] = c1[2];
                        base_canvas[off + 3] = 255;
                    }
                    StudioBackgroundKind::Gradient => {
                        let t = ((nx * dir_x + ny * dir_y) + 0.5).clamp(0.0, 1.0);
                        let inv_t = 1.0 - t;
                        base_canvas[off] = (f32::from(c1[0]) * inv_t + f32::from(c2[0]) * t) as u8;
                        base_canvas[off + 1] =
                            (f32::from(c1[1]) * inv_t + f32::from(c2[1]) * t) as u8;
                        base_canvas[off + 2] =
                            (f32::from(c1[2]) * inv_t + f32::from(c2[2]) * t) as u8;
                        base_canvas[off + 3] = 255;
                    }
                }
            }
        }

        // 2. Render soft drop shadow behind rounded card
        let shadow = project.background.shadow_strength.clamp(0.0, 1.0);
        if shadow > 0.01 && project.background.kind != StudioBackgroundKind::None {
            let spread = ((layout.canvas_height.min(layout.canvas_width) as f32 * 0.04) as i32)
                .clamp(12, 48);
            let y_shift = (spread / 3).max(4);
            let x0 = layout.card_x as i32;
            let y0 = layout.card_y as i32 + y_shift;
            let x1 = x0 + layout.card_width as i32;
            let y1 = y0 + layout.card_height as i32;
            let sy0 = (y0 - spread).max(0) as usize;
            let sy1 = (y1 + spread).min(ch as i32) as usize;
            let sx0 = (x0 - spread).max(0) as usize;
            let sx1 = (x1 + spread).min(cw as i32) as usize;
            let spread_f = spread as f32;

            for y in sy0..sy1 {
                let dy = if (y as i32) < y0 {
                    (y0 - y as i32) as f32
                } else if (y as i32) >= y1 {
                    (y as i32 - y1 + 1) as f32
                } else {
                    0.0
                };
                for x in sx0..sx1 {
                    let dx = if (x as i32) < x0 {
                        (x0 - x as i32) as f32
                    } else if (x as i32) >= x1 {
                        (x as i32 - x1 + 1) as f32
                    } else {
                        0.0
                    };
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist >= spread_f {
                        continue;
                    }
                    let falloff = (1.0 - dist / spread_f).powi(2);
                    let a = (shadow * 0.62 * falloff).clamp(0.0, 0.85);
                    let keep = 1.0 - a;
                    let off = (y * cw + x) * 4;
                    base_canvas[off] = (f32::from(base_canvas[off]) * keep) as u8;
                    base_canvas[off + 1] = (f32::from(base_canvas[off + 1]) * keep) as u8;
                    base_canvas[off + 2] = (f32::from(base_canvas[off + 2]) * keep) as u8;
                }
            }
        }

        // 3. Build rounded-corner alpha LUT for the card (card_width * card_height)
        let card_w = layout.card_width as usize;
        let card_h = layout.card_height as usize;
        let r = layout.corner_radius as f32;
        let mut corner_alpha_lut = vec![255u8; card_w * card_h];
        if r > 0.5 {
            for ly in 0..card_h {
                let near_top = (ly as f32) < r;
                let near_bot = (card_h - 1 - ly) as f32 <= r;
                if !near_top && !near_bot {
                    continue;
                }
                let cy = if near_top { r } else { card_h as f32 - r };
                let dy = ly as f32 + 0.5 - cy;
                for lx in 0..card_w {
                    let near_left = (lx as f32) < r;
                    let near_right = (card_w - 1 - lx) as f32 <= r;
                    if !near_left && !near_right {
                        continue;
                    }
                    let cx = if near_left { r } else { card_w as f32 - r };
                    let dx = lx as f32 + 0.5 - cx;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (r - dist + 0.5).clamp(0.0, 1.0);
                    corner_alpha_lut[ly * card_w + lx] = (cov * 255.0).round() as u8;
                }
            }
        }

        // 4. Pre-bake optional macOS window chrome header bar onto base_canvas
        if layout.chrome_height > 0 {
            let chrome_h = layout.chrome_height as usize;
            for ly in 0..chrome_h {
                let cy = layout.card_y as usize + ly;
                for lx in 0..card_w {
                    let a = corner_alpha_lut[ly * card_w + lx];
                    if a == 0 {
                        continue;
                    }
                    let cx = layout.card_x as usize + lx;
                    blend_pixel(&mut base_canvas, cw, cx, cy, [30, 41, 59], a);
                }
            }
            let dot_r = ((chrome_h as f32) * 0.21).clamp(4.0, 7.0);
            let dot_y = layout.card_y as f32 + (chrome_h as f32) * 0.5;
            let dot_start_x = layout.card_x as f32 + dot_r * 2.8;
            let dot_step = dot_r * 3.1;
            let dot_colors = [[239, 68, 68], [245, 158, 11], [34, 197, 94]];
            for (i, col) in dot_colors.iter().enumerate() {
                draw_filled_circle(
                    &mut base_canvas,
                    cw,
                    ch,
                    dot_start_x + dot_step * (i as f32),
                    dot_y,
                    dot_r,
                    *col,
                    255,
                );
            }
        }

        // 5. Decode any pre-rendered transparent PNG overlay stamps (captions / text boxes)
        let mut stamps = Vec::new();
        for st in overlay_stamps {
            if st.png_base64.trim().is_empty() || st.end_ms <= st.start_ms {
                continue;
            }
            let raw_b64 = st
                .png_base64
                .split_once(',')
                .map(|(_, rhs)| rhs)
                .unwrap_or(st.png_base64.as_str());
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(raw_b64.trim()) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    if w > 0 && h > 0 {
                        stamps.push(DecodedStamp {
                            start_ms: st.start_ms,
                            end_ms: st.end_ms,
                            x: st.x,
                            y: st.y,
                            width: w,
                            height: h,
                            rgba: rgba.into_raw(),
                        });
                    }
                }
            }
        }

        Self {
            project,
            layout,
            base_canvas,
            corner_alpha_lut,
            stamps,
        }
    }

    pub fn layout(&self) -> StudioCanvasLayout {
        self.layout
    }

    pub fn output_width(&self) -> u32 {
        self.layout.canvas_width
    }

    pub fn output_height(&self) -> u32 {
        self.layout.canvas_height
    }

    /// Composites a single source video frame into `out_rgba` (`canvas_width * canvas_height * 4`).
    pub fn composite_frame_rgba(
        &self,
        src_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        src_ms: u64,
        out_rgba: &mut [u8],
    ) {
        let cw = self.layout.canvas_width as usize;
        let ch = self.layout.canvas_height as usize;
        let expected = cw * ch * 4;
        if out_rgba.len() < expected || src_w == 0 || src_h == 0 {
            return;
        }
        out_rgba[..expected].copy_from_slice(&self.base_canvas);

        let cam = evaluate_camera_at_ms(&self.project, src_ms);
        let view_w = 1.0 / cam.zoom.max(1.0);
        let view_h = 1.0 / cam.zoom.max(1.0);
        let crop_x0 = (cam.center_x - view_w * 0.5).clamp(0.0, 1.0 - view_w);
        let crop_y0 = (cam.center_y - view_h * 0.5).clamp(0.0, 1.0 - view_h);

        let sw_f = (src_w.saturating_sub(1)) as f32;
        let sh_f = (src_h.saturating_sub(1)) as f32;
        let src_stride = (src_w as usize) * 4;

        let vw = self.layout.video_width as usize;
        let vh = self.layout.video_height as usize;
        let vx0 = self.layout.video_x as usize;
        let vy0 = self.layout.video_y as usize;
        let card_w = self.layout.card_width as usize;
        let chrome_h = self.layout.chrome_height as usize;

        // Precompute X lookup table for bilinear sampling of the zoomed viewport
        let mut x_lut: Vec<(usize, usize, u32)> = Vec::with_capacity(vw);
        let denom_x = (vw.saturating_sub(1)).max(1) as f32;
        for dx in 0..vw {
            let u = crop_x0 + (dx as f32 / denom_x) * view_w;
            let fx = (u * sw_f).clamp(0.0, sw_f);
            let x0 = (fx.floor() as usize).min(src_w as usize - 1);
            let x1 = (x0 + 1).min(src_w as usize - 1);
            let frac = ((fx - x0 as f32) * 256.0).round().clamp(0.0, 256.0) as u32;
            x_lut.push((x0 * 4, x1 * 4, frac));
        }

        let denom_y = (vh.saturating_sub(1)).max(1) as f32;
        for dy in 0..vh {
            let v = crop_y0 + (dy as f32 / denom_y) * view_h;
            let fy = (v * sh_f).clamp(0.0, sh_f);
            let y0 = (fy.floor() as usize).min(src_h as usize - 1);
            let y1 = (y0 + 1).min(src_h as usize - 1);
            let wy = ((fy - y0 as f32) * 256.0).round().clamp(0.0, 256.0) as u32;
            let inv_wy = 256 - wy;

            let row0 = &src_rgba[y0 * src_stride..(y0 + 1) * src_stride];
            let row1 = &src_rgba[y1 * src_stride..(y1 + 1) * src_stride];
            let card_row_off = (chrome_h + dy) * card_w;
            let dst_row_off = (vy0 + dy) * cw + vx0;

            for (dx, &(x0o, x1o, wx)) in x_lut.iter().enumerate() {
                let mask_a = self.corner_alpha_lut[card_row_off + dx];
                if mask_a == 0 {
                    continue;
                }
                let inv_wx = 256 - wx;
                let w00 = inv_wx * inv_wy;
                let w10 = wx * inv_wy;
                let w01 = inv_wx * wy;
                let w11 = wx * wy;

                let r = ((u32::from(row0[x0o]) * w00
                    + u32::from(row0[x1o]) * w10
                    + u32::from(row1[x0o]) * w01
                    + u32::from(row1[x1o]) * w11
                    + 32_768)
                    >> 16) as u8;
                let g = ((u32::from(row0[x0o + 1]) * w00
                    + u32::from(row0[x1o + 1]) * w10
                    + u32::from(row1[x0o + 1]) * w01
                    + u32::from(row1[x1o + 1]) * w11
                    + 32_768)
                    >> 16) as u8;
                let b = ((u32::from(row0[x0o + 2]) * w00
                    + u32::from(row0[x1o + 2]) * w10
                    + u32::from(row1[x0o + 2]) * w01
                    + u32::from(row1[x1o + 2]) * w11
                    + 32_768)
                    >> 16) as u8;

                let out_off = (dst_row_off + dx) * 4;
                if mask_a == 255 {
                    out_rgba[out_off] = r;
                    out_rgba[out_off + 1] = g;
                    out_rgba[out_off + 2] = b;
                    out_rgba[out_off + 3] = 255;
                } else {
                    let a = u32::from(mask_a);
                    let inv_a = 255 - a;
                    out_rgba[out_off] =
                        ((u32::from(r) * a + u32::from(out_rgba[out_off]) * inv_a) / 255) as u8;
                    out_rgba[out_off + 1] = ((u32::from(g) * a
                        + u32::from(out_rgba[out_off + 1]) * inv_a)
                        / 255) as u8;
                    out_rgba[out_off + 2] = ((u32::from(b) * a
                        + u32::from(out_rgba[out_off + 2]) * inv_a)
                        / 255) as u8;
                    out_rgba[out_off + 3] = 255;
                }
            }
        }

        let map_norm_to_canvas = |nx: f32, ny: f32| -> (f32, f32) {
            let ux = (nx - crop_x0) / view_w;
            let uy = (ny - crop_y0) / view_h;
            (vx0 as f32 + ux * vw as f32, vy0 as f32 + uy * vh as f32)
        };

        // Draw active timed annotations (arrows, rects, ellipses, highlights, pixelate blur, step badges)
        for ann in &self.project.annotations {
            if src_ms < ann.start_ms || src_ms > ann.end_ms {
                continue;
            }
            let (ax1, ay1) = map_norm_to_canvas(ann.x, ann.y);
            let (ax2, ay2) = map_norm_to_canvas(ann.x2, ann.y2);
            let col = parse_hex_rgb(&ann.color, [239, 68, 68]);
            let sw_px = (ann.stroke_width * (vw as f32 / 1280.0).max(0.75)).clamp(2.0, 24.0);
            match ann.kind {
                StudioAnnotationKind::Blur => {
                    pixelate_rect_in_bounds(
                        out_rgba,
                        cw,
                        ch,
                        ax1.min(ax2).max(vx0 as f32) as usize,
                        ay1.min(ay2).max(vy0 as f32) as usize,
                        ax1.max(ax2).min((vx0 + vw) as f32) as usize,
                        ay1.max(ay2).min((vy0 + vh) as f32) as usize,
                        (vw / 90).max(8),
                    );
                }
                StudioAnnotationKind::Highlight => {
                    fill_rect_alpha(
                        out_rgba,
                        cw,
                        ch,
                        ax1.min(ax2).max(vx0 as f32) as usize,
                        ay1.min(ay2).max(vy0 as f32) as usize,
                        ax1.max(ax2).min((vx0 + vw) as f32) as usize,
                        ay1.max(ay2).min((vy0 + vh) as f32) as usize,
                        col,
                        88,
                    );
                }
                StudioAnnotationKind::Rect => {
                    let rx0 = ax1.min(ax2);
                    let ry0 = ay1.min(ay2);
                    let rx1 = ax1.max(ax2);
                    let ry1 = ay1.max(ay2);
                    draw_thick_line(out_rgba, cw, ch, rx0, ry0, rx1, ry0, sw_px, col, 240);
                    draw_thick_line(out_rgba, cw, ch, rx1, ry0, rx1, ry1, sw_px, col, 240);
                    draw_thick_line(out_rgba, cw, ch, rx1, ry1, rx0, ry1, sw_px, col, 240);
                    draw_thick_line(out_rgba, cw, ch, rx0, ry1, rx0, ry0, sw_px, col, 240);
                }
                StudioAnnotationKind::Ellipse => {
                    draw_ellipse_ring(
                        out_rgba,
                        cw,
                        ch,
                        (ax1 + ax2) * 0.5,
                        (ay1 + ay2) * 0.5,
                        ((ax2 - ax1).abs() * 0.5).max(6.0),
                        ((ay2 - ay1).abs() * 0.5).max(6.0),
                        sw_px,
                        col,
                        240,
                    );
                }
                StudioAnnotationKind::Arrow => {
                    draw_arrow(out_rgba, cw, ch, ax1, ay1, ax2, ay2, sw_px, col, 245);
                }
                StudioAnnotationKind::StepBadge => {
                    let rad = (18.0 * (vw as f32 / 1280.0).max(0.75)).clamp(12.0, 32.0);
                    draw_filled_circle(out_rgba, cw, ch, ax1, ay1, rad + 2.5, [255, 255, 255], 245);
                    draw_filled_circle(out_rgba, cw, ch, ax1, ay1, rad, col, 255);
                }
                StudioAnnotationKind::Text => {
                    // Crisp CJK/Unicode text is composited via pre-rendered overlay stamps below
                }
            }
        }

        // Draw smooth cursor overlay + click ripple rings
        if let Some(cur) = evaluate_cursor_at_ms(&self.project, src_ms) {
            if cur.visible {
                let (cx, cy) = map_norm_to_canvas(cur.x, cur.y);
                let in_video = cx >= vx0 as f32 - 4.0
                    && cx <= (vx0 + vw) as f32 + 4.0
                    && cy >= vy0 as f32 - 4.0
                    && cy <= (vy0 + vh) as f32 + 4.0;
                if in_video {
                    let base_scale =
                        self.project.cursor.scale.clamp(0.8, 3.0) * (vw as f32 / 1280.0).max(0.7);
                    // Directional velocity motion-blur ghost trail behind rapid cursor sweeps
                    if cur.motion_blur_intensity > 0.04 {
                        let speed = cur.velocity_x.hypot(cur.velocity_y).max(1e-3);
                        let dir_x = (cur.velocity_x / speed) * (vw as f32 * 0.022) * cur.motion_blur_intensity;
                        let dir_y = (cur.velocity_y / speed) * (vh as f32 * 0.022) * cur.motion_blur_intensity;
                        for tap in (1..=4).rev() {
                            let frac = tap as f32 / 4.0;
                            let gx = cx - dir_x * frac;
                            let gy = cy - dir_y * frac;
                            let ghost_alpha =
                                ((1.0 - frac * 0.72) * cur.motion_blur_intensity * 95.0).round() as u8;
                            draw_filled_circle(
                                out_rgba,
                                cw,
                                ch,
                                gx + 4.0 * base_scale,
                                gy + 8.0 * base_scale,
                                5.5 * base_scale * (1.0 - frac * 0.25),
                                [226, 232, 240],
                                ghost_alpha,
                            );
                        }
                    }
                    if let Some(rp) = cur.ripple_progress {
                        let rip_col = parse_hex_rgb(&self.project.cursor.ripple_color, [56, 189, 248]);
                        let radius = (8.0 + 30.0 * smootherstep(rp)) * base_scale;
                        let alpha = ((1.0 - rp) * 215.0).round().clamp(0.0, 255.0) as u8;
                        draw_ring(out_rgba, cw, ch, cx, cy, radius, 3.2 * base_scale, rip_col, alpha);
                    }
                    match self.project.cursor.style {
                        StudioCursorStyle::Ring => {
                            let rip_col =
                                parse_hex_rgb(&self.project.cursor.ripple_color, [56, 189, 248]);
                            draw_ring(
                                out_rgba,
                                cw,
                                ch,
                                cx,
                                cy,
                                13.0 * base_scale,
                                2.8 * base_scale,
                                rip_col,
                                235,
                            );
                            draw_filled_circle(
                                out_rgba,
                                cw,
                                ch,
                                cx,
                                cy,
                                3.2 * base_scale,
                                [255, 255, 255],
                                245,
                            );
                        }
                        StudioCursorStyle::Spotlight => {
                            draw_filled_circle(
                                out_rgba,
                                cw,
                                ch,
                                cx,
                                cy,
                                24.0 * base_scale,
                                [250, 204, 21],
                                72,
                            );
                            draw_vector_cursor_arrow(out_rgba, cw, ch, cx, cy, base_scale);
                        }
                        StudioCursorStyle::Arrow => {
                            draw_vector_cursor_arrow(out_rgba, cw, ch, cx, cy, base_scale);
                        }
                    }
                }
            }
        }

        // Alpha-blend active pre-rendered overlay stamps (captions / CJK text boxes)
        for st in &self.stamps {
            if src_ms < st.start_ms || src_ms > st.end_ms {
                continue;
            }
            blit_rgba_alpha(
                out_rgba,
                cw,
                ch,
                &st.rgba,
                st.width as usize,
                st.height as usize,
                st.x,
                st.y,
            );
        }

        // Render active Keystroke & Shortcut HUD bitmap pills directly into exported video frames
        if self.project.keystroke_hud.enabled {
            let ks_events = if !self.project.keystrokes.is_empty() {
                self.project.keystrokes.as_slice()
            } else {
                self.project.telemetry.keystrokes.as_slice()
            };
            render_keystroke_hud_pills_rgba(
                out_rgba,
                cw,
                ch,
                ks_events,
                &self.project.keystroke_hud,
                src_ms,
            );
        }
    }
}

/// Draws a rounded translucent pill rectangle with anti-aliased corner coverage and subtle border.
#[allow(clippy::too_many_arguments)]
fn draw_rounded_pill_box(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    radius: f32,
    fill_rgb: [u8; 3],
    fill_alpha: u8,
    border_rgb: [u8; 3],
    border_alpha: u8,
) {
    let rad = radius.min((w as f32) * 0.5).min((h as f32) * 0.5);
    let half_w = (w as f32) * 0.5;
    let half_h = (h as f32) * 0.5;
    let cx = (x0 as f32) + half_w;
    let cy = (y0 as f32) + half_h;
    let inner_hx = (half_w - rad).max(0.0);
    let inner_hy = (half_h - rad).max(0.0);

    let min_x = x0.max(0) as usize;
    let min_y = y0.max(0) as usize;
    let max_x = (x0 + w as i32).min(cw as i32).max(0) as usize;
    let max_y = (y0 + h as i32).min(ch as i32).max(0) as usize;

    for py in min_y..max_y {
        let dy = ((py as f32) + 0.5 - cy).abs() - inner_hy;
        for px in min_x..max_x {
            let dx = ((px as f32) + 0.5 - cx).abs() - inner_hx;
            let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            if dist > 0.75 {
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.01 {
                continue;
            }
            let is_border = dist > -1.6;
            if is_border && border_alpha > 0 {
                let ba = (f32::from(border_alpha) * cov).round() as u8;
                blend_pixel(buf, cw, px, py, border_rgb, ba);
            } else {
                let fa = (f32::from(fill_alpha) * cov).round() as u8;
                blend_pixel(buf, cw, px, py, fill_rgb, fa);
            }
        }
    }
}

fn keystroke_glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '⌘' => [0x0A, 0x1F, 0x0A, 0x0A, 0x1F, 0x0A, 0x00],
        '⇧' => [0x04, 0x0E, 0x1F, 0x04, 0x04, 0x04, 0x0E],
        '⌥' => [0x18, 0x04, 0x02, 0x01, 0x1F, 0x00, 0x00],
        '⌃' => [0x04, 0x0A, 0x11, 0x00, 0x00, 0x00, 0x00],
        '↑' => [0x04, 0x0E, 0x15, 0x04, 0x04, 0x04, 0x04],
        '↓' => [0x04, 0x04, 0x04, 0x04, 0x15, 0x0E, 0x04],
        '←' => [0x00, 0x04, 0x08, 0x1F, 0x08, 0x04, 0x00],
        '→' => [0x00, 0x04, 0x02, 0x1F, 0x02, 0x04, 0x00],
        _ => match ch.to_ascii_uppercase() {
            ' ' => [0, 0, 0, 0, 0, 0, 0],
            '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
            '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
            '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
            '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
            '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
            '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
            '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
            '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
            '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
            '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
            'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
            'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
            'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
            'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
            'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
            'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
            'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
            'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
            'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
            'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
            'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
            'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
            'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
            'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
            'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
            'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
            'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
            'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
            'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
            'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
            'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
            'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
            '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
            '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
            '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
            '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
            ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
            '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
            ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
            _ => [0x0E, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_keystroke_bitmap_text(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    start_x: i32,
    start_y: i32,
    pixel_scale: usize,
    text: &str,
    rgb: [u8; 3],
    alpha: u8,
) {
    let mut cx = start_x;
    let step = (6 * pixel_scale) as i32;
    for ch_val in text.chars() {
        let glyph = keystroke_glyph_5x7(ch_val);
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col in 0..5usize {
                if ((bits >> (4 - col)) & 1) == 0 {
                    continue;
                }
                let bx = cx + (col * pixel_scale) as i32;
                let by = start_y + (row_idx * pixel_scale) as i32;
                for sy in 0..pixel_scale {
                    let py = by + sy as i32;
                    if py < 0 || py >= ch as i32 {
                        continue;
                    }
                    for sx in 0..pixel_scale {
                        let px = bx + sx as i32;
                        if px < 0 || px >= cw as i32 {
                            continue;
                        }
                        blend_pixel(buf, cw, px as usize, py as usize, rgb, alpha);
                    }
                }
            }
        }
        cx += step;
    }
}

/// Renders active Keystroke & Shortcut HUD pills onto an RGBA8888 output video frame.
pub fn render_keystroke_hud_pills_rgba(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    events: &[RecordedKeystrokeEvent],
    config: &KeystrokeHudConfig,
    src_ms: u64,
) {
    let active = active_keystrokes_at_ms(events, config, src_ms);
    if active.is_empty() || cw < 64 || ch < 64 {
        return;
    }
    let scale_f = config.scale.clamp(0.7, 1.8) * ((ch as f32) / 720.0).clamp(0.6, 2.4);
    let px_scale = (scale_f * 2.2).round().clamp(1.0, 6.0) as usize;
    let pad_x = (14.0 * scale_f).round().max(8.0) as usize;
    let pad_y = (9.0 * scale_f).round().max(5.0) as usize;
    let gap_x = (10.0 * scale_f).round().max(6.0) as usize;
    let pill_h = 7 * px_scale + pad_y * 2;
    let radius = (pill_h as f32) * 0.42;

    let (fill_rgb, fill_a, border_rgb, border_a, text_rgb) = match config.theme {
        KeystrokeHudTheme::GlassDark => ([15, 23, 42], 216u8, [148, 163, 184], 125u8, [248, 250, 252]),
        KeystrokeHudTheme::FrostLight => ([248, 250, 252], 228u8, [148, 163, 184], 150u8, [15, 23, 42]),
        KeystrokeHudTheme::NeonAccent => ([12, 20, 44], 225u8, [56, 189, 248], 215u8, [125, 211, 252]),
        KeystrokeHudTheme::MinimalMono => ([17, 24, 39], 192u8, [100, 116, 139], 100u8, [226, 232, 240]),
    };

    let mut pill_widths: Vec<usize> = Vec::with_capacity(active.len());
    let mut total_w = 0usize;
    for (idx, (ev, _)) in active.iter().enumerate() {
        let char_cnt = ev.label.chars().count().clamp(1, 32);
        let text_w = char_cnt * (6 * px_scale) - px_scale;
        let pw = text_w + pad_x * 2;
        pill_widths.push(pw);
        total_w += pw;
        if idx > 0 {
            total_w += gap_x;
        }
    }

    let margin = ((ch as f32) * 0.055).round().clamp(14.0, 72.0) as i32;
    let start_y = match config.position {
        KeystrokeHudPosition::TopCenter => margin,
        KeystrokeHudPosition::BottomCenter
        | KeystrokeHudPosition::BottomLeft
        | KeystrokeHudPosition::BottomRight => (ch as i32 - pill_h as i32 - margin).max(8),
    };
    let mut cur_x = match config.position {
        KeystrokeHudPosition::BottomLeft => margin,
        KeystrokeHudPosition::BottomRight => (cw as i32 - total_w as i32 - margin).max(8),
        KeystrokeHudPosition::BottomCenter | KeystrokeHudPosition::TopCenter => {
            ((cw as i32 - total_w as i32) / 2).max(8)
        }
    };

    for ((ev, alpha), pw) in active.iter().zip(pill_widths.iter().copied()) {
        let eff_fill_a = (f32::from(fill_a) * *alpha).round().clamp(0.0, 255.0) as u8;
        let eff_border_a = (f32::from(border_a) * *alpha).round().clamp(0.0, 255.0) as u8;
        let eff_text_a = (255.0 * *alpha).round().clamp(0.0, 255.0) as u8;
        let shadow_a = (75.0 * *alpha).round().clamp(0.0, 255.0) as u8;

        // Soft drop shadow offset
        draw_rounded_pill_box(
            buf,
            cw,
            ch,
            cur_x,
            start_y + 3,
            pw,
            pill_h,
            radius,
            [2, 6, 23],
            shadow_a,
            [2, 6, 23],
            0,
        );
        draw_rounded_pill_box(
            buf,
            cw,
            ch,
            cur_x,
            start_y,
            pw,
            pill_h,
            radius,
            fill_rgb,
            eff_fill_a,
            border_rgb,
            eff_border_a,
        );
        draw_keystroke_bitmap_text(
            buf,
            cw,
            ch,
            cur_x + pad_x as i32,
            start_y + pad_y as i32,
            px_scale,
            &ev.label,
            text_rgb,
            eff_text_a,
        );
        cur_x += (pw + gap_x) as i32;
    }
}

#[inline]
fn blend_pixel(buf: &mut [u8], width: usize, x: usize, y: usize, rgb: [u8; 3], alpha: u8) {
    if alpha == 0 {
        return;
    }
    let off = (y * width + x) * 4;
    if off + 3 >= buf.len() {
        return;
    }
    if alpha == 255 {
        buf[off] = rgb[0];
        buf[off + 1] = rgb[1];
        buf[off + 2] = rgb[2];
        buf[off + 3] = 255;
        return;
    }
    let a = u32::from(alpha);
    let inv = 255 - a;
    buf[off] = ((u32::from(rgb[0]) * a + u32::from(buf[off]) * inv) / 255) as u8;
    buf[off + 1] = ((u32::from(rgb[1]) * a + u32::from(buf[off + 1]) * inv) / 255) as u8;
    buf[off + 2] = ((u32::from(rgb[2]) * a + u32::from(buf[off + 2]) * inv) / 255) as u8;
    buf[off + 3] = 255;
}

#[allow(clippy::too_many_arguments)]
fn draw_filled_circle(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    rgb: [u8; 3],
    alpha: u8,
) {
    let x0 = (cx - radius - 1.0).floor().max(0.0) as usize;
    let y0 = (cy - radius - 1.0).floor().max(0.0) as usize;
    let x1 = (cx + radius + 1.0).ceil().min(cw as f32) as usize;
    let y1 = (cy + radius + 1.0).ceil().min(ch as f32) as usize;
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius - dist + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (f32::from(alpha) * cov).round() as u8;
                blend_pixel(buf, cw, x, y, rgb, a);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ring(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    rgb: [u8; 3],
    alpha: u8,
) {
    let half = (thickness * 0.5).max(1.0);
    let outer = radius + half + 1.0;
    let x0 = (cx - outer).floor().max(0.0) as usize;
    let y0 = (cy - outer).floor().max(0.0) as usize;
    let x1 = (cx + outer).ceil().min(cw as f32) as usize;
    let y1 = (cy + outer).ceil().min(ch as f32) as usize;
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            let edge = (half - (dist - radius).abs() + 0.5).clamp(0.0, 1.0);
            if edge > 0.0 {
                blend_pixel(buf, cw, x, y, rgb, (f32::from(alpha) * edge).round() as u8);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ellipse_ring(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    thickness: f32,
    rgb: [u8; 3],
    alpha: u8,
) {
    let steps = ((rx + ry) * 3.0).clamp(48.0, 360.0) as usize;
    let mut prev_x = cx + rx;
    let mut prev_y = cy;
    for i in 1..=steps {
        let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let nx = cx + rx * ang.cos();
        let ny = cy + ry * ang.sin();
        draw_thick_line(buf, cw, ch, prev_x, prev_y, nx, ny, thickness, rgb, alpha);
        prev_x = nx;
        prev_y = ny;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_thick_line(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    thickness: f32,
    rgb: [u8; 3],
    alpha: u8,
) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len2 = dx * dx + dy * dy;
    let r = (thickness * 0.5).max(1.0);
    let min_x = (x1.min(x2) - r - 1.0).floor().max(0.0) as usize;
    let max_x = (x1.max(x2) + r + 1.0).ceil().min(cw as f32) as usize;
    let min_y = (y1.min(y2) - r - 1.0).floor().max(0.0) as usize;
    let max_y = (y1.max(y2) + r + 1.0).ceil().min(ch as f32) as usize;
    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let t = if len2 > 1e-4 {
                (((px - x1) * dx + (py - y1) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let proj_x = x1 + t * dx;
            let proj_y = y1 + t * dy;
            let dist = ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt();
            let cov = (r - dist + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(buf, cw, x, y, rgb, (f32::from(alpha) * cov).round() as u8);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arrow(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    thickness: f32,
    rgb: [u8; 3],
    alpha: u8,
) {
    draw_thick_line(buf, cw, ch, x1, y1, x2, y2, thickness, rgb, alpha);
    let ang = (y2 - y1).atan2(x2 - x1);
    let head_len = (thickness * 4.2).clamp(12.0, 36.0);
    let spread = 0.52f32;
    let lx = x2 - head_len * (ang - spread).cos();
    let ly = y2 - head_len * (ang - spread).sin();
    let rx = x2 - head_len * (ang + spread).cos();
    let ry = y2 - head_len * (ang + spread).sin();
    draw_thick_line(buf, cw, ch, x2, y2, lx, ly, thickness, rgb, alpha);
    draw_thick_line(buf, cw, ch, x2, y2, rx, ry, thickness, rgb, alpha);
}

#[allow(clippy::too_many_arguments)]
fn fill_rect_alpha(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    rgb: [u8; 3],
    alpha: u8,
) {
    let sx1 = x1.min(cw);
    let sy1 = y1.min(ch);
    for y in y0.min(sy1)..sy1 {
        for x in x0.min(sx1)..sx1 {
            blend_pixel(buf, cw, x, y, rgb, alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pixelate_rect_in_bounds(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    block: usize,
) {
    let sx1 = x1.min(cw);
    let sy1 = y1.min(ch);
    let step = block.max(4);
    let mut by = y0.min(sy1);
    while by < sy1 {
        let by_end = (by + step).min(sy1);
        let mut bx = x0.min(sx1);
        while bx < sx1 {
            let bx_end = (bx + step).min(sx1);
            let mut r_sum = 0u64;
            let mut g_sum = 0u64;
            let mut b_sum = 0u64;
            let mut cnt = 0u64;
            for y in by..by_end {
                for x in bx..bx_end {
                    let off = (y * cw + x) * 4;
                    r_sum += u64::from(buf[off]);
                    g_sum += u64::from(buf[off + 1]);
                    b_sum += u64::from(buf[off + 2]);
                    cnt += 1;
                }
            }
            if let (Some(r), Some(g), Some(b)) = (
                r_sum.checked_div(cnt),
                g_sum.checked_div(cnt),
                b_sum.checked_div(cnt),
            ) {
                let rgb = [r as u8, g as u8, b as u8];
                for y in by..by_end {
                    for x in bx..bx_end {
                        let off = (y * cw + x) * 4;
                        buf[off] = rgb[0];
                        buf[off + 1] = rgb[1];
                        buf[off + 2] = rgb[2];
                    }
                }
            }
            bx = bx_end;
        }
        by = by_end;
    }
}

/// Renders a crisp Studio-style vector pointer cursor with soft drop shadow & white border.
fn draw_vector_cursor_arrow(buf: &mut [u8], cw: usize, ch: usize, tip_x: f32, tip_y: f32, scale: f32) {
    let poly: [(f32, f32); 7] = [
        (0.0, 0.0),
        (0.0, 18.5),
        (4.6, 14.3),
        (7.8, 21.0),
        (10.6, 19.7),
        (7.4, 13.0),
        (13.2, 13.0),
    ];
    let pts: Vec<(f32, f32)> = poly
        .iter()
        .map(|(px, py)| (tip_x + px * scale, tip_y + py * scale))
        .collect();
    let min_x = (tip_x - 3.0 * scale).floor().max(0.0) as usize;
    let max_x = (tip_x + 17.0 * scale).ceil().min(cw as f32) as usize;
    let min_y = (tip_y - 3.0 * scale).floor().max(0.0) as usize;
    let max_y = (tip_y + 24.0 * scale).ceil().min(ch as f32) as usize;

    // White halo outline first
    for (i, &a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        draw_thick_line(buf, cw, ch, a.0, a.1, b.0, b.1, (2.4 * scale).max(2.0), [255, 255, 255], 245);
    }

    // Crisp dark interior fill via point-in-polygon
    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            if point_in_polygon(px, py, &pts) {
                blend_pixel(buf, cw, x, y, [15, 23, 42], 255);
            }
        }
    }
}

fn point_in_polygon(x: f32, y: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len().saturating_sub(1);
    for (i, &(xi, yi)) in poly.iter().enumerate() {
        let (xj, yj) = poly[j];
        let intersect = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-6) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba_alpha(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    src: &[u8],
    src_w: usize,
    src_h: usize,
    ox: i32,
    oy: i32,
) {
    for sy in 0..src_h {
        let dy = oy + sy as i32;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        let dy_u = dy as usize;
        for sx in 0..src_w {
            let dx = ox + sx as i32;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let so = (sy * src_w + sx) * 4;
            let a = src[so + 3];
            if a == 0 {
                continue;
            }
            blend_pixel(dst, dst_w, dx as usize, dy_u, [src[so], src[so + 1], src[so + 2]], a);
        }
    }
}

/// Lightweight 2nd-order IIR biquad filter for zero-dependency Voice EQ audio enhancement.
#[derive(Debug, Clone, Copy)]
struct BiquadFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1_l: f64,
    z2_l: f64,
    z1_r: f64,
    z2_r: f64,
}

impl BiquadFilter {
    fn highpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * (f0 / fs);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: (-(1.0 + cos_w0)) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    fn peaking(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (f0 / fs);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    #[inline]
    fn process_stereo(&mut self, l: f64, r: f64) -> (f64, f64) {
        let out_l = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * out_l + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * out_l;

        let out_r = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * out_r + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * out_r;
        (out_l, out_r)
    }
}

/// Zero-dependency stereo PCM16 audio processor providing Voice EQ presets, gain, mute, and
/// soft-knee broadcast limiting for Studio video export.
pub struct StudioAudioProcessor {
    muted: bool,
    gain: f64,
    normalize: bool,
    filters: Vec<BiquadFilter>,
}

impl StudioAudioProcessor {
    pub fn new(config: &StudioAudioConfig, sample_rate_hz: u32) -> Self {
        let fs = f64::from(sample_rate_hz.max(8_000));
        let filters = match config.voice_eq {
            StudioVoiceEqPreset::Natural => Vec::new(),
            StudioVoiceEqPreset::ClearVoice => vec![
                BiquadFilter::highpass(fs, 90.0, 0.707),
                BiquadFilter::peaking(fs, 3200.0, 1.1, 4.0),
                BiquadFilter::peaking(fs, 260.0, 1.2, -2.0),
            ],
            StudioVoiceEqPreset::WarmBroadcast => vec![
                BiquadFilter::highpass(fs, 75.0, 0.707),
                BiquadFilter::peaking(fs, 160.0, 0.9, 3.2),
                BiquadFilter::peaking(fs, 3500.0, 1.0, 2.5),
            ],
            StudioVoiceEqPreset::Bright => vec![
                BiquadFilter::highpass(fs, 100.0, 0.707),
                BiquadFilter::peaking(fs, 5200.0, 0.9, 4.5),
            ],
        };
        Self {
            muted: config.muted,
            gain: f64::from(config.gain).clamp(0.0, 2.5),
            normalize: config.normalize,
            filters,
        }
    }

    pub fn process_pcm16_stereo_bytes(&mut self, pcm_bytes: &mut [u8], segment_muted: bool) {
        if self.muted || segment_muted || self.gain <= 0.001 {
            pcm_bytes.fill(0);
            return;
        }
        let usable = pcm_bytes.len() - (pcm_bytes.len() % 4);
        if usable == 0 {
            return;
        }
        let eff_gain = if self.normalize {
            (self.gain * 1.25).min(2.8)
        } else {
            self.gain
        };
        for frame in pcm_bytes[..usable].as_chunks_mut::<4>().0 {
            let mut l = f64::from(i16::from_le_bytes([frame[0], frame[1]])) / 32768.0;
            let mut r = f64::from(i16::from_le_bytes([frame[2], frame[3]])) / 32768.0;
            for f in &mut self.filters {
                let (nl, nr) = f.process_stereo(l, r);
                l = nl;
                r = nr;
            }
            l *= eff_gain;
            r *= eff_gain;
            // Soft broadcast limiter prevents digital harsh clipping when gain > 1.0
            if l.abs() > 0.92 {
                l = l.signum() * (0.92 + 0.08 * ((l.abs() - 0.92) / 0.08).tanh());
            }
            if r.abs() > 0.92 {
                r = r.signum() * (0.92 + 0.08 * ((r.abs() - 0.92) / 0.08).tanh());
            }
            let li = (l.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let ri = (r.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            frame[0..2].copy_from_slice(&li.to_le_bytes());
            frame[2..4].copy_from_slice(&ri.to_le_bytes());
        }
    }
}

/// Parses standard `.srt` or `.vtt` subtitle text into timed `StudioCaptionCue` entries.
pub fn parse_srt_captions(input: &str) -> Vec<StudioCaptionCue> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("WEBVTT"))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let timing = lines[arrow_idx];
        let Some((lhs, rhs)) = timing.split_once("-->") else {
            continue;
        };
        let Some(start_ms) = parse_caption_timestamp_ms(lhs.trim()) else {
            continue;
        };
        let rhs_token = rhs.split_whitespace().next().unwrap_or("");
        let Some(end_ms) = parse_caption_timestamp_ms(rhs_token) else {
            continue;
        };
        if end_ms <= start_ms {
            continue;
        }
        let text = lines[arrow_idx + 1..].join("\n").trim().to_string();
        if text.is_empty() {
            continue;
        }
        let idx = cues.len() + 1;
        cues.push(StudioCaptionCue {
            id: format!("cap_{idx}"),
            start_ms,
            end_ms,
            text,
        });
    }
    cues
}

fn parse_caption_timestamp_ms(tok: &str) -> Option<u64> {
    let clean = tok.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    let (h, m, sec_part) = match parts.as_slice() {
        [m, s] => (0u64, m.parse::<u64>().ok()?, *s),
        [h, m, s] => (h.parse::<u64>().ok()?, m.parse::<u64>().ok()?, *s),
        _ => return None,
    };
    let (s, ms) = if let Some((s_str, ms_str)) = sec_part.split_once('.') {
        let sec = s_str.parse::<u64>().ok()?;
        let mut padded = ms_str.chars().take(3).collect::<String>();
        while padded.len() < 3 {
            padded.push('0');
        }
        (sec, padded.parse::<u64>().ok()?)
    } else {
        (sec_part.parse::<u64>().ok()?, 0u64)
    };
    Some(h * 3_600_000 + m * 60_000 + s * 1_000 + ms)
}

fn format_srt_timestamp(ms: u64) -> String {
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1_000;
    let rem = ms % 1_000;
    format!("{h:02}:{m:02}:{s:02},{rem:03}")
}

/// Exports timed `StudioCaptionCue` entries to standard UTF-8 `.srt` subtitle format.
pub fn export_srt_captions(cues: &[StudioCaptionCue]) -> String {
    let mut sorted: Vec<&StudioCaptionCue> = cues
        .iter()
        .filter(|c| c.end_ms > c.start_ms && !c.text.trim().is_empty())
        .collect();
    sorted.sort_by_key(|c| c.start_ms);

    let mut out = String::new();
    for (idx, cue) in sorted.into_iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            format_srt_timestamp(cue.start_ms),
            format_srt_timestamp(cue.end_ms),
            cue.text.trim()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_zoom_clusters_nearby_clicks_and_separates_distant_clusters() {
        let telemetry = RecordingTelemetrySidecar {
            version: 1,
            video_width: 1920,
            video_height: 1080,
            duration_ms: 12_000,
            fps: 30,
            cursor_samples: vec![],
            clicks: vec![
                ClickEvent {
                    t_ms: 1_000,
                    x: 0.20,
                    y: 0.30,
                    button: "left".to_string(),
                },
                ClickEvent {
                    t_ms: 2_100,
                    x: 0.40,
                    y: 0.50,
                    button: "left".to_string(),
                },
                ClickEvent {
                    t_ms: 8_000,
                    x: 0.80,
                    y: 0.70,
                    button: "left".to_string(),
                },
            ],
            markers: vec![],
            keystrokes: vec![],
        };
        let zooms = generate_auto_zoom_segments(&telemetry, 12_000, 2.0);
        assert_eq!(zooms.len(), 2);
        assert_eq!(zooms[0].start_ms, 740);
        assert_eq!(zooms[0].end_ms, 3_250);
        assert!((zooms[0].focus_x - 0.30).abs() < 0.01);
        assert_eq!(zooms[1].start_ms, 7_740);
        assert_eq!(zooms[1].end_ms, 9_150);
    }

    #[test]
    fn timeline_mapper_skips_deleted_cuts_and_scales_segment_speeds() {
        let segments = vec![
            StudioClipSegment {
                id: "s1".to_string(),
                start_ms: 0,
                end_ms: 2_000,
                speed: 1.0,
                muted: false,
                deleted: false,
            },
            StudioClipSegment {
                id: "s2".to_string(),
                start_ms: 2_000,
                end_ms: 4_000,
                speed: 1.0,
                muted: false,
                deleted: true,
            },
            StudioClipSegment {
                id: "s3".to_string(),
                start_ms: 4_000,
                end_ms: 8_000,
                speed: 2.0,
                muted: true,
                deleted: false,
            },
        ];
        let mapper = TimelineMapper::new(&segments, 8_000);
        assert_eq!(mapper.total_output_ms(), 4_000);
        assert_eq!(mapper.source_to_output(3_000), None);
        assert_eq!(mapper.source_to_output(6_000), Some((3_000, 2.0, true)));
        assert_eq!(mapper.output_to_source(3_000), Some((6_000, 2.0, true)));
    }

    #[test]
    fn compositor_renders_zoomed_rounded_frame_annotations_and_cursor_without_panicking() {
        let telemetry = RecordingTelemetrySidecar {
            version: 1,
            video_width: 64,
            video_height: 36,
            duration_ms: 4_000,
            fps: 30,
            cursor_samples: vec![
                CursorSample {
                    t_ms: 0,
                    x: 0.25,
                    y: 0.25,
                    pressed: false,
                },
                CursorSample {
                    t_ms: 1_000,
                    x: 0.60,
                    y: 0.55,
                    pressed: true,
                },
            ],
            clicks: vec![ClickEvent {
                t_ms: 1_000,
                x: 0.60,
                y: 0.55,
                button: "left".to_string(),
            }],
            markers: vec![],
            keystrokes: vec![],
        };
        let mut project = build_default_studio_project(
            "demo.mp4".to_string(),
            64,
            36,
            4_000,
            telemetry,
            true,
        );
        project.background.show_window_chrome = true;
        project.annotations.push(StudioAnnotation {
            id: "a1".to_string(),
            kind: StudioAnnotationKind::Arrow,
            start_ms: 0,
            end_ms: 4_000,
            x: 0.2,
            y: 0.2,
            x2: 0.7,
            y2: 0.7,
            color: "#EF4444".to_string(),
            stroke_width: 3.0,
            text: String::new(),
            step_number: 1,
        });
        project.annotations.push(StudioAnnotation {
            id: "a2".to_string(),
            kind: StudioAnnotationKind::Blur,
            start_ms: 0,
            end_ms: 4_000,
            x: 0.1,
            y: 0.6,
            x2: 0.4,
            y2: 0.9,
            color: "#000000".to_string(),
            stroke_width: 2.0,
            text: String::new(),
            step_number: 0,
        });

        let comp = StudioFrameCompositor::new(project, StudioExportResolution::Hd720p, &[]);
        assert!(comp.output_width().is_multiple_of(2));
        assert!(comp.output_height().is_multiple_of(2));

        let src = vec![200u8; 64 * 36 * 4];
        let mut out = vec![0u8; (comp.output_width() * comp.output_height() * 4) as usize];
        comp.composite_frame_rgba(&src, 64, 36, 1_100, &mut out);
        // Background corner has opaque alpha and non-zero gradient color
        assert_eq!(out[3], 255);
        assert!(out[0] > 0 || out[1] > 0 || out[2] > 0);
    }

    #[test]
    fn voice_eq_audio_processor_mutes_and_limits_cleanly() {
        let mut proc = StudioAudioProcessor::new(
            &StudioAudioConfig {
                muted: false,
                gain: 2.0,
                voice_eq: StudioVoiceEqPreset::ClearVoice,
                normalize: true,
            },
            48_000,
        );
        let mut pcm = Vec::with_capacity(400);
        for i in 0..100u32 {
            let val = if i.is_multiple_of(2) { 24_000i16 } else { -24_000i16 };
            pcm.extend_from_slice(&val.to_le_bytes());
            pcm.extend_from_slice(&val.to_le_bytes());
        }
        proc.process_pcm16_stereo_bytes(&mut pcm, false);
        assert!(pcm.iter().any(|&b| b != 0));

        proc.process_pcm16_stereo_bytes(&mut pcm, true);
        assert!(pcm.iter().all(|&b| b == 0));
    }

    #[test]
    fn srt_captions_roundtrip_parses_srt_and_vtt() {
        let sample = "WEBVTT\n\n00:00:01.250 --> 00:00:03.500\n你好，瞬贴演播室\n\n00:00:04,000 --> 00:00:06,200\n自动缩放演示";
        let cues = parse_srt_captions(sample);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start_ms, 1_250);
        assert_eq!(cues[0].end_ms, 3_500);
        assert_eq!(cues[0].text, "你好，瞬贴演播室");
        let exported = export_srt_captions(&cues);
        assert!(exported.contains("00:00:01,250 --> 00:00:03,500"));
        assert!(exported.contains("00:00:04,000 --> 00:00:06,200"));
        assert_eq!(parse_srt_captions(&exported).len(), 2);
    }

    #[test]
    fn cursor_bezier_auto_zoom_clusters_clicks_and_active_dwells_with_smooth_motion_blur() {
        let mut samples = Vec::new();
        // 0..400ms: rapid sweep from top-left (0.1, 0.1) to button A (0.30, 0.28), then click at 450ms & 900ms
        for step in 0..=10 {
            let t = step * 40;
            let f = step as f32 / 10.0;
            samples.push(CursorTrackPoint {
                t_ms: t,
                norm_x: 0.10 + 0.20 * f,
                norm_y: 0.10 + 0.18 * f,
                clicked: false,
            });
        }
        samples.push(CursorTrackPoint {
            t_ms: 450,
            norm_x: 0.30,
            norm_y: 0.28,
            clicked: true,
        });
        samples.push(CursorTrackPoint {
            t_ms: 900,
            norm_x: 0.34,
            norm_y: 0.30,
            clicked: true,
        });

        // 4200..4500ms: sweep to inspector panel (0.78, 0.66) and dwell without clicking until 5600ms
        samples.push(CursorTrackPoint {
            t_ms: 4_100,
            norm_x: 0.35,
            norm_y: 0.31,
            clicked: false,
        });
        for step in 0..=24 {
            samples.push(CursorTrackPoint {
                t_ms: 4_400 + step * 50,
                norm_x: 0.78 + ((step % 3) as f32) * 0.004,
                norm_y: 0.66 + ((step % 2) as f32) * 0.004,
                clicked: false,
            });
        }

        let zooms = generate_cursor_bezier_auto_zooms(&samples, 8_000, 2.2, 0.7);
        assert_eq!(zooms.len(), 2, "expected 1 click cluster + 1 active dwell cluster");
        assert!(zooms[0].end_ms < zooms[1].start_ms, "segments must not overlap");
        assert!(zooms[0].scale >= 1.5 && zooms[0].scale <= 2.2);
        assert!((zooms[0].focus_x - 0.31).abs() < 0.06);
        assert!((zooms[1].focus_x - 0.78).abs() < 0.05);
        assert!(zooms[0].motion_blur >= 0.15 && zooms[0].motion_blur <= 0.85);

        // Verify C² cubic-Bezier easing boundary conditions and monotonicity
        assert_eq!(evaluate_cubic_bezier_easing(0.0, 0.33, 0.0, 0.20, 1.0), 0.0);
        assert_eq!(evaluate_cubic_bezier_easing(1.0, 0.33, 0.0, 0.20, 1.0), 1.0);
        let mut prev_val = 0.0;
        for step in 1..=20 {
            let v = evaluate_cubic_bezier_easing(step as f32 / 20.0, 0.33, 0.0, 0.20, 1.0);
            assert!(v >= prev_val, "Bezier easing must be monotonically non-decreasing");
            prev_val = v;
        }
    }

    #[test]
    fn audio_silence_detector_preserves_short_breaths_and_cuts_long_silences_with_padding() {
        // 50ms per frame, 200 frames = 10,000ms total
        // Speech 1: 1000..2500ms (with a short 150ms breath gap at 1700..1850ms < 500ms min_silence)
        // Long silence: 2500..6000ms (3500ms >= 500ms -> MUST BE CUT!)
        // Speech 2: 6000..8200ms
        // Trailing silence: 8200..10000ms (1800ms >= 500ms -> MUST BE CUT!)
        let mut db_frames = vec![-58.0_f32; 200];
        for (i, slot) in db_frames.iter_mut().enumerate() {
            let t = (i as u64) * 50;
            let in_speech_1 = (1_000..2_500).contains(&t) && !(1_700..1_850).contains(&t);
            let in_speech_2 = (6_000..8_200).contains(&t);
            if in_speech_1 || in_speech_2 {
                *slot = -16.0;
            }
        }

        let keep = detect_audio_silence_keep_segments(&db_frames, 50, -38.0, 500, 150);
        assert_eq!(keep.len(), 2, "short breath must be bridged; long silence must split");
        assert_eq!(keep[0], AudioKeepRange { start_ms: 850, end_ms: 2_650 });
        assert_eq!(keep[1], AudioKeepRange { start_ms: 5_850, end_ms: 8_350 });

        let segs = apply_keep_ranges_to_clip_segments(&keep, 10_000);
        let active_segs: Vec<&StudioClipSegment> = segs.iter().filter(|s| !s.deleted).collect();
        let deleted_segs: Vec<&StudioClipSegment> = segs.iter().filter(|s| s.deleted).collect();
        assert_eq!(active_segs.len(), 2);
        assert_eq!(deleted_segs.len(), 3); // leading + middle + trailing silences marked deleted
        let mapper = TimelineMapper::new(&segs, 10_000);
        assert_eq!(mapper.total_output_ms(), (2_650 - 850) + (8_350 - 5_850));
    }

    #[test]
    fn keystroke_hud_privacy_filter_and_frame_bitmap_rendering() {
        // Privacy default suppresses plain single-character typing (passwords never leak)
        assert_eq!(format_recorded_keystroke(100, &[], "p", false, false), None);
        assert_eq!(
            format_recorded_keystroke(100, &["Shift".to_string()], "A", false, false),
            None
        );
        // Modifier combos and nav/fn keys pass privacy default
        let combo = format_recorded_keystroke(
            500,
            &["Ctrl".to_string(), "Shift".to_string()],
            "p",
            false,
            false,
        )
        .expect("shortcut combo");
        assert_eq!(combo.label, "Ctrl + Shift + P");
        assert!(combo.is_shortcut);

        let mac_combo = format_recorded_keystroke(800, &["Meta".to_string()], "s", false, true)
            .expect("mac shortcut");
        assert_eq!(mac_combo.label, "⌘ + S");
        assert!(mac_combo.is_shortcut);

        let enter_ev =
            format_recorded_keystroke(950, &[], "Enter", false, false).expect("action key");
        assert_eq!(enter_ev.label, "Enter");
        assert!(enter_ev.is_shortcut);

        // Plain typing allowed only when user explicitly enables show_all_keys
        let plain_allowed =
            format_recorded_keystroke(1100, &[], "k", true, false).expect("all keys");
        assert_eq!(plain_allowed.label, "K");
        assert!(!plain_allowed.is_shortcut);

        // Bitmap pill rendering modifies canvas pixels in bottom-center HUD region
        let cfg = KeystrokeHudConfig {
            enabled: true,
            show_all_keys: false,
            position: KeystrokeHudPosition::BottomCenter,
            theme: KeystrokeHudTheme::NeonAccent,
            hold_duration_ms: 1500,
            scale: 1.0,
            max_visible_pills: 3,
        };
        let (w, h) = (640usize, 360usize);
        let mut frame = vec![0u8; w * h * 4];
        for px in frame.chunks_mut(4) {
            px.copy_from_slice(&[20, 20, 20, 255]);
        }
        render_keystroke_hud_pills_rgba(&mut frame, w, h, &[combo, mac_combo], &cfg, 1000);
        let changed = frame
            .chunks(4)
            .filter(|px| px[0] != 20 || px[1] != 20 || px[2] != 20)
            .count();
        assert!(changed > 300, "expected rendered keystroke pill pixels, got {changed}");
    }
}
