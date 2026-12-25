use crate::pdf_export::PdfPageSizeMode;
use crate::split_screen::SplitDockConfig;
use crate::video_studio::{CameraBubbleConfig, RecordingTargetKind, RecordingWorkflowMode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const APP_DISPLAY_NAME: &str = "瞬贴 PinShot";
pub const APP_IDENTIFIER: &str = "cn.fwpt.pinshot.desktop";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEVELOPER_LEGAL_ENTITY: &str = "fwpt.cn";
pub const DEVELOPER_ENTITY_ICP: &str = "陕ICP备2026025219号";
pub const SUPPORT_EMAIL: &str = "admin@fwpt.cn";
pub const LANDING_PAGE_URL: &str = "https://fwpt.cn/pinshot.html";
pub const PRIVACY_POLICY_URL: &str = "https://fwpt.cn/pinshot-privacy.html";
pub const PRIVACY_POLICY_VERSION: &str = "2.2.0";
pub const DEFAULT_LICENSE_SERVER_URL: &str = "https://fwpt.cn/pinshot-api";
pub const DEFAULT_FWPT_AUTH_ISSUER: &str = "https://fwpt.cn/auth";
pub const DEFAULT_FWPT_CLIENT_ID: &str = "pinshot-desktop";

pub const DEFAULT_LIFETIME_PRICE_LABEL: &str = "¥30";
pub const DEFAULT_YEARLY_PRICE_LABEL: &str = "¥11 / 年";
pub const AUTO_UPGRADE_LIFETIME_YEARS: u32 = 3;
pub const TRIAL_DURATION_DAYS: u32 = 7;
pub const TRIAL_DURATION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const DEFAULT_FREE_PIN_LIMIT: u32 = 5;
pub const DEFAULT_MAX_SCROLL_HEIGHT_PX: u32 = 16000;
pub const DEFAULT_PIN_GROUP_ID: &str = "default";
pub const FILENAME_TEMPLATE_DEFAULT: &str = "PinShot_{type}_{yyyyMMdd}_{HHmmss}";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RectArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayTargetInfo {
    pub display_id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f64,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSnapRect {
    pub window_id: u32,
    pub title: String,
    pub app_name: String,
    pub rect: RectArea,
    pub z_order: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartSnapCandidate {
    pub rect: RectArea,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelColorSample {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
    pub hex: String,
    pub rgb_text: String,
    pub hsl_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSwatchItem {
    pub id: String,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    #[default]
    Standard,
    WindowPick,
    Ocr,
    OcrSilent,
    Scroll,
    GifRegion,
    RecordFullscreen,
    RecordRegion,
    QrScan,
    Eyedropper,
    ReAnnotate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecordingMode {
    #[default]
    Fullscreen,
    Region,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorCopyFormat {
    #[default]
    Hex,
    HexNoHash,
    Rgb,
    Hsl,
    Tailwind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AspectRatioPreset {
    #[default]
    #[serde(rename = "free")]
    Free,
    #[serde(rename = "16:9")]
    Ratio16x9,
    #[serde(rename = "4:3")]
    Ratio4x3,
    #[serde(rename = "1:1")]
    Ratio1x1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationTool {
    #[default]
    Select,
    Rect,
    Ellipse,
    Arrow,
    Line,
    Pen,
    Highlight,
    StepNumber,
    Text,
    Mosaic,
    Blur,
    Spotlight,
    Ruler,
    Loupe,
    Eraser,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSessionData {
    pub session_id: String,
    pub frame_id: String,
    pub display_id: u32,
    #[serde(default)]
    pub display_origin_x: i32,
    #[serde(default)]
    pub display_origin_y: i32,
    pub screen_width_px: u32,
    pub screen_height_px: u32,
    pub scale_factor: f64,
    pub mode: CaptureMode,
    pub window_rects: Vec<WindowSnapRect>,
    pub smart_snap_rects: Vec<SmartSnapCandidate>,
    pub created_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_pin_id: Option<String>,
    #[serde(default)]
    pub available_displays: Vec<DisplayTargetInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinGroupInfo {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub created_at: u64,
}

pub fn default_pin_groups() -> Vec<PinGroupInfo> {
    vec![PinGroupInfo {
        id: DEFAULT_PIN_GROUP_ID.to_string(),
        name: "默认分组".to_string(),
        visible: true,
        created_at: 0,
    }]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinWindowMeta {
    pub pin_id: String,
    pub window_label: String,
    pub frame_id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub scale: f64,
    pub opacity: f64,
    pub collapsed: bool,
    pub topmost: bool,
    pub created_at: u64,
    pub group_id: String,
    pub click_through: bool,
    pub rotation_deg: i32,
    pub flip_horizontal: bool,
    #[serde(default)]
    pub flip_vertical: bool,
    pub grayscale: bool,
    #[serde(default)]
    pub thumbnail_mode: bool,
    #[serde(default)]
    pub locked: bool,
    pub is_text_card: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageExportFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl ImageExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

/// Output format options for the dedicated Photo Editor Studio (covers all common raster + PDF).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhotoExportFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
    Bmp,
    Tiff,
    Ico,
    Pdf,
}

impl PhotoExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Pdf => "pdf",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Bmp => "image/bmp",
            Self::Tiff => "image/tiff",
            Self::Ico => "image/x-icon",
            Self::Pdf => "application/pdf",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "bmp" | "dib" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "ico" => Some(Self::Ico),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoExifMetadata {
    pub has_exif: bool,
    pub camera_make: String,
    pub camera_model: String,
    pub lens_model: String,
    pub date_taken: String,
    pub exposure_time: String,
    pub f_number: String,
    pub iso: Option<u32>,
    pub focal_length: String,
    pub focal_length_35mm: String,
    pub exposure_bias: String,
    pub flash: String,
    pub white_balance: String,
    pub metering_mode: String,
    pub color_space: String,
    pub software: String,
    pub dpi_x: Option<u32>,
    pub dpi_y: Option<u32>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoSiblingEntry {
    pub path: String,
    pub file_name: String,
    pub format_label: String,
    pub file_size_bytes: u64,
    pub modified_at_ms: u64,
    pub thumb_token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhotoDocumentKind {
    #[default]
    Image,
    Pdf,
    Ofd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfDocumentSummary {
    pub page_count: u32,
    pub pdf_version: String,
    pub title: String,
    pub author: String,
    pub creator: String,
    pub embedded_image_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfdTextRun {
    pub x_mm: f32,
    pub y_mm: f32,
    pub size_mm: f32,
    pub color: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfdVectorLine {
    pub x1_mm: f32,
    pub y1_mm: f32,
    pub x2_mm: f32,
    pub y2_mm: f32,
    pub line_width_mm: f32,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfdImagePlacement {
    pub x_mm: f32,
    pub y_mm: f32,
    pub w_mm: f32,
    pub h_mm: f32,
    pub data_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfdPageData {
    pub page_index: u32,
    pub width_mm: f32,
    pub height_mm: f32,
    pub texts: Vec<OfdTextRun>,
    pub lines: Vec<OfdVectorLine>,
    pub images: Vec<OfdImagePlacement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfdDocumentData {
    pub title: String,
    pub creator: String,
    pub page_count: u32,
    pub pages: Vec<OfdPageData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoDuplicateItem {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
    pub thumb_token: String,
    pub recommended_keep: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoDuplicateGroup {
    pub group_id: String,
    pub exact_match: bool,
    pub similarity_pct: u8,
    pub items: Vec<PhotoDuplicateItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoDuplicateScanResult {
    pub scanned_count: u32,
    pub duplicate_groups: Vec<PhotoDuplicateGroup>,
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoEditorSession {
    pub session_id: String,
    pub frame_id: String,
    pub source_path: Option<String>,
    pub file_name: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub file_size_bytes: u64,
    pub exif_orientation: u8,
    pub can_overwrite_original: bool,
    pub svg_data_url: Option<String>,
    pub siblings: Vec<PhotoSiblingEntry>,
    pub current_sibling_index: i32,
    pub opened_at: u64,
    pub is_animated: bool,
    pub frame_count: u32,
    pub frame_delays_ms: Vec<u32>,
    pub raw_media_token: Option<String>,
    pub exif: PhotoExifMetadata,
    pub created_at_ms: u64,
    pub modified_at_ms: u64,
    pub folder_path: Option<String>,
    pub document_kind: PhotoDocumentKind,
    pub multi_page_count: u32,
    pub pdf_summary: Option<PdfDocumentSummary>,
    pub ofd_document: Option<OfdDocumentData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhotoBatchMode {
    #[default]
    ConvertResize,
    StitchVertical,
    StitchHorizontal,
    CollageGrid,
    MergePdf,
    MakeGif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhotoBatchResizeMode {
    #[default]
    Original,
    Percent,
    FitLongEdge,
    Exact,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoBatchRequest {
    pub source_paths: Vec<String>,
    pub target_dir: String,
    pub mode: PhotoBatchMode,
    pub format: PhotoExportFormat,
    pub quality: u8,
    pub resize_mode: PhotoBatchResizeMode,
    pub resize_percent: u32,
    pub resize_width: u32,
    pub resize_height: u32,
    pub rename_enabled: bool,
    pub rename_prefix: String,
    pub rename_start_index: u32,
    pub rename_pad_digits: u32,
    pub stitch_gap_px: u32,
    pub pdf_page_size: PdfPageSizeMode,
    pub target_max_kb: u32,
    pub watermark_text: String,
    pub watermark_position: String,
    pub watermark_opacity: u8,
    pub collage_template: String,
    pub collage_bg_color: String,
    pub collage_corner_radius: u32,
    pub gif_fps: u32,
    pub gif_max_width: u32,
    #[serde(default)]
    pub crop_aspect_ratio: String,
    #[serde(default)]
    pub logo_watermark_path: String,
    #[serde(default)]
    pub logo_watermark_position: String,
    #[serde(default)]
    pub logo_watermark_scale_pct: u32,
    #[serde(default)]
    pub logo_watermark_opacity: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoBatchItemResult {
    pub source_path: String,
    pub output_path: String,
    pub success: bool,
    pub error: String,
    pub output_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoBatchResult {
    pub target_dir: String,
    pub total: u32,
    pub succeeded: u32,
    pub failed: u32,
    pub total_output_bytes: u64,
    pub combined_output_path: Option<String>,
    pub items: Vec<PhotoBatchItemResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodecPreset {
    #[default]
    H264Mp4,
    H265Mp4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VideoQualityPreset {
    #[serde(rename = "720p")]
    Compact720p,
    #[default]
    #[serde(rename = "1080p")]
    Hd1080p,
    #[serde(rename = "2k")]
    Uhd2k,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VideoTranscodeProfile {
    #[default]
    Compact720pH264,
    Hevc1080pH265,
    Balanced1080pH264,
    #[serde(rename = "target_5mb_h264")]
    Target5MbH264,
    #[serde(rename = "target_10mb_h264")]
    Target10MbH264,
    FfmpegWebmVp9,
    FfmpegAudioMp3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordingConfig {
    pub is_region: bool,
    pub region: RectArea,
    pub video_width: u32,
    pub video_height: u32,
    pub frame_rate: u32,
    pub video_bitrate: u32,
    pub record_system_audio: bool,
    pub record_microphone: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone_device_id: Option<String>,
    pub show_recording_border: bool,
    #[serde(default = "default_true")]
    pub exclude_self_from_recording: bool,
    pub display_id: u32,
    pub codec_preset: VideoCodecPreset,
    pub quality_preset: VideoQualityPreset,
    pub countdown_seconds: u32,
    #[serde(default)]
    pub workflow_mode: RecordingWorkflowMode,
    #[serde(default)]
    pub target_kind: RecordingTargetKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_window_id: Option<u32>,
    #[serde(default)]
    pub target_window_title: String,
    #[serde(default = "default_true")]
    pub auto_zoom_enabled: bool,
    #[serde(default)]
    pub hide_os_cursor_for_studio: bool,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            is_region: false,
            region: RectArea::default(),
            video_width: 1920,
            video_height: 1080,
            frame_rate: 30,
            video_bitrate: 8_000_000,
            record_system_audio: true,
            record_microphone: false,
            microphone_device_id: None,
            show_recording_border: true,
            exclude_self_from_recording: true,
            display_id: 0,
            codec_preset: VideoCodecPreset::H264Mp4,
            quality_preset: VideoQualityPreset::Hd1080p,
            countdown_seconds: 0,
            workflow_mode: RecordingWorkflowMode::Studio,
            target_kind: RecordingTargetKind::Display,
            target_window_id: None,
            target_window_title: String::new(),
            auto_zoom_enabled: true,
            hide_os_cursor_for_studio: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioInputDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioLevelPayload {
    pub mic_level: f32,
    pub system_level: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LastCaptureRegion {
    pub display_id: u32,
    pub region: RectArea,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolStylePreset {
    pub color: String,
    pub stroke_width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
}

impl Default for ToolStylePreset {
    fn default() -> Self {
        Self {
            color: "#EF4444".to_string(),
            stroke_width: 3.0,
            background_color: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub notes: String,
    pub checked_at: u64,
    #[serde(default)]
    pub asset_url: String,
    #[serde(default)]
    pub asset_name: String,
    #[serde(default)]
    pub asset_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecordingStatus {
    #[default]
    Idle,
    Countdown,
    Preparing,
    Recording,
    Paused,
    Stopping,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordingState {
    pub status: RecordingStatus,
    pub elapsed_sec: u64,
    pub countdown_sec: u32,
    pub config: RecordingConfig,
    pub output_file_path: String,
    pub error_message: String,
    pub started_at: u64,
    #[serde(default)]
    pub marker_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoExportSession {
    pub video_path: String,
    pub cover_path: String,
    pub cover_frame_id: String,
    pub media_id: String,
    pub has_audio: bool,
    pub codec_preset: VideoCodecPreset,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub file_size_bytes: u64,
    pub created_at: u64,
    pub transcoding: bool,
    pub transcode_progress: f32,
    pub transcode_label: String,
    #[serde(default)]
    pub has_telemetry: bool,
    #[serde(default)]
    pub marker_count: usize,
    #[serde(default)]
    pub studio_project_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoSegmentRequest {
    pub video_path: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub fps: u32,
    pub max_width_px: u32,
}

impl Default for VideoSegmentRequest {
    fn default() -> Self {
        Self {
            video_path: String::new(),
            start_sec: 0.0,
            end_sec: 6.0,
            fps: 10,
            max_width_px: 960,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoTrimSpeedRequest {
    pub video_path: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub speed_multiplier: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
}

impl Default for VideoTrimSpeedRequest {
    fn default() -> Self {
        Self {
            video_path: String::new(),
            start_sec: 0.0,
            end_sec: 0.0,
            speed_multiplier: 1.0,
            target_path: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GifRecordingConfig {
    pub fps: u32,
    pub max_duration_sec: u32,
    pub max_width_px: u32,
    pub color_count: u32,
}

impl Default for GifRecordingConfig {
    fn default() -> Self {
        Self {
            fps: 10,
            max_duration_sec: 20,
            max_width_px: 960,
            color_count: 256,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GifRecordingStatus {
    #[default]
    Idle,
    Recording,
    Encoding,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GifRecordingState {
    pub status: GifRecordingStatus,
    pub region: RectArea,
    pub frame_count: u32,
    pub elapsed_ms: u64,
    pub estimated_bytes: u64,
    pub output_path: String,
    pub status_message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScrollStitchStatus {
    #[default]
    Idle,
    Capturing,
    Paused,
    Stitching,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScrollStitchProgress {
    pub session_id: String,
    pub status: ScrollStitchStatus,
    pub region: RectArea,
    pub frame_count: u32,
    pub merged_frames: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub max_height_px: u32,
    pub preview_frame_id: String,
    pub result_frame_id: String,
    pub status_message: String,
    pub sticky_header_px: u32,
    pub sticky_footer_px: u32,
    pub auto_scroll_active: bool,
}

impl Default for ScrollStitchProgress {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            status: ScrollStitchStatus::Idle,
            region: RectArea::default(),
            frame_count: 0,
            merged_frames: 0,
            output_width: 0,
            output_height: 0,
            max_height_px: DEFAULT_MAX_SCROLL_HEIGHT_PX,
            preview_frame_id: String::new(),
            result_frame_id: String::new(),
            status_message: String::new(),
            sticky_header_px: 0,
            sticky_footer_px: 0,
            auto_scroll_active: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FfmpegDetectedCandidate {
    pub path: String,
    pub version_line: String,
    pub source: String, // "path" | "homebrew" | "winget" | "plugin"
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FfmpegPluginStatus {
    pub installed: bool,
    pub binary_path: String,
    pub version: String,
    pub sha256: String,
    pub verified: bool,
    pub capabilities: Vec<String>,
    pub detected_system_candidates: Vec<FfmpegDetectedCandidate>,
    pub source_kind: String, // "none" | "plugin" | "system"
    pub meets_min_version: bool,
    pub min_version_required: String,
}

impl Default for FfmpegPluginStatus {
    fn default() -> Self {
        Self {
            installed: false,
            binary_path: String::new(),
            version: String::new(),
            sha256: String::new(),
            verified: false,
            capabilities: Vec::new(),
            detected_system_candidates: Vec::new(),
            source_kind: "none".to_string(),
            meets_min_version: true,
            min_version_required: "5.0".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FfmpegDownloadGuide {
    pub official_site_url: String,
    pub platform_builds_url: String,
    pub platform_label: String,
    pub min_version: String,
    pub recommended_version: String,
    pub auto_download_supported: bool,
    pub estimated_size_label: String,
    pub manual_hint: String,
}

impl Default for FfmpegDownloadGuide {
    fn default() -> Self {
        Self {
            official_site_url: "https://ffmpeg.org/download.html".to_string(),
            platform_builds_url: "https://ffmpeg.org/download.html".to_string(),
            platform_label: String::new(),
            min_version: "5.0".to_string(),
            recommended_version: "7.0+".to_string(),
            auto_download_supported: true,
            estimated_size_label: String::new(),
            manual_hint: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FfmpegDownloadProgress {
    pub stage: String, // "checksum" | "downloading" | "verifying" | "extracting" | "done"
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub message: String,
}

impl Default for FfmpegDownloadProgress {
    fn default() -> Self {
        Self {
            stage: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: 0,
            percent: 0.0,
            message: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrTextBlock {
    pub id: String,
    pub text: String,
    pub bounds: RectArea,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrResultData {
    pub result_id: String,
    pub source_frame_id: String,
    pub source_width: u32,
    pub source_height: u32,
    pub full_text: String,
    pub blocks: Vec<OcrTextBlock>,
    pub char_count: usize,
    pub line_count: usize,
    pub elapsed_ms: u64,
    pub engine_name: String,
    #[serde(default)]
    pub language_used: String,
    #[serde(default)]
    pub enhanced_applied: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OcrEngineMode {
    #[default]
    Auto,
    Native,
    #[serde(rename = "ppocr_v5")]
    PpOcrV5,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrLanguageOption {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrRecognizeOptions {
    pub engine_mode: OcrEngineMode,
    pub language: String,
    pub enhance_preprocessing: bool,
}

impl Default for OcrRecognizeOptions {
    fn default() -> Self {
        Self {
            engine_mode: OcrEngineMode::Auto,
            language: "auto".to_string(),
            enhance_preprocessing: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrEngineStatus {
    pub active_mode: OcrEngineMode,
    pub native_available: bool,
    pub native_engine_label: String,
    pub native_languages: Vec<OcrLanguageOption>,
    pub preferred_language: String,
    pub enhance_preprocessing: bool,
    pub ppocr_installed: bool,
    pub ppocr_version: String,
    pub ppocr_model_dir: String,
    pub ppocr_disk_bytes: u64,
    pub ppocr_pack_size_label: String,
    pub ppocr_manifest_url: String,
    pub platform_pack_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrEngineDownloadProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PiiCategory {
    Phone,
    IdCard,
    BankCard,
    Email,
    Ipv4,
    ApiToken,
    Amount,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiiMatchItem {
    pub category: PiiCategory,
    pub masked_preview: String,
    pub rect: RectArea,
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QrPayloadKind {
    Url,
    Wifi,
    Email,
    Phone,
    #[default]
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QrDecodedItem {
    pub raw_value: String,
    pub kind: QrPayloadKind,
    pub scan_type_label: String,
    pub display_title: String,
    pub wifi_ssid: String,
    pub wifi_password: String,
    pub safe_http_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QrScanResultData {
    pub items: Vec<QrDecodedItem>,
    pub elapsed_ms: u64,
    pub error_message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeautifyPreset {
    pub id: String,
    pub name: String,
    pub gradient_start: String,
    pub gradient_end: String,
    pub angle_deg: f32,
}

pub fn default_beautify_presets() -> Vec<BeautifyPreset> {
    vec![
        BeautifyPreset {
            id: "glacier_blue".to_string(),
            name: "冰川蓝".to_string(),
            gradient_start: "#38BDF8".to_string(),
            gradient_end: "#2563EB".to_string(),
            angle_deg: 135.0,
        },
        BeautifyPreset {
            id: "twilight_purple".to_string(),
            name: "暮光紫".to_string(),
            gradient_start: "#A855F7".to_string(),
            gradient_end: "#4F46E5".to_string(),
            angle_deg: 135.0,
        },
        BeautifyPreset {
            id: "mint_teal".to_string(),
            name: "薄荷青".to_string(),
            gradient_start: "#2DD4BF".to_string(),
            gradient_end: "#0D9488".to_string(),
            angle_deg: 135.0,
        },
        BeautifyPreset {
            id: "warm_sunset".to_string(),
            name: "暖阳橙".to_string(),
            gradient_start: "#FB923C".to_string(),
            gradient_end: "#F43F5E".to_string(),
            angle_deg: 135.0,
        },
        BeautifyPreset {
            id: "night_frost".to_string(),
            name: "暗夜磨砂".to_string(),
            gradient_start: "#1E293B".to_string(),
            gradient_end: "#0F172A".to_string(),
            angle_deg: 145.0,
        },
        BeautifyPreset {
            id: "minimal_white".to_string(),
            name: "极简纯白".to_string(),
            gradient_start: "#F8FAFC".to_string(),
            gradient_end: "#E2E8F0".to_string(),
            angle_deg: 180.0,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WatermarkConfig {
    pub enabled: bool,
    pub text: String,
    pub opacity: f32,
    pub position: String,
    pub font_size_px: u32,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            text: "瞬贴 PinShot · 内部参考".to_string(),
            opacity: 0.28,
            position: "bottom_right".to_string(),
            font_size_px: 18,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BeautifyAspectRatio {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "16:9")]
    Ratio16x9,
    #[serde(rename = "4:3")]
    Ratio4x3,
    #[serde(rename = "3:4")]
    Ratio3x4,
    #[serde(rename = "1:1")]
    Ratio1x1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BeautifyFrameStyle {
    None,
    #[default]
    MacosDark,
    MacosLight,
    MinimalBorder,
    GlassFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BeautifyAlignment {
    #[default]
    Center,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BeautifyConfig {
    pub enabled: bool,
    pub preset_id: String,
    pub padding_px: u32,
    pub corner_radius_px: u32,
    pub shadow_blur_px: u32,
    pub show_window_chrome: bool,
    pub gradient_start: String,
    pub gradient_end: String,
    pub angle_deg: f32,
    #[serde(default)]
    pub aspect_ratio: BeautifyAspectRatio,
    #[serde(default)]
    pub auto_edge_gradient: bool,
    /// Smart inner padding around the screenshot (Auto-Balance / Inset).
    #[serde(default)]
    pub inset_px: u32,
    /// Automatically samples screenshot edge color for clean uniform inset fill.
    #[serde(default = "default_true")]
    pub inset_color_auto: bool,
    /// Custom hex color for inset when `inset_color_auto` is false.
    #[serde(default)]
    pub inset_color: String,
    /// Exports with a fully transparent PNG background + soft drop shadow only.
    #[serde(default)]
    pub transparent_bg: bool,
    /// Custom solid background hex when `preset_id == "solid"`.
    #[serde(default)]
    pub solid_bg_color: String,
    /// Optional explicit window frame / bezel style.
    #[serde(default)]
    pub frame_style: BeautifyFrameStyle,
    /// Card vertical placement inside the canvas (`center`, `top`, `bottom`).
    #[serde(default)]
    pub alignment: BeautifyAlignment,
    pub watermark: WatermarkConfig,
}

impl Default for BeautifyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset_id: "glacier_blue".to_string(),
            padding_px: 48,
            corner_radius_px: 14,
            shadow_blur_px: 28,
            show_window_chrome: true,
            gradient_start: "#38BDF8".to_string(),
            gradient_end: "#2563EB".to_string(),
            angle_deg: 135.0,
            aspect_ratio: BeautifyAspectRatio::Auto,
            auto_edge_gradient: false,
            inset_px: 0,
            inset_color_auto: true,
            inset_color: String::new(),
            transparent_bg: false,
            solid_bg_color: String::new(),
            frame_style: BeautifyFrameStyle::MacosDark,
            alignment: BeautifyAlignment::Center,
            watermark: WatermarkConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QuickAccessCorner {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

fn default_quick_access_media_kind() -> String {
    "image".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAccessItem {
    pub id: String,
    pub frame_id: String,
    #[serde(default)]
    pub history_id: String,
    #[serde(default)]
    pub saved_path: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub action_label: String,
    pub format_label: String,
    #[serde(default = "default_quick_access_media_kind")]
    pub media_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MultiStitchDirection {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MultiStitchOptions {
    pub direction: MultiStitchDirection,
    pub gap_px: u32,
    pub padding_px: u32,
    pub corner_radius_px: u32,
    pub background_color: String,
}

impl Default for MultiStitchOptions {
    fn default() -> Self {
        Self {
            direction: MultiStitchDirection::Vertical,
            gap_px: 12,
            padding_px: 16,
            corner_radius_px: 10,
            background_color: "#F8FAFC".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProFeatureKey {
    UnlimitedPin,
    LongScreenshot,
    AdvancedAnnotation,
    OfflineOcr,
    ScreenRecord,
    CloudUpload,
    GuideExport,
    AiSubtitleStudy,
    MediaPosterWall,
    ProVideoEnhance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EntitlementTier {
    #[default]
    Free,
    ProTrial,
    ProYearly,
    ProLifetime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TrialStatus {
    pub device_id: String,
    pub used: bool,
    pub active: bool,
    pub expired: bool,
    pub clock_tampered: bool,
    pub started_at: u64,
    pub expires_at: u64,
    pub last_seen_at: u64,
    pub remaining_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntitlementStatus {
    pub is_pro: bool,
    pub tier: EntitlementTier,
    pub active_product_id: String,
    pub expires_at: u64,
    pub lease_expires_at: u64,
    pub plan_scope: String,
    pub account_logged_in: bool,
    pub account_id: String,
    pub account_name: String,
    pub account_email: String,
    pub bound_devices_count: u32,
    pub max_devices: u32,
    pub last_verified_at: u64,
    pub last_seen_at: u64,
    pub clock_tampered: bool,
    pub license_id: String,
    pub free_pin_limit: u32,
    pub verified_by_signature: bool,
    pub duration_years: u32,
    pub cumulative_years: u32,
    pub auto_upgraded_to_lifetime: bool,
    pub auto_upgrade_threshold_years: u32,
    pub trial: TrialStatus,
}

impl Default for EntitlementStatus {
    fn default() -> Self {
        Self {
            is_pro: false,
            tier: EntitlementTier::Free,
            active_product_id: String::new(),
            expires_at: 0,
            lease_expires_at: 0,
            plan_scope: String::new(),
            account_logged_in: false,
            account_id: String::new(),
            account_name: String::new(),
            account_email: String::new(),
            bound_devices_count: 0,
            max_devices: 0,
            last_verified_at: 0,
            last_seen_at: 0,
            clock_tampered: false,
            license_id: String::new(),
            free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
            verified_by_signature: false,
            duration_years: 0,
            cumulative_years: 0,
            auto_upgraded_to_lifetime: false,
            auto_upgrade_threshold_years: AUTO_UPGRADE_LIFETIME_YEARS,
            trial: TrialStatus::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FwptAccountProfile {
    pub logged_in: bool,
    pub sub: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountDeviceBinding {
    pub device_id_hash: String,
    pub device_id_masked: String,
    pub device_label: String,
    pub platform: String,
    pub activated_at: u64,
    pub last_seen_at: u64,
    pub is_current_device: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountLicenseSummary {
    pub license_id: String,
    pub code_masked: String,
    pub product_id: String,
    pub tier: EntitlementTier,
    pub plan_scope: String,
    pub status: String,
    pub issued_at: u64,
    pub expires_at: u64,
    pub max_devices: u32,
    pub active_devices_count: u32,
    pub remaining_unbinds_30d: u32,
    pub max_unbinds_30d: u32,
    pub duration_years: u32,
    pub duration_days: u32,
    pub cumulative_years: u32,
    pub auto_upgraded_to_lifetime: bool,
    pub first_activated_at: u64,
    pub start_on_first_activation: bool,
    pub merged_into_license_id: String,
    pub devices: Vec<AccountDeviceBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountEntitlementsSnapshot {
    pub profile: FwptAccountProfile,
    pub licenses: Vec<AccountLicenseSummary>,
    pub entitlement: EntitlementStatus,
    pub synced_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LeaseHeartbeatResult {
    pub refreshed: bool,
    pub revoked: bool,
    pub lease_expires_at: u64,
    pub message: String,
    pub entitlement: EntitlementStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InAppOrderSnapshot {
    pub order_id: String,
    pub plan_id: String,
    pub plan_name: String,
    pub amount_yuan: String,
    pub pay_channel: String,
    pub status: String,
    pub guest_access_token: String,
    pub payment_tip: String,
    pub created_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InAppOrderStatusResult {
    pub order_id: String,
    pub status: String,
    pub paid: bool,
    pub auto_activated: bool,
    pub license_code: String,
    pub message: String,
    pub entitlement: EntitlementStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureTierSpec {
    pub feature_id: String,
    pub label: String,
    pub free_text: String,
    pub pro_text: String,
    pub is_free: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pro_feature_key: Option<ProFeatureKey>,
}

/// Canonical Single Source of Truth for Free vs Pro tiers (1:1 parity with HarmonyOS v1.0.8).
/// Manual Mosaic and Blur are permanently FREE; Pro unlocks unlimited pins, long screenshot,
/// advanced annotations/beautify, offline OCR + smart PII redaction, and screen recording/transcode/GIF/stitch.
pub fn canonical_feature_tier_matrix() -> Vec<FeatureTierSpec> {
    vec![
        FeatureTierSpec {
            feature_id: "basic_capture".to_string(),
            label: "区域截图与系统窗口吸附截图".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "local_image_open".to_string(),
            label: "打开 / 拖入本地图片标注".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "common_annotations".to_string(),
            label: "常用标注（矩形 / 椭圆 / 箭头 / 画笔 / 文字 / 像素标尺）".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "manual_mosaic_blur".to_string(),
            label: "手动马赛克与模糊打码".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "export_and_download".to_string(),
            label: "复制 / 导出（PNG / JPEG / WebP）与一键存下载目录".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "color_and_qr".to_string(),
            label: "独立屏幕取色与色板、离线屏幕扫码".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "pin_windows".to_string(),
            label: "桌面置顶贴图、侧边分屏停靠栏与双图卷帘对比".to_string(),
            free_text: "同时 5 张 · 双图对比免费".to_string(),
            pro_text: "不限张数 + 分组 / 穿透 / 变换".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::UnlimitedPin),
        },
        FeatureTierSpec {
            feature_id: "long_screenshot".to_string(),
            label: "滚动长截图（自动滚动 + 手动引导）".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::LongScreenshot),
        },
        FeatureTierSpec {
            feature_id: "advanced_annotation".to_string(),
            label: "高级标注（荧光笔 / 步骤序号 / 聚光灯 / 一键美化与水印）".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::AdvancedAnnotation),
        },
        FeatureTierSpec {
            feature_id: "offline_ocr".to_string(),
            label: "系统原生离线识字与智能敏感信息打码".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::OfflineOcr),
        },
        FeatureTierSpec {
            feature_id: "screen_record".to_string(),
            label: "高清录屏、快速压缩、区域 GIF 与多图拼图".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::ScreenRecord),
        },
        FeatureTierSpec {
            feature_id: "history_ocr_search".to_string(),
            label: "历史截图全文搜字（按画面里的文字查找）".to_string(),
            free_text: "按标题查找".to_string(),
            pro_text: "自动建立文字索引 · 搜图里的字".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::OfflineOcr),
        },
        FeatureTierSpec {
            feature_id: "cloud_upload".to_string(),
            label: "一键上传个人图床并自动复制 Markdown 链接".to_string(),
            free_text: "—".to_string(),
            pro_text: "支持自有云存储与自定义图床".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::CloudUpload),
        },
        FeatureTierSpec {
            feature_id: "operation_guide".to_string(),
            label: "多张截图与点击录制一键生成图文 SOP 手册".to_string(),
            free_text: "—".to_string(),
            pro_text: "支持网页 / Markdown / 分页 PDF / 竖版长图".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::GuideExport),
        },
        FeatureTierSpec {
            feature_id: "universal_media_playback".to_string(),
            label: "全格式音视频播放、基础外挂字幕与手势调速 / 逐帧预览".to_string(),
            free_text: "永久免费".to_string(),
            pro_text: "永久免费".to_string(),
            is_free: true,
            pro_feature_key: None,
        },
        FeatureTierSpec {
            feature_id: "ai_subtitle_study".to_string(),
            label: "离线 Whisper 实时双语字幕、A-B 精听复读与划词查译生词本".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持（含 Anki 导出）".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::AiSubtitleStudy),
        },
        FeatureTierSpec {
            feature_id: "media_poster_wall".to_string(),
            label: "云盘 / NAS 刮削海报墙（WebDAV / SMB / Emby / Jellyfin / 网盘）".to_string(),
            free_text: "—".to_string(),
            pro_text: "自动匹配封面、NFO 与外挂字幕".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::MediaPosterWall),
        },
        FeatureTierSpec {
            feature_id: "pro_video_enhance".to_string(),
            label: "轻量 GPU 画质增强（锐化 / 降噪 / HDR 映射）与外挂字体深度渲染".to_string(),
            free_text: "—".to_string(),
            pro_text: "完整支持".to_string(),
            is_free: false,
            pro_feature_key: Some(ProFeatureKey::ProVideoEnhance),
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrayLeftClickAction {
    Capture,
    #[default]
    ShowMain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    Capture,
    CaptureWindow,
    DelayCapture,
    RepeatLastCapture,
    PinClipboard,
    ToggleAllPins,
    ToggleSplitDock,
    ClipboardHistory,
    PasteStackNext,
    ToggleTeleprompter,
    ScrollCapture,
    OcrCapture,
    CaptureTextSilent,
    RecordScreen,
    RecordRegion,
    RecordingMarker,
    GifCapture,
    ToggleClickThrough,
    ColorPicker,
    QrScan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    #[serde(default)]
    pub conflict_message: String,
}

pub fn default_hotkeys() -> Vec<HotkeyBinding> {
    vec![
        HotkeyBinding {
            action: HotkeyAction::Capture,
            label: "区域截图".to_string(),
            shortcut: "F1".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::CaptureWindow,
            label: "单窗口截图（带柔和阴影）".to_string(),
            shortcut: "Alt+F1".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::DelayCapture,
            label: "延时截图（悬浮菜单）".to_string(),
            shortcut: "CommandOrControl+F1".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::RepeatLastCapture,
            label: "重复上次选区".to_string(),
            shortcut: "CommandOrControl+Alt+R".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::PinClipboard,
            label: "剪贴板贴图".to_string(),
            shortcut: "F3".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ToggleAllPins,
            label: "隐藏 / 显示全部贴图".to_string(),
            shortcut: "Shift+F3".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ToggleSplitDock,
            label: "侧边分屏停靠栏".to_string(),
            shortcut: "CommandOrControl+Shift+D".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ClipboardHistory,
            label: "剪贴板历史面板".to_string(),
            shortcut: "CommandOrControl+Shift+V".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::PasteStackNext,
            label: "队列顺序粘贴下一条".to_string(),
            shortcut: "CommandOrControl+Alt+V".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ToggleTeleprompter,
            label: "录屏隐形提词器".to_string(),
            shortcut: "CommandOrControl+Shift+P".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ScrollCapture,
            label: "滚动长截图".to_string(),
            shortcut: "CommandOrControl+Shift+L".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::OcrCapture,
            label: "离线 OCR 识字".to_string(),
            shortcut: "CommandOrControl+Shift+O".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::CaptureTextSilent,
            label: "极速静默识字（直抄剪贴板）".to_string(),
            shortcut: "Alt+Shift+O".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::RecordScreen,
            label: "全屏录屏（开始/停止）".to_string(),
            shortcut: "CommandOrControl+Shift+R".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::RecordRegion,
            label: "区域录屏".to_string(),
            shortcut: "Alt+Shift+R".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::RecordingMarker,
            label: "录屏实时打点标记".to_string(),
            shortcut: "CommandOrControl+Shift+M".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::GifCapture,
            label: "区域 GIF 动图".to_string(),
            shortcut: "CommandOrControl+Shift+G".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ToggleClickThrough,
            label: "解除贴图鼠标穿透".to_string(),
            shortcut: "CommandOrControl+Shift+T".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::ColorPicker,
            label: "屏幕取色器".to_string(),
            shortcut: "CommandOrControl+Shift+C".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
        HotkeyBinding {
            action: HotkeyAction::QrScan,
            label: "离线屏幕扫码".to_string(),
            shortcut: "CommandOrControl+Shift+Q".to_string(),
            enabled: true,
            conflict_message: String::new(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyRegistrationReport {
    pub action: HotkeyAction,
    pub shortcut: String,
    pub registered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToastPosition {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CornerToastPayload {
    pub title: String,
    pub subtitle: String,
    pub kind: String, // "success" | "info" | "warning"
}

impl Default for CornerToastPayload {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            kind: "info".to_string(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_clipboard_max_items_u32() -> u32 {
    200
}

fn default_clipboard_sensitive_burn_secs() -> u32 {
    300
}

pub fn default_clipboard_ignored_apps() -> Vec<String> {
    vec![
        "1Password".to_string(),
        "Bitwarden".to_string(),
        "KeePass".to_string(),
        "KeePassXC".to_string(),
        "LastPass".to_string(),
        "Dashlane".to_string(),
        "Enpass".to_string(),
        "RockVault".to_string(),
        "Keychain Access".to_string(),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardItemKind {
    #[default]
    Text,
    Link,
    Color,
    Code,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardTextTransform {
    PlainText,
    PdfMergeLines,
    JsonPretty,
    JsonMinify,
    RemoveEmptyLines,
    Uppercase,
    Lowercase,
    Base64Decode,
    Base64Encode,
    TimestampConvert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardEntry {
    pub id: String,
    pub kind: ClipboardItemKind,
    pub content_hash: String,
    pub text_content: String,
    pub preview_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    pub frame_id: String,
    pub image_width: u32,
    pub image_height: u32,
    pub byte_size: u64,
    pub char_count: usize,
    pub line_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_hex: Option<String>,
    #[serde(default)]
    pub source_app: String,
    #[serde(default)]
    pub source_title: String,
    #[serde(default)]
    pub ocr_text: String,
    #[serde(default)]
    pub is_sensitive: bool,
    #[serde(default)]
    pub sensitive_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    pub pinned: bool,
    pub note: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub copy_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardMonitorStatus {
    pub enabled: bool,
    pub paused: bool,
    pub total_items: usize,
    pub pinned_items: usize,
    pub max_items: u32,
    #[serde(default)]
    pub queue_mode: bool,
    #[serde(default)]
    pub queue_length: usize,
    #[serde(default)]
    pub auto_burn_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StagingShelfItem {
    pub id: String,
    pub kind: String, // "image" | "video" | "text" | "file"
    pub title: String,
    pub subtitle: String,
    pub preview_text: String,
    pub frame_id: String,
    pub file_path: String,
    pub text_content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipboard_id: Option<String>,
    pub byte_size: u64,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageUploadProvider {
    #[default]
    None,
    Webdav,
    S3Compatible,
    CustomHttp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UploadLinkFormat {
    #[default]
    Markdown,
    Html,
    Url,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageUploadConfig {
    pub enabled: bool,
    pub provider: ImageUploadProvider,
    #[serde(default)]
    pub preset_id: String,
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub path_prefix: String,
    pub access_key_or_user: String,
    pub public_base_url: String,
    pub custom_form_field: String,
    pub custom_response_path: String,
    pub custom_header_name: String,
    pub path_style: bool,
    pub link_format: UploadLinkFormat,
    pub auto_upload_on_capture: bool,
    #[serde(default = "default_true")]
    pub sync_images: bool,
    #[serde(default)]
    pub sync_videos: bool,
    #[serde(default)]
    pub sync_clipboard: bool,
    #[serde(default)]
    pub auto_sync_videos: bool,
    #[serde(default)]
    pub auto_sync_clipboard: bool,
    pub has_secret: bool,
}

impl Default for ImageUploadConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: ImageUploadProvider::None,
            preset_id: String::new(),
            endpoint: String::new(),
            bucket: String::new(),
            region: "auto".to_string(),
            path_prefix: "pinshot".to_string(),
            access_key_or_user: String::new(),
            public_base_url: String::new(),
            custom_form_field: "file".to_string(),
            custom_response_path: "data.url".to_string(),
            custom_header_name: String::new(),
            path_style: true,
            link_format: UploadLinkFormat::Markdown,
            auto_upload_on_capture: false,
            sync_images: true,
            sync_videos: false,
            sync_clipboard: false,
            auto_sync_videos: false,
            auto_sync_clipboard: false,
            has_secret: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageLocationsConfig {
    /// Custom directory for screenshots, GIFs, stitched images & image history. Empty = `<default_storage_root>/images`.
    pub images_dir: String,
    /// Custom directory for screen recordings, covers & exported videos. Empty = `<default_storage_root>/videos`.
    pub videos_dir: String,
    /// Custom directory for clipboard history (`clipboard.json` & clipboard images). Empty = `<default_storage_root>/clipboard`.
    pub clipboard_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DetectedStorageTarget {
    pub id: String,
    pub label: String,
    /// `"exe_sibling"` | `"cloud_sync"` | `"nas_mount"` | `"system"`
    pub kind: String,
    pub base_path: String,
    pub recommended_root: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageOverviewStatus {
    pub exe_sibling_root: String,
    pub is_exe_sibling_writable: bool,
    pub app_data_dir: String,
    pub effective_images_dir: String,
    pub effective_videos_dir: String,
    pub effective_clipboard_dir: String,
    pub images_using_custom: bool,
    pub videos_using_custom: bool,
    pub clipboard_using_custom: bool,
    pub images_bytes: u64,
    pub images_count: u32,
    pub videos_bytes: u64,
    pub videos_count: u32,
    pub clipboard_bytes: u64,
    pub clipboard_count: u32,
    pub detected_targets: Vec<DetectedStorageTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudNasSyncReport {
    pub images_uploaded: u32,
    pub videos_uploaded: u32,
    pub clipboard_entries_synced: u32,
    pub clipboard_images_uploaded: u32,
    pub bytes_transferred: u64,
    pub synced_at: u64,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TranslationProvider {
    #[default]
    None,
    OpenaiCompatible,
    Deepl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslationConfig {
    pub enabled: bool,
    pub provider: TranslationProvider,
    pub endpoint: String,
    pub model: String,
    pub target_lang: String,
    pub has_secret: bool,
}

impl Default for TranslationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: TranslationProvider::None,
            endpoint: "http://127.0.0.1:11434/v1".to_string(),
            model: "qwen2.5:7b".to_string(),
            target_lang: "zh-CN".to_string(),
            has_secret: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslatedBlockItem {
    pub id: String,
    pub source_text: String,
    pub translated_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenTranslationResult {
    pub target_lang: String,
    pub provider_label: String,
    pub items: Vec<TranslatedBlockItem>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VaultMappingPreview {
    pub placeholder: String,
    pub category: String,
    pub masked_original: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacyVaultStatus {
    pub active_mapping_count: usize,
    pub custom_terms: Vec<String>,
    pub previews: Vec<VaultMappingPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VaultAnonymizeResult {
    pub masked_text: String,
    pub replacement_count: usize,
    pub new_mapping_count: usize,
    pub status: PrivacyVaultStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VaultRestoreResult {
    pub restored_text: String,
    pub restored_count: usize,
    pub status: PrivacyVaultStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub export_format: ImageExportFormat,
    pub jpeg_quality: u8,
    pub auto_copy_after_capture: bool,
    pub auto_save_to_history: bool,
    /// Automatically delete screenshot history older than this many days (0 = keep forever).
    /// Recordings and GIFs are never auto-deleted.
    #[serde(default)]
    pub history_retention_days: u32,
    pub auto_save_to_download_dir: bool,
    pub minimize_to_tray_on_close: bool,
    pub launch_at_startup: bool,
    pub tray_left_click_action: TrayLeftClickAction,
    #[serde(default)]
    pub tray_left_click_explicit: bool,
    pub show_magnifier: bool,
    pub play_shutter_sound: bool,
    pub show_corner_toast: bool,
    #[serde(default = "default_true")]
    pub right_click_exits_capture: bool,
    pub recording_mode: RecordingMode,
    pub eyedropper_default_format: ColorCopyFormat,
    pub max_scroll_height_px: u32,
    pub recording_fps: u32,
    pub recording_width: u32,
    pub recording_height: u32,
    pub recording_system_audio: bool,
    pub recording_microphone: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_mic_device_id: Option<String>,
    pub show_recording_border: bool,
    #[serde(default = "default_true")]
    pub exclude_self_from_recording: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_capture_region: Option<LastCaptureRegion>,
    pub tool_styles: HashMap<String, ToolStylePreset>,
    pub license_server_url: String,
    pub video_codec_preset: VideoCodecPreset,
    pub video_quality_preset: VideoQualityPreset,
    pub record_countdown_seconds: u32,
    #[serde(default)]
    pub record_countdown_explicit: bool,
    pub filename_template: String,
    pub default_pin_opacity: f64,
    pub default_delay_seconds: u32,
    pub gif_fps: u32,
    pub gif_max_duration_sec: u32,
    pub enable_smart_snap: bool,
    pub theme_mode: ThemeMode,
    pub selected_display_id: i64,
    pub onboarding_completed: bool,
    pub completed_capture_count: u32,
    pub rating_prompt_dismissed: bool,
    pub hotkeys: Vec<HotkeyBinding>,
    pub beautify_config: BeautifyConfig,
    #[serde(default = "default_true")]
    pub auto_index_history_ocr: bool,
    #[serde(default)]
    pub image_upload: ImageUploadConfig,
    #[serde(default = "default_true")]
    pub clipboard_history_enabled: bool,
    #[serde(default = "default_clipboard_max_items_u32")]
    pub clipboard_max_items: u32,
    #[serde(default = "default_true")]
    pub clipboard_capture_images: bool,
    #[serde(default = "default_true")]
    pub clipboard_auto_ocr_images: bool,
    #[serde(default = "default_clipboard_sensitive_burn_secs")]
    pub clipboard_sensitive_auto_burn_secs: u32,
    #[serde(default = "default_clipboard_ignored_apps")]
    pub clipboard_ignored_apps: Vec<String>,
    #[serde(default)]
    pub hdr_tone_mapping_enabled: bool,
    #[serde(default = "default_true")]
    pub show_crosshair_guides: bool,
    #[serde(default)]
    pub ocr_engine_mode: OcrEngineMode,
    #[serde(default = "default_ocr_language")]
    pub ocr_preferred_language: String,
    #[serde(default = "default_true")]
    pub ocr_enhance_preprocessing: bool,
    #[serde(default)]
    pub translation_config: TranslationConfig,
    #[serde(default)]
    pub split_dock_config: SplitDockConfig,
    #[serde(default)]
    pub storage_locations: StorageLocationsConfig,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub skipped_update_version: String,
    #[serde(default)]
    pub recording_workflow_mode: RecordingWorkflowMode,
    #[serde(default = "default_true")]
    pub recording_auto_zoom: bool,
    #[serde(default)]
    pub camera_bubble: CameraBubbleConfig,
    /// Show interactive floating Quick Access thumbnail card after capturing a screenshot.
    #[serde(default = "default_true")]
    pub show_quick_access_overlay: bool,
    /// Screen corner where the floating Quick Access preview card docks.
    #[serde(default)]
    pub quick_access_corner: QuickAccessCorner,
    /// Auto-dismiss seconds for the Quick Access overlay (0 = stay open until dismissed).
    #[serde(default = "default_quick_access_dismiss_sec")]
    pub quick_access_auto_dismiss_sec: u32,
    /// Temporarily hide cluttered desktop icons while taking a screenshot, restoring right after.
    #[serde(default)]
    pub auto_hide_desktop_icons_on_capture: bool,
    /// Add clean transparent drop-shadow padding when capturing a single window.
    #[serde(default = "default_true")]
    pub window_capture_shadow_padding: bool,
    /// Merge accidental line breaks during silent OCR capture-text-to-clipboard.
    #[serde(default = "default_true")]
    pub ocr_silent_merge_lines: bool,
    /// Temporarily replace cluttered desktop wallpaper with a clean solid backdrop during capture/record.
    #[serde(default)]
    pub auto_clean_wallpaper_on_capture: bool,
    /// Hex color used when temporary clean solid wallpaper mode is active.
    #[serde(default = "default_clean_wallpaper_color")]
    pub clean_wallpaper_color: String,
    /// Suppress OS toast notifications during screen recording and restore automatically after.
    #[serde(default)]
    pub auto_enable_dnd_on_record: bool,
    /// Display pressed shortcut keystrokes on screen during recording.
    #[serde(default)]
    pub recording_show_keystrokes: bool,
    /// Highlight live mouse clicks with animated ripples during recording.
    #[serde(default = "default_true")]
    pub recording_highlight_clicks: bool,
}

fn default_clean_wallpaper_color() -> String {
    "#0F172A".to_string()
}

fn default_quick_access_dismiss_sec() -> u32 {
    8
}

fn default_ocr_language() -> String {
    "auto".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            export_format: ImageExportFormat::Png,
            jpeg_quality: 92,
            auto_copy_after_capture: true,
            auto_save_to_history: true,
            history_retention_days: 0,
            auto_save_to_download_dir: false,
            minimize_to_tray_on_close: true,
            launch_at_startup: false,
            tray_left_click_action: TrayLeftClickAction::ShowMain,
            tray_left_click_explicit: true,
            show_magnifier: true,
            play_shutter_sound: true,
            show_corner_toast: true,
            right_click_exits_capture: true,
            recording_mode: RecordingMode::Fullscreen,
            eyedropper_default_format: ColorCopyFormat::Hex,
            max_scroll_height_px: DEFAULT_MAX_SCROLL_HEIGHT_PX,
            recording_fps: 30,
            recording_width: 1920,
            recording_height: 1080,
            recording_system_audio: true,
            recording_microphone: false,
            preferred_mic_device_id: None,
            show_recording_border: true,
            exclude_self_from_recording: true,
            last_capture_region: None,
            tool_styles: HashMap::new(),
            license_server_url: DEFAULT_LICENSE_SERVER_URL.to_string(),
            video_codec_preset: VideoCodecPreset::H264Mp4,
            video_quality_preset: VideoQualityPreset::Hd1080p,
            record_countdown_seconds: 0,
            record_countdown_explicit: false,
            filename_template: FILENAME_TEMPLATE_DEFAULT.to_string(),
            default_pin_opacity: 1.0,
            default_delay_seconds: 3,
            gif_fps: 10,
            gif_max_duration_sec: 20,
            enable_smart_snap: true,
            theme_mode: ThemeMode::System,
            selected_display_id: -1,
            onboarding_completed: false,
            completed_capture_count: 0,
            rating_prompt_dismissed: false,
            hotkeys: default_hotkeys(),
            beautify_config: BeautifyConfig::default(),
            auto_index_history_ocr: true,
            image_upload: ImageUploadConfig::default(),
            clipboard_history_enabled: true,
            clipboard_max_items: default_clipboard_max_items_u32(),
            clipboard_capture_images: true,
            clipboard_auto_ocr_images: true,
            clipboard_sensitive_auto_burn_secs: default_clipboard_sensitive_burn_secs(),
            clipboard_ignored_apps: default_clipboard_ignored_apps(),
            hdr_tone_mapping_enabled: false,
            show_crosshair_guides: true,
            ocr_engine_mode: OcrEngineMode::Auto,
            ocr_preferred_language: default_ocr_language(),
            ocr_enhance_preprocessing: true,
            translation_config: TranslationConfig::default(),
            split_dock_config: SplitDockConfig::default(),
            storage_locations: StorageLocationsConfig::default(),
            auto_check_updates: true,
            skipped_update_version: String::new(),
            recording_workflow_mode: RecordingWorkflowMode::Studio,
            recording_auto_zoom: true,
            camera_bubble: CameraBubbleConfig::default(),
            show_quick_access_overlay: true,
            quick_access_corner: QuickAccessCorner::BottomLeft,
            quick_access_auto_dismiss_sec: default_quick_access_dismiss_sec(),
            auto_hide_desktop_icons_on_capture: false,
            window_capture_shadow_padding: true,
            ocr_silent_merge_lines: true,
            auto_clean_wallpaper_on_capture: false,
            clean_wallpaper_color: default_clean_wallpaper_color(),
            auto_enable_dnd_on_record: false,
            recording_show_keystrokes: false,
            recording_highlight_clicks: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaptureHistoryKind {
    #[default]
    Screenshot,
    LongScreenshot,
    Gif,
    Ocr,
    Recording,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureHistoryItem {
    pub id: String,
    #[serde(default)]
    pub frame_id: String,
    pub file_path: String,
    pub title: String,
    pub kind: CaptureHistoryKind,
    pub width: u32,
    pub height: u32,
    pub created_at: u64,
    pub file_size_bytes: u64,
    #[serde(default)]
    pub ocr_preview: String,
    #[serde(default)]
    pub ocr_full_text: String,
    #[serde(default)]
    pub ocr_indexed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_path: Option<String>,
    /// Starred items are kept by auto-cleanup, the history size cap and "clear history".
    #[serde(default)]
    pub starred: bool,
}

impl CaptureHistoryItem {
    /// Copy for list views and search results. Leaves out `ocr_full_text` (up to 4000 chars per
    /// item), which only backend search reads, so a full 1000-item history crosses IPC as a few
    /// hundred KB instead of several MB on every refresh.
    pub fn list_view(&self) -> Self {
        Self {
            id: self.id.clone(),
            frame_id: self.frame_id.clone(),
            file_path: self.file_path.clone(),
            title: self.title.clone(),
            kind: self.kind,
            width: self.width,
            height: self.height,
            created_at: self.created_at,
            file_size_bytes: self.file_size_bytes,
            ocr_preview: self.ocr_preview.clone(),
            ocr_full_text: String::new(),
            ocr_indexed: self.ocr_indexed,
            thumbnail_path: self.thumbnail_path.clone(),
            starred: self.starred,
        }
    }
}

/// Result of copying selected history files into a folder the user picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryExportResult {
    pub exported: u32,
    pub failed: u32,
    pub target_dir: String,
}

/// Longest title a history item can be renamed to (characters).
pub const MAX_HISTORY_TITLE_CHARS: usize = 120;

/// Cleans a user-typed history title: trims, collapses whitespace and line breaks, and caps the
/// length. Returns `None` when nothing printable is left.
pub fn normalize_history_title(raw: &str) -> Option<String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = collapsed
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_HISTORY_TITLE_CHARS)
        .collect();
    let trimmed = capped.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySearchHit {
    pub item: CaptureHistoryItem,
    pub score: u32,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BatchOcrIndexResult {
    pub indexed_count: u32,
    pub skipped_count: u32,
    pub failed_count: u32,
    pub total_indexed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageUploadResult {
    pub url: String,
    pub formatted_link: String,
    pub format: UploadLinkFormat,
    pub copied_to_clipboard: bool,
    pub provider: ImageUploadProvider,
    pub file_name: String,
    pub byte_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OperationGuideFormat {
    #[default]
    Html,
    Markdown,
    Pdf,
    LongImage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SopRecordingStatus {
    #[default]
    Idle,
    Recording,
    Paused,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SopRecorderState {
    pub status: SopRecordingStatus,
    pub session_id: String,
    pub title: String,
    pub step_count: u32,
    pub elapsed_ms: u64,
    pub capture_active_window: bool,
    pub captured_history_ids: Vec<String>,
    pub last_step_title: String,
    pub status_message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OperationGuideStepInput {
    pub history_id: String,
    pub title: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OperationGuideRequest {
    pub title: String,
    pub subtitle: String,
    pub format: OperationGuideFormat,
    pub steps: Vec<OperationGuideStepInput>,
    pub upload_images: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OperationGuideResult {
    pub output_path: String,
    pub format: OperationGuideFormat,
    pub step_count: u32,
    pub file_size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalFunnelMetrics {
    pub paywall_views: u32,
    pub trial_starts: u32,
    pub trial_conversions: u32,
    pub purchase_attempts: u32,
    pub purchase_successes: u32,
    pub feature_gate_hits: BTreeMap<String, u32>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacyConsentState {
    pub accepted: bool,
    pub version: String,
    pub accepted_at: u64,
}

impl Default for PrivacyConsentState {
    fn default() -> Self {
        Self {
            accepted: false,
            version: PRIVACY_POLICY_VERSION.to_string(),
            accepted_at: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_feature_tier_matrix_keeps_mosaic_blur_free_and_covers_all_pro_keys() {
        let matrix = canonical_feature_tier_matrix();
        let mosaic = matrix
            .iter()
            .find(|item| item.feature_id == "manual_mosaic_blur")
            .expect("manual_mosaic_blur must exist");
        assert!(mosaic.is_free);
        assert!(mosaic.pro_feature_key.is_none());

        for key in [
            ProFeatureKey::UnlimitedPin,
            ProFeatureKey::LongScreenshot,
            ProFeatureKey::AdvancedAnnotation,
            ProFeatureKey::OfflineOcr,
            ProFeatureKey::ScreenRecord,
            ProFeatureKey::CloudUpload,
            ProFeatureKey::GuideExport,
            ProFeatureKey::AiSubtitleStudy,
            ProFeatureKey::MediaPosterWall,
            ProFeatureKey::ProVideoEnhance,
        ] {
            assert!(
                matrix
                    .iter()
                    .any(|item| !item.is_free && item.pro_feature_key == Some(key)),
                "missing ProFeatureKey::{:?} in canonical matrix",
                key
            );
        }
    }

    #[test]
    fn settings_and_enums_roundtrip_camel_case_json() {
        let settings = AppSettings::default();
        let json = serde_json::to_string(&settings).expect("serialize AppSettings");
        assert!(json.contains("\"exportFormat\":\"png\""));
        assert!(json.contains("\"autoSaveToDownloadDir\":false"));
        assert!(json.contains("\"videoCodecPreset\":\"h264_mp4\""));
        assert!(json.contains("\"videoQualityPreset\":\"1080p\""));
        assert!(json.contains("\"filenameTemplate\":\"PinShot_{type}_{yyyyMMdd}_{HHmmss}\""));

        let decoded: AppSettings = serde_json::from_str(&json).expect("deserialize AppSettings");
        assert_eq!(decoded, settings);

        // Partial legacy JSON fills safe defaults cleanly
        let partial: AppSettings =
            serde_json::from_str("{\"exportFormat\":\"webp\"}").expect("partial AppSettings");
        assert_eq!(partial.export_format, ImageExportFormat::Webp);
        assert_eq!(partial.record_countdown_seconds, 0);
        assert!(!partial.record_countdown_explicit);
        assert_eq!(partial.filename_template, FILENAME_TEMPLATE_DEFAULT);
    }

    #[test]
    fn v101_version_and_new_dto_fields_roundtrip_cleanly() {
        assert_eq!(APP_VERSION, "1.15.0");
        assert_eq!(DEFAULT_LIFETIME_PRICE_LABEL, "¥30");
        assert_eq!(DEFAULT_YEARLY_PRICE_LABEL, "¥11 / 年");
        assert_eq!(AUTO_UPGRADE_LIFETIME_YEARS, 3);
        assert_eq!(DEFAULT_FREE_PIN_LIMIT, 5);
        assert_eq!(TRIAL_DURATION_DAYS, 7);
        assert_eq!(TRIAL_DURATION_MS, 7 * 24 * 60 * 60 * 1000);
        assert_eq!(DEVELOPER_LEGAL_ENTITY, "fwpt.cn");
        assert_eq!(DEFAULT_LICENSE_SERVER_URL, "https://fwpt.cn/pinshot-api");
        assert_eq!(DEFAULT_FWPT_AUTH_ISSUER, "https://fwpt.cn/auth");
        assert_eq!(DEFAULT_FWPT_CLIENT_ID, "pinshot-desktop");

        let meta = PinWindowMeta {
            pin_id: "pin_1".to_string(),
            window_label: "pin-1".to_string(),
            frame_id: "f1".to_string(),
            x: -1920,
            y: 0,
            width: 320,
            height: 180,
            original_width: 320,
            original_height: 180,
            scale: 1.0,
            opacity: 1.0,
            collapsed: false,
            topmost: true,
            created_at: 1,
            group_id: DEFAULT_PIN_GROUP_ID.to_string(),
            click_through: false,
            rotation_deg: 0,
            flip_horizontal: false,
            flip_vertical: false,
            grayscale: false,
            thumbnail_mode: false,
            locked: false,
            is_text_card: true,
            card_text: Some("剪贴板文本卡片".to_string()),
        };
        let meta_json = serde_json::to_string(&meta).expect("serialize PinWindowMeta");
        assert!(meta_json.contains("\"cardText\":\"剪贴板文本卡片\""));
        let decoded_meta: PinWindowMeta =
            serde_json::from_str(&meta_json).expect("deserialize PinWindowMeta");
        assert_eq!(decoded_meta.card_text.as_deref(), Some("剪贴板文本卡片"));

        let session = CaptureSessionData {
            session_id: "s1".to_string(),
            frame_id: "f1".to_string(),
            display_id: 2,
            display_origin_x: -1920,
            display_origin_y: -120,
            screen_width_px: 1920,
            screen_height_px: 1080,
            scale_factor: 2.0,
            mode: CaptureMode::Standard,
            window_rects: Vec::new(),
            smart_snap_rects: Vec::new(),
            created_at: 1,
            source_pin_id: None,
            available_displays: Vec::new(),
        };
        let sess_json = serde_json::to_string(&session).expect("serialize CaptureSessionData");
        assert!(sess_json.contains("\"displayOriginX\":-1920"));
        assert!(sess_json.contains("\"displayOriginY\":-120"));
        assert!(sess_json.contains("\"availableDisplays\":[]"));
        let decoded_sess: CaptureSessionData =
            serde_json::from_str(&sess_json).expect("deserialize CaptureSessionData");
        assert_eq!(decoded_sess.display_origin_x, -1920);
        assert_eq!(decoded_sess.display_origin_y, -120);
        assert!(decoded_sess.available_displays.is_empty());

        // Legacy AppSettings JSON missing rightClickExitsCapture, recordingMode & eyedropperDefaultFormat
        let legacy_v105: AppSettings =
            serde_json::from_str("{}").expect("legacy v1.0.5 AppSettings");
        assert!(legacy_v105.right_click_exits_capture);
        assert_eq!(legacy_v105.recording_mode, RecordingMode::Fullscreen);
        assert_eq!(legacy_v105.eyedropper_default_format, ColorCopyFormat::Hex);
        assert_eq!(
            serde_json::to_string(&CaptureMode::RecordFullscreen).unwrap(),
            "\"record_fullscreen\""
        );
        assert_eq!(
            serde_json::to_string(&CaptureMode::RecordRegion).unwrap(),
            "\"record_region\""
        );
        assert_eq!(
            serde_json::to_string(&HotkeyAction::RecordRegion).unwrap(),
            "\"record_region\""
        );
        assert_eq!(default_hotkeys().len(), 20);
        assert!(legacy_v105.clipboard_history_enabled);
        assert_eq!(legacy_v105.clipboard_max_items, 200);
        assert!(legacy_v105.clipboard_capture_images);
        assert!(legacy_v105.show_crosshair_guides);
        assert_eq!(
            serde_json::to_string(&RecordingMode::Region).unwrap(),
            "\"region\""
        );
        assert_eq!(
            serde_json::to_string(&ColorCopyFormat::HexNoHash).unwrap(),
            "\"hex_no_hash\""
        );
    }

    #[test]
    fn v102_media_ffmpeg_hotkey_toast_and_settings_defaults_roundtrip() {
        // Legacy AppSettings JSON missing v1.0.2 toggles defaults both to true
        let legacy_settings: AppSettings =
            serde_json::from_str("{}").expect("deserialize empty legacy AppSettings");
        assert!(legacy_settings.play_shutter_sound);
        assert!(legacy_settings.show_corner_toast);

        // VideoExportSession includes mediaId + hasAudio with safe defaults on legacy JSON
        let legacy_video: VideoExportSession =
            serde_json::from_str("{\"videoPath\":\"/tmp/a.mp4\"}")
                .expect("legacy VideoExportSession");
        assert!(legacy_video.media_id.is_empty());
        assert!(!legacy_video.has_audio);

        let video = VideoExportSession {
            video_path: "/tmp/demo.mp4".to_string(),
            media_id: "media_42".to_string(),
            has_audio: true,
            ..VideoExportSession::default()
        };
        let video_json = serde_json::to_string(&video).expect("serialize VideoExportSession");
        assert!(video_json.contains("\"mediaId\":\"media_42\""));
        assert!(video_json.contains("\"hasAudio\":true"));

        // VideoSegmentRequest & VideoTrimSpeedRequest serde defaults + roundtrip
        let seg: VideoSegmentRequest = serde_json::from_str(
            "{\"videoPath\":\"/tmp/demo.mp4\",\"startSec\":1.5,\"endSec\":5.0}",
        )
        .expect("partial VideoSegmentRequest");
        assert_eq!(seg.fps, 10);
        assert_eq!(seg.max_width_px, 960);
        assert!((seg.start_sec - 1.5).abs() < f64::EPSILON);
        assert!((seg.end_sec - 5.0).abs() < f64::EPSILON);

        let trim = VideoTrimSpeedRequest {
            video_path: "/tmp/demo.mp4".to_string(),
            start_sec: 2.0,
            end_sec: 8.5,
            speed_multiplier: 1.5,
            target_path: Some("/tmp/out.mp4".to_string()),
        };
        let trim_json = serde_json::to_string(&trim).expect("serialize VideoTrimSpeedRequest");
        assert!(trim_json.contains("\"speedMultiplier\":1.5"));
        assert!(trim_json.contains("\"targetPath\":\"/tmp/out.mp4\""));
        let trim_dec: VideoTrimSpeedRequest =
            serde_json::from_str(&trim_json).expect("deserialize VideoTrimSpeedRequest");
        assert_eq!(trim_dec, trim);

        // FfmpegPluginStatus default sourceKind == "none" + candidate serialization
        let legacy_ff: FfmpegPluginStatus =
            serde_json::from_str("{}").expect("legacy FfmpegPluginStatus");
        assert_eq!(legacy_ff.source_kind, "none");
        assert!(legacy_ff.detected_system_candidates.is_empty());

        let ff = FfmpegPluginStatus {
            installed: true,
            binary_path: "/opt/homebrew/bin/ffmpeg".to_string(),
            source_kind: "system".to_string(),
            detected_system_candidates: vec![FfmpegDetectedCandidate {
                path: "/opt/homebrew/bin/ffmpeg".to_string(),
                version_line: "ffmpeg version 7.1".to_string(),
                source: "homebrew".to_string(),
            }],
            ..FfmpegPluginStatus::default()
        };
        let ff_json = serde_json::to_string(&ff).expect("serialize FfmpegPluginStatus");
        assert!(ff_json.contains("\"sourceKind\":\"system\""));
        assert!(ff_json.contains("\"detectedSystemCandidates\""));

        // HotkeyRegistrationReport & CornerToastPayload & ToastPosition
        let hk = HotkeyRegistrationReport {
            action: HotkeyAction::Capture,
            shortcut: "F1".to_string(),
            registered: false,
            conflict_message: Some("快捷键已被其他应用占用".to_string()),
        };
        let hk_json = serde_json::to_string(&hk).expect("serialize HotkeyRegistrationReport");
        assert!(hk_json.contains("\"conflictMessage\":\"快捷键已被其他应用占用\""));
        let hk_dec: HotkeyRegistrationReport =
            serde_json::from_str(&hk_json).expect("deserialize HotkeyRegistrationReport");
        assert_eq!(hk_dec, hk);

        let toast = CornerToastPayload {
            title: "已复制到剪贴板".to_string(),
            subtitle: "1920 × 1080 PNG".to_string(),
            kind: "success".to_string(),
        };
        let toast_json = serde_json::to_string(&toast).expect("serialize CornerToastPayload");
        assert!(toast_json.contains("\"kind\":\"success\""));
        assert_eq!(ToastPosition::default(), ToastPosition::BottomRight);
    }

    #[test]
    fn v103_audio_devices_last_region_tool_styles_and_repeat_hotkey_roundtrip() {
        // Every default hotkey shortcut must be strictly unique (no self-conflict!)
        let hotkeys = default_hotkeys();
        assert!(hotkeys
            .iter()
            .any(|hk| hk.action == HotkeyAction::RepeatLastCapture && !hk.shortcut.is_empty()));
        let mut seen = std::collections::HashSet::new();
        for hk in &hotkeys {
            assert!(
                seen.insert(hk.shortcut.to_ascii_lowercase()),
                "duplicate default shortcut detected: {}",
                hk.shortcut
            );
        }

        // Legacy AppSettings JSON missing v1.0.3/v1.1.0/v1.3.2 fields populates safe defaults cleanly
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy v1.0.3 AppSettings");
        assert!(legacy.show_recording_border);
        assert!(legacy.exclude_self_from_recording);
        assert!(legacy.preferred_mic_device_id.is_none());
        assert!(legacy.last_capture_region.is_none());
        assert!(legacy.tool_styles.is_empty());
        assert_eq!(legacy.license_server_url, DEFAULT_LICENSE_SERVER_URL);

        // RecordingConfig v1.0.3/v1.3.2 defaults & roundtrip
        let legacy_rec: RecordingConfig =
            serde_json::from_str("{}").expect("legacy RecordingConfig");
        assert!(legacy_rec.show_recording_border);
        assert!(legacy_rec.exclude_self_from_recording);
        assert!(legacy_rec.microphone_device_id.is_none());

        // Legacy ToolStylePreset JSON without backgroundColor defaults cleanly to None (transparent)
        let legacy_style: ToolStylePreset =
            serde_json::from_str("{\"color\":\"#EF4444\",\"strokeWidth\":4.0}")
                .expect("legacy ToolStylePreset");
        assert_eq!(legacy_style.background_color, None);
        let legacy_style_json =
            serde_json::to_string(&legacy_style).expect("serialize legacy ToolStylePreset");
        assert!(!legacy_style_json.contains("backgroundColor"));

        let tinted_style: ToolStylePreset = serde_json::from_str(
            "{\"color\":\"#111827\",\"strokeWidth\":4.0,\"backgroundColor\":\"#FEF3C7\"}",
        )
        .expect("tinted ToolStylePreset");
        assert_eq!(tinted_style.background_color.as_deref(), Some("#FEF3C7"));
        let tinted_json =
            serde_json::to_string(&tinted_style).expect("serialize tinted ToolStylePreset");
        assert!(tinted_json.contains("\"backgroundColor\":\"#FEF3C7\""));
        assert_eq!(
            serde_json::from_str::<ToolStylePreset>(&tinted_json)
                .expect("roundtrip tinted ToolStylePreset"),
            tinted_style
        );

        // Full v1.0.3/v1.3.5 AppSettings roundtrip with toolStyles + lastCaptureRegion + preferredMicDeviceId
        let mut styles = HashMap::new();
        styles.insert(
            "highlight".to_string(),
            ToolStylePreset {
                color: "#FACC15".to_string(),
                stroke_width: 16.0,
                background_color: None,
            },
        );
        styles.insert("text".to_string(), tinted_style);
        let settings = AppSettings {
            preferred_mic_device_id: Some("mic-usb-01".to_string()),
            show_recording_border: true,
            last_capture_region: Some(LastCaptureRegion {
                display_id: 2,
                region: RectArea {
                    x: 120,
                    y: 80,
                    width: 640,
                    height: 360,
                },
            }),
            tool_styles: styles,
            license_server_url: "https://license.fwpt.cn".to_string(),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&settings).expect("serialize v1.0.3 AppSettings");
        assert!(json.contains("\"preferredMicDeviceId\":\"mic-usb-01\""));
        assert!(json.contains("\"showRecordingBorder\":true"));
        assert!(json.contains("\"excludeSelfFromRecording\":true"));
        assert!(json.contains("\"lastCaptureRegion\""));
        assert!(json.contains("\"toolStyles\""));
        assert!(json.contains("\"licenseServerUrl\":\"https://license.fwpt.cn\""));
        let decoded: AppSettings =
            serde_json::from_str(&json).expect("deserialize v1.0.3 AppSettings");
        assert_eq!(decoded, settings);

        // AudioInputDeviceInfo, AudioLevelPayload, UpdateCheckResult & RepeatLastCapture serde
        let dev = AudioInputDeviceInfo {
            id: "dev_1".to_string(),
            name: "MacBook Pro 麦克风".to_string(),
            is_default: true,
        };
        let dev_json = serde_json::to_string(&dev).expect("serialize AudioInputDeviceInfo");
        assert!(dev_json.contains("\"isDefault\":true"));

        let lvl = AudioLevelPayload {
            mic_level: 0.65,
            system_level: 0.25,
            muted: false,
        };
        let lvl_json = serde_json::to_string(&lvl).expect("serialize AudioLevelPayload");
        assert!(lvl_json.contains("\"micLevel\":"));
        assert!(lvl_json.contains("\"systemLevel\":"));

        let upd = UpdateCheckResult {
            current_version: APP_VERSION.to_string(),
            latest_version: "1.0.4".to_string(),
            has_update: true,
            release_url: "https://fwpt.cn/pinshot.html".to_string(),
            notes: "新版本发布".to_string(),
            checked_at: 1_700_000_000_000,
            ..Default::default()
        };
        let upd_json = serde_json::to_string(&upd).expect("serialize UpdateCheckResult");
        assert!(upd_json.contains("\"hasUpdate\":true"));
        assert_eq!(
            serde_json::to_string(&HotkeyAction::RepeatLastCapture).unwrap(),
            "\"repeat_last_capture\""
        );
    }

    #[test]
    fn v110_account_entitlement_and_lease_dtos_roundtrip_camel_case() {
        let profile = FwptAccountProfile {
            logged_in: true,
            sub: "usr_001".to_string(),
            name: "测试用户".to_string(),
            email: "u@fwpt.cn".to_string(),
            role: "user".to_string(),
            expires_at: 1_800_000_000_000,
        };
        let summary = AccountLicenseSummary {
            license_id: "LIC-2026-ABCD1234".to_string(),
            code_masked: "***1234".to_string(),
            product_id: "cn.fwpt.pinshot.pro.all.lifetime".to_string(),
            tier: EntitlementTier::ProLifetime,
            plan_scope: "all_platforms".to_string(),
            status: "active".to_string(),
            issued_at: 1_765_000_000_000,
            expires_at: 0,
            max_devices: 5,
            active_devices_count: 1,
            remaining_unbinds_30d: 2,
            max_unbinds_30d: 2,
            duration_years: 0,
            duration_days: 0,
            cumulative_years: 3,
            auto_upgraded_to_lifetime: true,
            first_activated_at: 1_765_000_000_000,
            start_on_first_activation: false,
            merged_into_license_id: String::new(),
            devices: vec![AccountDeviceBinding {
                device_id_hash: "a".repeat(64),
                device_id_masked: "***beef".to_string(),
                device_label: "Windows x64 (PC)".to_string(),
                platform: "windows".to_string(),
                activated_at: 1_765_000_000_000,
                last_seen_at: 1_765_000_100_000,
                is_current_device: true,
            }],
        };
        let snap = AccountEntitlementsSnapshot {
            profile,
            licenses: vec![summary],
            entitlement: EntitlementStatus {
                is_pro: true,
                tier: EntitlementTier::ProLifetime,
                plan_scope: "all_platforms".to_string(),
                account_logged_in: true,
                account_id: "usr_001".to_string(),
                account_name: "测试用户".to_string(),
                account_email: "u@fwpt.cn".to_string(),
                bound_devices_count: 1,
                max_devices: 5,
                lease_expires_at: 1_767_592_000_000,
                ..EntitlementStatus::default()
            },
            synced_at: 1_765_000_200_000,
            message: Some("设备数已满，请先解绑旧设备".to_string()),
        };
        let json = serde_json::to_string(&snap).expect("serialize AccountEntitlementsSnapshot");
        assert!(json.contains("\"remainingUnbinds30d\":2"));
        assert!(json.contains("\"maxUnbinds30d\":2"));
        assert!(json.contains("\"activeDevicesCount\":1"));
        assert!(json.contains("\"isCurrentDevice\":true"));
        assert!(json.contains("\"leaseExpiresAt\":1767592000000"));
        assert!(json.contains("\"planScope\":\"all_platforms\""));
        assert!(json.contains("\"accountLoggedIn\":true"));
        assert!(json.contains("\"message\":\"设备数已满，请先解绑旧设备\""));
        let decoded: AccountEntitlementsSnapshot =
            serde_json::from_str(&json).expect("deserialize AccountEntitlementsSnapshot");
        assert_eq!(decoded, snap);

        let hb = LeaseHeartbeatResult {
            refreshed: true,
            revoked: false,
            lease_expires_at: 1_767_592_000_000,
            message: "授权状态已同步刷新".to_string(),
            entitlement: EntitlementStatus::default(),
        };
        let hb_json = serde_json::to_string(&hb).expect("serialize LeaseHeartbeatResult");
        assert!(hb_json.contains("\"leaseExpiresAt\":1767592000000"));
        let hb_dec: LeaseHeartbeatResult =
            serde_json::from_str(&hb_json).expect("deserialize LeaseHeartbeatResult");
        assert_eq!(hb_dec, hb);

        let order = InAppOrderSnapshot {
            order_id: "ORD-20261208-AB12CD".to_string(),
            plan_id: "pro_lifetime".to_string(),
            plan_name: "专业版 · 永久买断".to_string(),
            amount_yuan: "30".to_string(),
            pay_channel: "wechat".to_string(),
            status: "pending".to_string(),
            guest_access_token: "tok_guest_123".to_string(),
            payment_tip: "请备注订单号".to_string(),
            created_at: 1_765_000_000_000,
            expires_at: 1_765_001_800_000,
        };
        let order_json = serde_json::to_string(&order).expect("serialize InAppOrderSnapshot");
        assert!(order_json.contains("\"guestAccessToken\":\"tok_guest_123\""));
        assert!(order_json.contains("\"planId\":\"pro_lifetime\""));
        assert!(order_json.contains("\"amountYuan\":\"30\""));
        let order_dec: InAppOrderSnapshot =
            serde_json::from_str(&order_json).expect("deserialize InAppOrderSnapshot");
        assert_eq!(order_dec, order);

        let order_status = InAppOrderStatusResult {
            order_id: "ORD-20261208-AB12CD".to_string(),
            status: "paid".to_string(),
            paid: true,
            auto_activated: true,
            license_code: "PS-ABCD-EFGH-JKLM-NPQR".to_string(),
            message: "支付已确认，本机已自动解锁专业版".to_string(),
            entitlement: EntitlementStatus::default(),
        };
        let status_json =
            serde_json::to_string(&order_status).expect("serialize InAppOrderStatusResult");
        assert!(status_json.contains("\"autoActivated\":true"));
        assert!(status_json.contains("\"licenseCode\":\"PS-ABCD-EFGH-JKLM-NPQR\""));
        let status_dec: InAppOrderStatusResult =
            serde_json::from_str(&status_json).expect("deserialize InAppOrderStatusResult");
        assert_eq!(status_dec, order_status);
    }

    #[test]
    fn v130_phase2_search_upload_and_guide_dtos_roundtrip_camel_case() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy v1.2.0 settings");
        assert!(legacy.auto_index_history_ocr);
        assert_eq!(legacy.image_upload.provider, ImageUploadProvider::None);
        assert_eq!(legacy.image_upload.region, "auto");
        assert_eq!(legacy.image_upload.path_prefix, "pinshot");
        assert_eq!(legacy.image_upload.custom_form_field, "file");
        assert_eq!(legacy.image_upload.custom_response_path, "data.url");
        assert!(legacy.image_upload.path_style);
        assert_eq!(legacy.image_upload.link_format, UploadLinkFormat::Markdown);
        assert!(!legacy.image_upload.has_secret);

        let upload_cfg = ImageUploadConfig {
            enabled: true,
            provider: ImageUploadProvider::S3Compatible,
            preset_id: "nutstore_webdav".to_string(),
            endpoint: "https://s3.example.com".to_string(),
            bucket: "shots".to_string(),
            region: "ap-shanghai".to_string(),
            path_prefix: "docs/2026".to_string(),
            access_key_or_user: "AKIAEXAMPLE".to_string(),
            public_base_url: "https://cdn.example.com".to_string(),
            custom_form_field: "file".to_string(),
            custom_response_path: "data.url".to_string(),
            custom_header_name: "Authorization".to_string(),
            path_style: false,
            link_format: UploadLinkFormat::Html,
            auto_upload_on_capture: true,
            sync_images: true,
            sync_videos: true,
            sync_clipboard: false,
            auto_sync_videos: false,
            auto_sync_clipboard: false,
            has_secret: true,
        };
        let cfg_json = serde_json::to_string(&upload_cfg).expect("serialize ImageUploadConfig");
        assert!(cfg_json.contains("\"provider\":\"s3_compatible\""));
        assert!(cfg_json.contains("\"accessKeyOrUser\":\"AKIAEXAMPLE\""));
        assert!(cfg_json.contains("\"publicBaseUrl\":\"https://cdn.example.com\""));
        assert!(cfg_json.contains("\"autoUploadOnCapture\":true"));
        assert!(cfg_json.contains("\"hasSecret\":true"));
        let cfg_dec: ImageUploadConfig =
            serde_json::from_str(&cfg_json).expect("deserialize ImageUploadConfig");
        assert_eq!(cfg_dec, upload_cfg);

        let hit = HistorySearchHit {
            item: CaptureHistoryItem {
                id: "hist_1".to_string(),
                frame_id: "hist_1".to_string(),
                file_path: "/tmp/a.png".to_string(),
                title: "部署说明".to_string(),
                kind: CaptureHistoryKind::Screenshot,
                width: 800,
                height: 600,
                created_at: 1_765_000_000_000,
                file_size_bytes: 1024,
                ocr_preview: "启动服务端".to_string(),
                ocr_full_text: "完整文本内容：启动服务端并检查状态".to_string(),
                ocr_indexed: true,
                thumbnail_path: None,
                starred: false,
            },
            score: 50,
            snippet: "…启动服务端并检查状态…".to_string(),
        };
        let hit_json = serde_json::to_string(&hit).expect("serialize HistorySearchHit");
        assert!(hit_json.contains("\"ocrFullText\":\"完整文本内容：启动服务端并检查状态\""));
        assert!(hit_json.contains("\"ocrIndexed\":true"));
        let hit_dec: HistorySearchHit =
            serde_json::from_str(&hit_json).expect("deserialize HistorySearchHit");
        assert_eq!(hit_dec, hit);

        let batch = BatchOcrIndexResult {
            indexed_count: 12,
            skipped_count: 5,
            failed_count: 1,
            total_indexed: 42,
        };
        let batch_json = serde_json::to_string(&batch).expect("serialize BatchOcrIndexResult");
        assert!(batch_json.contains("\"indexedCount\":12"));
        assert!(batch_json.contains("\"totalIndexed\":42"));
        assert_eq!(
            serde_json::from_str::<BatchOcrIndexResult>(&batch_json).unwrap(),
            batch
        );

        let upload_res = ImageUploadResult {
            url: "https://cdn.example.com/pinshot/a.png".to_string(),
            formatted_link: "![a](https://cdn.example.com/pinshot/a.png)".to_string(),
            format: UploadLinkFormat::Markdown,
            copied_to_clipboard: true,
            provider: ImageUploadProvider::Webdav,
            file_name: "a.png".to_string(),
            byte_size: 4096,
        };
        let up_json = serde_json::to_string(&upload_res).expect("serialize ImageUploadResult");
        assert!(up_json.contains("\"formattedLink\":"));
        assert!(up_json.contains("\"copiedToClipboard\":true"));
        assert_eq!(
            serde_json::from_str::<ImageUploadResult>(&up_json).unwrap(),
            upload_res
        );

        let req = OperationGuideRequest {
            title: "新人入职配置手册".to_string(),
            subtitle: "研发团队".to_string(),
            format: OperationGuideFormat::Markdown,
            steps: vec![OperationGuideStepInput {
                history_id: "hist_1".to_string(),
                title: "第一步：安装环境".to_string(),
                note: "点击下一步完成安装".to_string(),
            }],
            upload_images: true,
            target_path: Some("/tmp/guide.md".to_string()),
        };
        let req_json = serde_json::to_string(&req).expect("serialize OperationGuideRequest");
        assert!(req_json.contains("\"uploadImages\":true"));
        assert!(req_json.contains("\"historyId\":\"hist_1\""));
        assert_eq!(
            serde_json::from_str::<OperationGuideRequest>(&req_json).unwrap(),
            req
        );

        let res = OperationGuideResult {
            output_path: "/tmp/guide.md".to_string(),
            format: OperationGuideFormat::Markdown,
            step_count: 1,
            file_size_bytes: 2048,
        };
        let res_json = serde_json::to_string(&res).expect("serialize OperationGuideResult");
        assert!(res_json.contains("\"outputPath\":\"/tmp/guide.md\""));
        assert!(res_json.contains("\"stepCount\":1"));
        assert_eq!(
            serde_json::from_str::<OperationGuideResult>(&res_json).unwrap(),
            res
        );

        assert_eq!(
            serde_json::to_string(&ProFeatureKey::CloudUpload).unwrap(),
            "\"cloud_upload\""
        );
        assert_eq!(
            serde_json::to_string(&ProFeatureKey::GuideExport).unwrap(),
            "\"guide_export\""
        );
    }

    #[test]
    fn v140_multi_year_and_auto_upgrade_entitlement_dtos_roundtrip_and_backcompat() {
        // Legacy v1.3 JSON missing v1.4 fields deserializes with safe defaults
        let legacy_ent: EntitlementStatus =
            serde_json::from_str("{\"isPro\":true,\"tier\":\"pro_yearly\"}")
                .expect("legacy EntitlementStatus");
        assert!(legacy_ent.is_pro);
        assert_eq!(legacy_ent.tier, EntitlementTier::ProYearly);
        assert_eq!(legacy_ent.duration_years, 0);
        assert_eq!(legacy_ent.cumulative_years, 0);
        assert!(!legacy_ent.auto_upgraded_to_lifetime);
        assert_eq!(
            legacy_ent.auto_upgrade_threshold_years,
            AUTO_UPGRADE_LIFETIME_YEARS
        );

        let legacy_lic: AccountLicenseSummary =
            serde_json::from_str("{\"licenseId\":\"LIC-OLD-1\",\"status\":\"active\"}")
                .expect("legacy AccountLicenseSummary");
        assert_eq!(legacy_lic.license_id, "LIC-OLD-1");
        assert_eq!(legacy_lic.duration_years, 0);
        assert_eq!(legacy_lic.duration_days, 0);
        assert_eq!(legacy_lic.cumulative_years, 0);
        assert!(!legacy_lic.auto_upgraded_to_lifetime);
        assert_eq!(legacy_lic.first_activated_at, 0);
        assert!(!legacy_lic.start_on_first_activation);
        assert!(legacy_lic.merged_into_license_id.is_empty());

        // v1.4 camelCase serialization & roundtrip
        let ent = EntitlementStatus {
            is_pro: true,
            tier: EntitlementTier::ProLifetime,
            duration_years: 3,
            cumulative_years: 3,
            auto_upgraded_to_lifetime: true,
            auto_upgrade_threshold_years: AUTO_UPGRADE_LIFETIME_YEARS,
            ..EntitlementStatus::default()
        };
        let ent_json = serde_json::to_string(&ent).expect("serialize v1.4 EntitlementStatus");
        assert!(ent_json.contains("\"durationYears\":3"));
        assert!(ent_json.contains("\"cumulativeYears\":3"));
        assert!(ent_json.contains("\"autoUpgradedToLifetime\":true"));
        assert!(ent_json.contains("\"autoUpgradeThresholdYears\":3"));
        assert_eq!(
            serde_json::from_str::<EntitlementStatus>(&ent_json)
                .expect("roundtrip EntitlementStatus"),
            ent
        );

        let lic = AccountLicenseSummary {
            license_id: "LIC-2026-MULTI".to_string(),
            tier: EntitlementTier::ProYearly,
            status: "unactivated".to_string(),
            duration_years: 2,
            duration_days: 730,
            cumulative_years: 2,
            auto_upgraded_to_lifetime: false,
            first_activated_at: 1_766_000_000_000,
            start_on_first_activation: true,
            merged_into_license_id: "LIC-2026-PRIMARY".to_string(),
            ..AccountLicenseSummary::default()
        };
        let lic_json = serde_json::to_string(&lic).expect("serialize v1.4 AccountLicenseSummary");
        assert!(lic_json.contains("\"durationYears\":2"));
        assert!(lic_json.contains("\"durationDays\":730"));
        assert!(lic_json.contains("\"cumulativeYears\":2"));
        assert!(lic_json.contains("\"autoUpgradedToLifetime\":false"));
        assert!(lic_json.contains("\"firstActivatedAt\":1766000000000"));
        assert!(lic_json.contains("\"startOnFirstActivation\":true"));
        assert!(lic_json.contains("\"mergedIntoLicenseId\":\"LIC-2026-PRIMARY\""));
        assert_eq!(
            serde_json::from_str::<AccountLicenseSummary>(&lic_json)
                .expect("roundtrip AccountLicenseSummary"),
            lic
        );
    }

    #[test]
    fn v150_clipboard_beautify_media_and_shelf_dtos_roundtrip() {
        assert_eq!(
            serde_json::to_string(&ColorCopyFormat::Tailwind).unwrap(),
            "\"tailwind\""
        );
        assert_eq!(
            serde_json::to_string(&AnnotationTool::Loupe).unwrap(),
            "\"loupe\""
        );
        assert_eq!(
            serde_json::to_string(&AnnotationTool::Eraser).unwrap(),
            "\"eraser\""
        );
        assert_eq!(
            serde_json::to_string(&PiiCategory::Amount).unwrap(),
            "\"amount\""
        );
        assert_eq!(
            serde_json::to_string(&VideoTranscodeProfile::Target5MbH264).unwrap(),
            "\"target_5mb_h264\""
        );
        assert_eq!(
            serde_json::to_string(&VideoTranscodeProfile::Target10MbH264).unwrap(),
            "\"target_10mb_h264\""
        );
        assert_eq!(
            serde_json::to_string(&BeautifyAspectRatio::Ratio3x4).unwrap(),
            "\"3:4\""
        );
        assert_eq!(
            serde_json::to_string(&HotkeyAction::PasteStackNext).unwrap(),
            "\"paste_stack_next\""
        );
        assert_eq!(
            serde_json::to_string(&HotkeyAction::ToggleTeleprompter).unwrap(),
            "\"toggle_teleprompter\""
        );
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings v1.5");
        assert_eq!(legacy.history_retention_days, 0);
        assert!(legacy.clipboard_auto_ocr_images);
        assert_eq!(legacy.clipboard_sensitive_auto_burn_secs, 300);
        assert!(!legacy.clipboard_ignored_apps.is_empty());
        assert!(!legacy.hdr_tone_mapping_enabled);
    }

    #[test]
    fn v170_translation_vault_and_sop_dtos_roundtrip() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings v1.7");
        assert!(!legacy.translation_config.enabled);
        assert_eq!(
            legacy.translation_config.provider,
            TranslationProvider::None
        );
        assert_eq!(legacy.translation_config.target_lang, "zh-CN");
        assert!(!legacy.translation_config.has_secret);

        assert_eq!(
            serde_json::to_string(&TranslationProvider::OpenaiCompatible).unwrap(),
            "\"openai_compatible\""
        );
        assert_eq!(
            serde_json::to_string(&TranslationProvider::Deepl).unwrap(),
            "\"deepl\""
        );
        assert_eq!(
            serde_json::to_string(&OperationGuideFormat::LongImage).unwrap(),
            "\"long_image\""
        );
        assert_eq!(
            serde_json::to_string(&SopRecordingStatus::Recording).unwrap(),
            "\"recording\""
        );

        let sop = SopRecorderState {
            status: SopRecordingStatus::Recording,
            session_id: "sop_1".to_string(),
            title: "客户开票 SOP".to_string(),
            step_count: 3,
            elapsed_ms: 4200,
            capture_active_window: true,
            captured_history_ids: vec!["h1".to_string(), "h2".to_string()],
            last_step_title: "点击提交".to_string(),
            status_message: "录制中".to_string(),
        };
        let sop_json = serde_json::to_string(&sop).expect("serialize SopRecorderState");
        assert!(sop_json.contains("\"captureActiveWindow\":true"));
        assert!(sop_json.contains("\"capturedHistoryIds\":[\"h1\",\"h2\"]"));
        assert_eq!(
            serde_json::from_str::<SopRecorderState>(&sop_json).unwrap(),
            sop
        );
    }

    #[test]
    fn v180_split_dock_and_compare_dtos_roundtrip() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings v1.8");
        assert_eq!(legacy.split_dock_config.width_logical, 380);
        assert!(legacy.split_dock_config.reserve_work_area);
        assert!(legacy.split_dock_config.exclude_from_capture);
        assert_eq!(
            serde_json::to_string(&HotkeyAction::ToggleSplitDock).unwrap(),
            "\"toggle_split_dock\""
        );
    }

    #[test]
    fn v190_video_studio_and_recording_dtos_roundtrip() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings v1.9");
        assert_eq!(legacy.recording_workflow_mode, RecordingWorkflowMode::Studio);
        assert!(legacy.recording_auto_zoom);
        assert!(!legacy.camera_bubble.enabled);
        assert!(legacy.camera_bubble.mirrored);
        assert_eq!(
            serde_json::to_string(&HotkeyAction::RecordingMarker).unwrap(),
            "\"recording_marker\""
        );
        let rec: RecordingConfig = serde_json::from_str("{}").expect("legacy RecordingConfig");
        assert_eq!(rec.workflow_mode, RecordingWorkflowMode::Studio);
        assert_eq!(rec.target_kind, RecordingTargetKind::Display);
        assert!(rec.auto_zoom_enabled);
        assert!(!rec.hide_os_cursor_for_studio);
    }

    #[test]
    fn history_title_is_trimmed_collapsed_and_capped() {
        assert_eq!(
            normalize_history_title("  登录页\n 报错   截图 "),
            Some("登录页 报错 截图".to_string())
        );
        assert_eq!(normalize_history_title(" \t\n "), None);
        let long = "字".repeat(500);
        assert_eq!(
            normalize_history_title(&long).map(|t| t.chars().count()),
            Some(MAX_HISTORY_TITLE_CHARS)
        );
    }

    #[test]
    fn legacy_history_items_load_as_not_starred() {
        let raw = r#"{"id":"h1","filePath":"/tmp/a.png","title":"t","kind":"screenshot","width":1,"height":1,"createdAt":1,"fileSizeBytes":1}"#;
        let item: CaptureHistoryItem = serde_json::from_str(raw).expect("legacy history item");
        assert!(!item.starred);
    }

    #[test]
    fn tray_left_click_defaults_to_show_main_and_detects_legacy_settings() {
        assert_eq!(TrayLeftClickAction::default(), TrayLeftClickAction::ShowMain);
        let defaults = AppSettings::default();
        assert_eq!(defaults.tray_left_click_action, TrayLeftClickAction::ShowMain);
        assert!(defaults.tray_left_click_explicit);
        let legacy: AppSettings = serde_json::from_str(r#"{"trayLeftClickAction":"capture"}"#)
            .expect("legacy settings deserialize");
        assert_eq!(legacy.tray_left_click_action, TrayLeftClickAction::Capture);
        assert!(!legacy.tray_left_click_explicit);
    }

    #[test]
    fn history_list_view_drops_only_ocr_full_text() {
        let item = CaptureHistoryItem {
            id: "hist_9".to_string(),
            frame_id: "frame_9".to_string(),
            file_path: "/tmp/b.png".to_string(),
            title: "会议纪要".to_string(),
            kind: CaptureHistoryKind::LongScreenshot,
            width: 1200,
            height: 4000,
            created_at: 1_765_000_000_123,
            file_size_bytes: 2048,
            ocr_preview: "第一段".to_string(),
            ocr_full_text: "第一段……很长的全文".repeat(200),
            ocr_indexed: true,
            thumbnail_path: Some("/tmp/b.jpg".to_string()),
            starred: false,
        };
        let view = item.list_view();
        assert!(view.ocr_full_text.is_empty());
        let expected = CaptureHistoryItem {
            ocr_full_text: String::new(),
            ..item
        };
        assert_eq!(view, expected);
    }

    #[test]
    fn v110_photo_editor_dtos_roundtrip() {
        assert_eq!(PhotoExportFormat::from_extension("JPG"), Some(PhotoExportFormat::Jpeg));
        assert_eq!(PhotoExportFormat::from_extension(".tiff"), Some(PhotoExportFormat::Tiff));
        assert_eq!(PhotoExportFormat::from_extension("heic"), None);
        assert_eq!(PhotoExportFormat::Ico.extension(), "ico");
        assert_eq!(PhotoExportFormat::Pdf.mime_type(), "application/pdf");

        let sess = PhotoEditorSession {
            session_id: "photo_1".to_string(),
            frame_id: "f_1".to_string(),
            source_path: Some("/tmp/IMG_001.HEIC".to_string()),
            file_name: "IMG_001.HEIC".to_string(),
            format_label: "HEIC".to_string(),
            width: 3024,
            height: 4032,
            original_width: 3024,
            original_height: 4032,
            file_size_bytes: 2_450_000,
            exif_orientation: 6,
            can_overwrite_original: false,
            svg_data_url: None,
            siblings: vec![PhotoSiblingEntry {
                path: "/tmp/IMG_001.HEIC".to_string(),
                file_name: "IMG_001.HEIC".to_string(),
                format_label: "HEIC".to_string(),
                file_size_bytes: 2_450_000,
                modified_at_ms: 1_765_000_000_000,
                thumb_token: "pt_001".to_string(),
            }],
            current_sibling_index: 0,
            opened_at: 1_765_000_000_000,
            is_animated: false,
            frame_count: 1,
            frame_delays_ms: Vec::new(),
            raw_media_token: Some("pt_001".to_string()),
            exif: PhotoExifMetadata::default(),
            created_at_ms: 1_765_000_000_000,
            modified_at_ms: 1_765_000_000_000,
            folder_path: Some("/tmp".to_string()),
            document_kind: PhotoDocumentKind::Image,
            multi_page_count: 1,
            pdf_summary: None,
            ofd_document: None,
        };
        let raw = serde_json::to_string(&sess).expect("serialize PhotoEditorSession");
        assert!(raw.contains("\"exifOrientation\":6"));
        assert!(raw.contains("\"canOverwriteOriginal\":false"));
        assert_eq!(serde_json::from_str::<PhotoEditorSession>(&raw).unwrap(), sess);
    }
}
