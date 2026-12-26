/**
 * 瞬贴 PinShot Desktop — Canonical TypeScript DTOs
 * Aligned 1:1 with crates/pinshot-core/src/types.rs (#[serde(rename_all = "camelCase")]).
 */

export const APP_DISPLAY_NAME = '瞬贴 PinShot';
export const APP_IDENTIFIER = 'cn.fwpt.pinshot.desktop';
export const APP_VERSION = '1.18.0';
export const DEVELOPER_LEGAL_ENTITY = 'fwpt.cn';
export const DEVELOPER_ENTITY_ICP = '陕ICP备2026025219号';
export const SUPPORT_EMAIL = 'admin@fwpt.cn';
export const LANDING_PAGE_URL = 'https://fwpt.cn/pinshot.html';
export const PRICING_PAGE_URL = 'https://fwpt.cn/pinshot.html#pricing';
export const PRIVACY_POLICY_URL = 'https://fwpt.cn/pinshot-privacy.html';
export const TERMS_OF_SERVICE_URL = 'https://fwpt.cn/pinshot-terms.html';
export const PRIVACY_POLICY_VERSION = '2.2.0';
export const DEFAULT_LICENSE_SERVER_URL = 'https://fwpt.cn/pinshot-api';
export const DEFAULT_FWPT_AUTH_ISSUER = 'https://fwpt.cn/auth';
export const DEFAULT_FWPT_CLIENT_ID = 'pinshot-desktop';

export const DEFAULT_LIFETIME_PRICE_LABEL = '¥30';
export const DEFAULT_YEARLY_PRICE_LABEL = '¥11 / 年';
export const AUTO_UPGRADE_LIFETIME_YEARS = 3;
export const TRIAL_DURATION_DAYS = 7;
export const DEFAULT_FREE_PIN_LIMIT = 5;
export const DEFAULT_MAX_SCROLL_HEIGHT_PX = 16000;
export const DEFAULT_PIN_GROUP_ID = 'default';
export const FILENAME_TEMPLATE_DEFAULT = 'PinShot_{type}_{yyyyMMdd}_{HHmmss}';

export interface Point2D {
  x: number;
  y: number;
}

export interface RectArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DisplayTargetInfo {
  displayId: number;
  name: string;
  x: number;
  y: number;
  widthPx: number;
  heightPx: number;
  scaleFactor: number;
  isDefault: boolean;
}

export interface WindowSnapRect {
  windowId: number;
  title: string;
  appName: string;
  rect: RectArea;
  zOrder: number;
}

export interface SmartSnapCandidate {
  rect: RectArea;
  confidence: number;
}

export interface PixelColorSample {
  r: number;
  g: number;
  b: number;
  a: number;
  hex: string;
  rgbText: string;
  hslText: string;
}

export interface ColorSwatchItem {
  id: string;
  hex: string;
  rgb: string;
  hsl: string;
  createdAt: number;
}

export type CaptureMode =
  | 'standard'
  | 'window_pick'
  | 'ocr'
  | 'ocr_silent'
  | 'scroll'
  | 'gif_region'
  | 'record_fullscreen'
  | 'record_region'
  | 'qr_scan'
  | 'eyedropper'
  | 're_annotate';

export type RecordingMode = 'fullscreen' | 'region';
export type ColorCopyFormat = 'hex' | 'hex_no_hash' | 'rgb' | 'hsl' | 'tailwind';

export type AspectRatioPreset = 'free' | '16:9' | '4:3' | '1:1' | '3:4' | '9:16';

export interface CaptureSizePreset {
  id: string;
  label: string;
  width: number;
  height: number;
}

export const CAPTURE_SIZE_PRESETS: readonly CaptureSizePreset[] = [
  { id: 'fhd', label: '1920×1080', width: 1920, height: 1080 },
  { id: 'hd', label: '1280×720', width: 1280, height: 720 },
  { id: 'og', label: '1200×630', width: 1200, height: 630 },
  { id: 'sq', label: '1080×1080', width: 1080, height: 1080 },
  { id: 'card', label: '800×600', width: 800, height: 600 },
];

export interface CaptureSessionData {
  sessionId: string;
  frameId: string;
  displayId: number;
  displayOriginX?: number;
  displayOriginY?: number;
  screenWidthPx: number;
  screenHeightPx: number;
  scaleFactor: number;
  mode: CaptureMode;
  windowRects: WindowSnapRect[];
  smartSnapRects: SmartSnapCandidate[];
  createdAt: number;
  sourcePinId?: string;
  availableDisplays?: DisplayTargetInfo[];
}

export interface PinGroupInfo {
  id: string;
  name: string;
  visible: boolean;
  createdAt: number;
}

export interface PinWindowMeta {
  pinId: string;
  windowLabel: string;
  frameId: string;
  x: number;
  y: number;
  width: number;
  height: number;
  originalWidth: number;
  originalHeight: number;
  scale: number;
  opacity: number;
  collapsed: boolean;
  topmost: boolean;
  createdAt: number;
  groupId: string;
  clickThrough: boolean;
  rotationDeg: number;
  flipHorizontal: boolean;
  flipVertical?: boolean;
  grayscale: boolean;
  thumbnailMode?: boolean;
  locked?: boolean;
  isTextCard: boolean;
  cardText?: string;
}

export type ClipboardItemKind = 'text' | 'image' | 'color' | 'link' | 'code';

export type ClipboardTextTransform =
  | 'plain_text'
  | 'pdf_merge_lines'
  | 'json_pretty'
  | 'json_minify'
  | 'remove_empty_lines'
  | 'uppercase'
  | 'lowercase'
  | 'base64_decode'
  | 'base64_encode'
  | 'timestamp_convert';

export interface ClipboardEntry {
  id: string;
  kind: ClipboardItemKind;
  contentHash: string;
  textContent: string;
  previewText: string;
  imagePath?: string | null;
  frameId: string;
  imageWidth: number;
  imageHeight: number;
  byteSize: number;
  charCount: number;
  lineCount: number;
  colorHex?: string | null;
  sourceApp?: string;
  sourceTitle?: string;
  ocrText?: string;
  isSensitive?: boolean;
  sensitiveLabel?: string;
  expiresAt?: number | null;
  pinned: boolean;
  note: string;
  createdAt: number;
  updatedAt: number;
  copyCount: number;
}

export interface ClipboardMonitorStatus {
  enabled: boolean;
  paused: boolean;
  totalItems: number;
  pinnedItems: number;
  maxItems: number;
  queueMode?: boolean;
  queueLength?: number;
  autoBurnSeconds?: number;
}

export interface StagingShelfItem {
  id: string;
  kind: 'image' | 'video' | 'text' | 'file' | string;
  title: string;
  subtitle?: string;
  previewText: string;
  frameId: string;
  filePath: string;
  textContent: string;
  historyId?: string | null;
  clipboardId?: string | null;
  byteSize?: number;
  createdAt: number;
}

export type ImageExportFormat = 'png' | 'jpeg' | 'webp';
export type VideoCodecPreset = 'h264_mp4' | 'h265_mp4';
export type VideoQualityPreset = '720p' | '1080p' | '2k';
export type VideoTranscodeProfile =
  | 'compact720p_h264'
  | 'hevc1080p_h265'
  | 'balanced1080p_h264'
  | 'target_5mb_h264'
  | 'target_10mb_h264'
  | 'ffmpeg_webm_vp9'
  | 'ffmpeg_audio_mp3';

export type RecordingWorkflowMode = 'studio' | 'instant';
export type RecordingTargetKind = 'display' | 'window' | 'region';

export interface RecordableWindowInfo {
  windowId: number;
  title: string;
  appName: string;
  x: number;
  y: number;
  width: number;
  height: number;
  displayId: number;
}

export type CameraBubbleShape = 'circle' | 'rounded' | 'wide';
export type CameraBubbleSize = 'small' | 'medium' | 'large';
export type CameraBubbleCorner = 'bottom_left' | 'bottom_right' | 'top_left' | 'top_right';

export interface CameraBubbleConfig {
  enabled: boolean;
  shape: CameraBubbleShape;
  size: CameraBubbleSize;
  corner: CameraBubbleCorner;
  mirrored: boolean;
  excludeFromCapture: boolean;
  deviceId?: string | null;
}

export interface CursorSample {
  tMs: number;
  x: number;
  y: number;
  pressed: boolean;
}

export interface ClickEvent {
  tMs: number;
  x: number;
  y: number;
  button: string;
}

export interface RecordingMarker {
  id: string;
  tMs: number;
  label: string;
}

export interface RecordingTelemetrySidecar {
  version: number;
  videoWidth: number;
  videoHeight: number;
  durationMs: number;
  fps: number;
  cursorSamples: CursorSample[];
  clicks: ClickEvent[];
  markers: RecordingMarker[];
}

export type StudioAspectRatio = 'auto' | '16_9' | '9_16' | '4_3' | '1_1' | '4_5';
export type StudioBackgroundKind = 'gradient' | 'solid' | 'none';

export interface StudioBackgroundConfig {
  kind: StudioBackgroundKind;
  presetId: string;
  colorStart: string;
  colorEnd: string;
  angleDeg: number;
  paddingPx: number;
  cornerRadiusPx: number;
  shadowStrength: number;
  aspectRatio: StudioAspectRatio;
  showWindowChrome: boolean;
}

export type StudioCursorStyle = 'arrow' | 'ring' | 'spotlight';

export interface StudioCursorConfig {
  enabled: boolean;
  scale: number;
  style: StudioCursorStyle;
  smoothing: number;
  clickRipple: boolean;
  rippleColor: string;
  hideWhenIdle: boolean;
  motionBlur?: number;
}

export interface StudioClipSegment {
  id: string;
  startMs: number;
  endMs: number;
  speed: number;
  muted: boolean;
  deleted: boolean;
}

export interface StudioZoomSegment {
  id: string;
  startMs: number;
  endMs: number;
  scale: number;
  focusX: number;
  focusY: number;
  autoFollow: boolean;
  easingMs: number;
  endFocusX?: number | null;
  endFocusY?: number | null;
  bezierP1X?: number;
  bezierP1Y?: number;
  bezierP2X?: number;
  bezierP2Y?: number;
  motionBlur?: number;
}

export type StudioAnnotationKind =
  | 'arrow'
  | 'rect'
  | 'ellipse'
  | 'highlight'
  | 'blur'
  | 'step_badge'
  | 'text';

export interface StudioAnnotation {
  id: string;
  kind: StudioAnnotationKind;
  startMs: number;
  endMs: number;
  x: number;
  y: number;
  x2: number;
  y2: number;
  color: string;
  strokeWidth: number;
  text: string;
  stepNumber: number;
}

export type StudioCaptionStyle = 'pill' | 'bold_outline' | 'minimal' | 'karaoke';

export interface StudioCaptionCue {
  id: string;
  startMs: number;
  endMs: number;
  text: string;
}

export interface StudioCaptionConfig {
  enabled: boolean;
  style: StudioCaptionStyle;
  fontSizePx: number;
  textColor: string;
  bgColor: string;
  positionY: number;
  cues: StudioCaptionCue[];
}

export type StudioVoiceEqPreset = 'natural' | 'clear_voice' | 'warm_broadcast' | 'bright';

export interface StudioAudioConfig {
  muted: boolean;
  gain: number;
  voiceEq: StudioVoiceEqPreset;
  normalize: boolean;
}

export interface VideoStudioProject {
  version: number;
  videoPath: string;
  sourceWidth: number;
  sourceHeight: number;
  durationMs: number;
  background: StudioBackgroundConfig;
  cursor: StudioCursorConfig;
  segments: StudioClipSegment[];
  zoomSegments: StudioZoomSegment[];
  annotations: StudioAnnotation[];
  captions: StudioCaptionConfig;
  audio: StudioAudioConfig;
  markers: RecordingMarker[];
  telemetry: RecordingTelemetrySidecar;
}

export type StudioExportFormat = 'mp4_h264' | 'mp4_h265' | 'gif';
export type StudioExportResolution = 'source' | '720p' | '1080p' | '4k';

export interface StudioOverlayStamp {
  id: string;
  startMs: number;
  endMs: number;
  x: number;
  y: number;
  width: number;
  height: number;
  pngBase64: string;
}

export interface StudioExportRequest {
  project: VideoStudioProject;
  format: StudioExportFormat;
  resolution: StudioExportResolution;
  fps: number;
  targetPath?: string | null;
  uploadAfter: boolean;
  overlayStamps: StudioOverlayStamp[];
}

export interface StudioExportProgress {
  percent: number;
  stage: string;
  currentFrame: number;
  totalFrames: number;
}

export interface StudioExportResult {
  outputPath: string;
  width: number;
  height: number;
  durationMs: number;
  fileSizeBytes: number;
  uploadedUrl: string;
}

export interface RecordingConfig {
  isRegion: boolean;
  region: RectArea;
  videoWidth: number;
  videoHeight: number;
  frameRate: number;
  videoBitrate: number;
  recordSystemAudio: boolean;
  recordMicrophone: boolean;
  microphoneDeviceId?: string | null;
  showRecordingBorder: boolean;
  excludeSelfFromRecording: boolean;
  displayId: number;
  codecPreset: VideoCodecPreset;
  qualityPreset: VideoQualityPreset;
  countdownSeconds: number;
  workflowMode?: RecordingWorkflowMode;
  targetKind?: RecordingTargetKind;
  targetWindowId?: number | null;
  targetWindowTitle?: string;
  autoZoomEnabled?: boolean;
  hideOsCursorForStudio?: boolean;
}

export interface AudioInputDeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioLevelPayload {
  micLevel: number;
  systemLevel: number;
  muted: boolean;
}

export interface LastCaptureRegion {
  displayId: number;
  region: RectArea;
}

export interface ToolStylePreset {
  color: string;
  strokeWidth: number;
  backgroundColor?: string;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  notes: string;
  checkedAt: number;
  assetUrl?: string;
  assetName?: string;
  assetSize?: number;
}

export type PdfPageSizeMode = 'fit_image' | 'a4_portrait' | 'a4_landscape';

export type RecordingStatus =
  | 'idle'
  | 'countdown'
  | 'preparing'
  | 'recording'
  | 'paused'
  | 'stopping'
  | 'error';

export interface RecordingState {
  status: RecordingStatus;
  elapsedSec: number;
  countdownSec: number;
  config: RecordingConfig;
  outputFilePath: string;
  errorMessage: string;
  startedAt: number;
  markerCount?: number;
}

export interface VideoExportSession {
  videoPath: string;
  coverPath: string;
  coverFrameId: string;
  mediaId: string;
  hasAudio: boolean;
  codecPreset: VideoCodecPreset;
  width: number;
  height: number;
  durationMs: number;
  fileSizeBytes: number;
  createdAt: number;
  transcoding: boolean;
  transcodeProgress: number;
  transcodeLabel: string;
  hasTelemetry?: boolean;
  markerCount?: number;
  studioProjectPath?: string;
}

export interface VideoSegmentRequest {
  videoPath: string;
  startSec: number;
  endSec: number;
  fps: number;
  maxWidthPx: number;
}

export interface VideoTrimSpeedRequest {
  videoPath: string;
  startSec: number;
  endSec: number;
  speedMultiplier: number;
  targetPath?: string;
}

export interface GifRecordingConfig {
  fps: number;
  maxDurationSec: number;
  maxWidthPx: number;
  colorCount: number;
}

export type GifRecordingStatus = 'idle' | 'recording' | 'encoding' | 'completed' | 'failed';

export interface GifRecordingState {
  status: GifRecordingStatus;
  region: RectArea;
  frameCount: number;
  elapsedMs: number;
  estimatedBytes: number;
  outputPath: string;
  statusMessage: string;
}

export type ScrollStitchStatus =
  | 'idle'
  | 'capturing'
  | 'paused'
  | 'stitching'
  | 'completed'
  | 'failed';

export interface ScrollStitchProgress {
  sessionId: string;
  status: ScrollStitchStatus;
  region: RectArea;
  frameCount: number;
  mergedFrames: number;
  outputWidth: number;
  outputHeight: number;
  maxHeightPx: number;
  previewFrameId: string;
  resultFrameId: string;
  statusMessage: string;
  stickyHeaderPx: number;
  stickyFooterPx: number;
  autoScrollActive: boolean;
}

export interface FfmpegDetectedCandidate {
  path: string;
  versionLine: string;
  source: string;
}

export interface FfmpegPluginStatus {
  installed: boolean;
  binaryPath: string;
  version: string;
  sha256: string;
  verified: boolean;
  capabilities: string[];
  detectedSystemCandidates: FfmpegDetectedCandidate[];
  sourceKind: string;
  meetsMinVersion?: boolean;
  minVersionRequired?: string;
}

export interface FfmpegDownloadGuide {
  officialSiteUrl: string;
  platformBuildsUrl: string;
  platformLabel: string;
  minVersion: string;
  recommendedVersion: string;
  autoDownloadSupported: boolean;
  estimatedSizeLabel: string;
  manualHint: string;
}

export interface FfmpegDownloadProgress {
  stage: 'checksum' | 'downloading' | 'verifying' | 'extracting' | 'done' | string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export function createDefaultFfmpegDownloadGuide(): FfmpegDownloadGuide {
  return {
    officialSiteUrl: 'https://ffmpeg.org/download.html',
    platformBuildsUrl: 'https://www.gyan.dev/ffmpeg/builds/',
    platformLabel: '官方正式版静态发布包（含 ffmpeg 与 ffprobe）',
    minVersion: '5.0',
    recommendedVersion: '7.0+',
    autoDownloadSupported: true,
    estimatedSizeLabel: '约 100–120 MB',
    manualHint:
      '访问官网下载正式版压缩包并解压，再点击「指定 ffmpeg 路径」选择 bin/ffmpeg.exe（或 ffmpeg）即可。',
  };
}

export type OcrEngineMode = 'auto' | 'ppocr_v5' | 'native';

export interface OcrLanguageOption {
  code: string;
  label: string;
}

export interface OcrEngineStatus {
  activeMode: OcrEngineMode;
  nativeAvailable: boolean;
  nativeEngineLabel: string;
  nativeLanguages: OcrLanguageOption[];
  preferredLanguage: string;
  enhancePreprocessing: boolean;
  ppocrInstalled: boolean;
  ppocrVersion: string;
  ppocrModelDir: string;
  ppocrDiskBytes: number;
  ppocrPackSizeLabel: string;
  ppocrManifestUrl: string;
  platformPackKey: string;
}

export interface OcrEngineDownloadProgress {
  stage: string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export interface OcrTextBlock {
  id: string;
  text: string;
  bounds: RectArea;
  confidence: number;
}

export interface OcrResultData {
  resultId: string;
  sourceFrameId: string;
  sourceWidth: number;
  sourceHeight: number;
  fullText: string;
  blocks: OcrTextBlock[];
  charCount: number;
  lineCount: number;
  elapsedMs: number;
  engineName: string;
  languageUsed?: string;
  enhancedApplied?: boolean;
  createdAt: number;
}

export type PiiCategory =
  | 'phone'
  | 'id_card'
  | 'bank_card'
  | 'email'
  | 'ipv4'
  | 'api_token'
  | 'amount';

export interface PiiMatchItem {
  category: PiiCategory;
  maskedPreview: string;
  rect: RectArea;
  confidence: number;
}

export type QrPayloadKind = 'url' | 'wifi' | 'email' | 'phone' | 'text';

export interface QrDecodedItem {
  rawValue: string;
  kind: QrPayloadKind;
  scanTypeLabel: string;
  displayTitle: string;
  wifiSsid: string;
  wifiPassword: string;
  safeHttpUrl: string;
}

export interface QrScanResultData {
  items: QrDecodedItem[];
  elapsedMs: number;
  errorMessage: string;
}

export interface BeautifyPreset {
  id: string;
  name: string;
  gradientStart: string;
  gradientEnd: string;
  angleDeg: number;
}

export const DEFAULT_BEAUTIFY_PRESETS: BeautifyPreset[] = [
  { id: 'glacier_blue', name: '冰川蓝', gradientStart: '#38BDF8', gradientEnd: '#2563EB', angleDeg: 135 },
  { id: 'twilight_purple', name: '暮光紫', gradientStart: '#A855F7', gradientEnd: '#4F46E5', angleDeg: 135 },
  { id: 'mint_teal', name: '薄荷青', gradientStart: '#2DD4BF', gradientEnd: '#0D9488', angleDeg: 135 },
  { id: 'warm_sunset', name: '暖阳橙', gradientStart: '#FB923C', gradientEnd: '#F43F5E', angleDeg: 135 },
  { id: 'night_frost', name: '暗夜磨砂', gradientStart: '#1E293B', gradientEnd: '#0F172A', angleDeg: 145 },
  { id: 'minimal_white', name: '极简纯白', gradientStart: '#F8FAFC', gradientEnd: '#E2E8F0', angleDeg: 180 },
  { id: 'aurora_jade', name: '极光翡翠', gradientStart: '#34D399', gradientEnd: '#2563EB', angleDeg: 125 },
  { id: 'cherry_glow', name: '樱桃霞光', gradientStart: '#F472B6', gradientEnd: '#7C3AED', angleDeg: 130 },
  { id: 'amber_sand', name: '琥珀金沙', gradientStart: '#FBBF24', gradientEnd: '#EA580C', angleDeg: 140 },
  { id: 'deep_nebula', name: '深海星云', gradientStart: '#0EA5E9', gradientEnd: '#312E81', angleDeg: 150 },
  { id: 'cloud_paper', name: '雾灰云纸', gradientStart: '#CBD5E1', gradientEnd: '#94A3B8', angleDeg: 160 },
  { id: 'royal_indigo', name: '皇家靛蓝', gradientStart: '#6366F1', gradientEnd: '#0F172A', angleDeg: 135 },
];

export interface WatermarkConfig {
  enabled: boolean;
  text: string;
  opacity: number;
  position: string;
  fontSizePx: number;
}

export type BeautifyAspectRatio = 'auto' | '16:9' | '4:3' | '3:4' | '1:1';
export type BeautifyFrameStyle = 'none' | 'macos_dark' | 'macos_light' | 'minimal_border' | 'glass_frame';
export type BeautifyAlignment = 'center' | 'top' | 'bottom';

export interface BeautifyConfig {
  enabled: boolean;
  presetId: string;
  paddingPx: number;
  cornerRadiusPx: number;
  shadowBlurPx: number;
  showWindowChrome: boolean;
  gradientStart: string;
  gradientEnd: string;
  angleDeg: number;
  aspectRatio?: BeautifyAspectRatio;
  autoEdgeGradient?: boolean;
  insetPx?: number;
  insetColorAuto?: boolean;
  insetColor?: string;
  transparentBg?: boolean;
  solidBgColor?: string;
  frameStyle?: BeautifyFrameStyle;
  alignment?: BeautifyAlignment;
  watermark: WatermarkConfig;
}

export type QuickAccessCorner = 'bottom_left' | 'bottom_right' | 'top_left' | 'top_right';

export interface QuickAccessItem {
  id: string;
  frameId: string;
  historyId: string;
  savedPath: string;
  title: string;
  width: number;
  height: number;
  actionLabel: string;
  formatLabel: string;
  mediaKind?: 'image' | 'video' | 'gif';
  durationSec?: number;
  createdAt: number;
}

export type MultiStitchDirection = 'vertical' | 'horizontal';

export interface MultiStitchOptions {
  direction: MultiStitchDirection;
  gapPx: number;
  paddingPx: number;
  cornerRadiusPx: number;
  backgroundColor: string;
}

export type ProFeatureKey =
  | 'unlimited_pin'
  | 'long_screenshot'
  | 'advanced_annotation'
  | 'offline_ocr'
  | 'screen_record'
  | 'cloud_upload'
  | 'guide_export'
  | 'ai_subtitle_study'
  | 'media_poster_wall'
  | 'pro_video_enhance';

export type EntitlementTier = 'free' | 'pro_trial' | 'pro_yearly' | 'pro_lifetime';

export interface TrialStatus {
  deviceId: string;
  used: boolean;
  active: boolean;
  expired: boolean;
  clockTampered: boolean;
  startedAt: number;
  expiresAt: number;
  lastSeenAt: number;
  remainingMs: number;
}

export interface EntitlementStatus {
  isPro: boolean;
  tier: EntitlementTier;
  activeProductId: string;
  expiresAt: number;
  lastVerifiedAt: number;
  lastSeenAt: number;
  clockTampered: boolean;
  licenseId: string;
  freePinLimit: number;
  verifiedBySignature: boolean;
  trial: TrialStatus;
  leaseExpiresAt: number;
  planScope: string;
  accountLoggedIn: boolean;
  accountId: string;
  accountName: string;
  accountEmail: string;
  boundDevicesCount: number;
  maxDevices: number;
  durationYears: number;
  cumulativeYears: number;
  autoUpgradedToLifetime: boolean;
  autoUpgradeThresholdYears: number;
}

export interface FwptAccountProfile {
  loggedIn: boolean;
  sub: string;
  name: string;
  email: string;
  role: string;
  expiresAt: number;
}

export interface AccountDeviceBinding {
  deviceIdHash: string;
  deviceIdMasked: string;
  deviceLabel: string;
  platform: string;
  activatedAt: number;
  lastSeenAt: number;
  isCurrentDevice: boolean;
}

export interface AccountLicenseSummary {
  licenseId: string;
  codeMasked: string;
  productId: string;
  tier: EntitlementTier;
  planScope: string;
  status: string;
  issuedAt: number;
  expiresAt: number;
  maxDevices: number;
  activeDevicesCount: number;
  remainingUnbinds30d: number;
  maxUnbinds30d: number;
  durationYears?: number;
  durationDays?: number;
  cumulativeYears?: number;
  autoUpgradedToLifetime?: boolean;
  firstActivatedAt?: number;
  startOnFirstActivation?: boolean;
  mergedIntoLicenseId?: string;
  devices: AccountDeviceBinding[];
}

export interface AccountEntitlementsSnapshot {
  profile: FwptAccountProfile;
  licenses: AccountLicenseSummary[];
  entitlement: EntitlementStatus;
  syncedAt: number;
  message?: string;
}

export interface LeaseHeartbeatResult {
  refreshed: boolean;
  revoked: boolean;
  leaseExpiresAt: number;
  message: string;
  entitlement: EntitlementStatus;
}

export interface InAppOrderSnapshot {
  orderId: string;
  planId: string;
  planName: string;
  amountYuan: string;
  payChannel: string;
  status: string;
  guestAccessToken: string;
  paymentTip: string;
  createdAt: number;
  expiresAt: number;
}

export interface InAppOrderStatusResult {
  orderId: string;
  status: string;
  paid: boolean;
  autoActivated: boolean;
  licenseCode: string;
  message: string;
  entitlement: EntitlementStatus;
}

export interface CommercialPlanSpec {
  id: 'pro_yearly' | 'pro_lifetime';
  name: string;
  priceLabel: string;
  priceFen: number;
  tier: 'pro_yearly' | 'pro_lifetime';
  planScope: 'desktop' | 'all_platforms';
  maxDevices: number;
  durationYears?: number;
  autoUpgradeThresholdYears?: number;
  badge?: string;
  featured?: boolean;
  v2UpgradePolicy?: string;
  desc: string;
}

export const COMMERCIAL_PLANS: readonly CommercialPlanSpec[] = [
  {
    id: 'pro_lifetime',
    name: '永久买断版',
    priceLabel: '¥30',
    priceFen: 3000,
    tier: 'pro_lifetime',
    planScope: 'desktop',
    maxDevices: 3,
    durationYears: 0,
    badge: '推荐 · 最划算',
    featured: true,
    v2UpgradePolicy: 'v1.x 永久免费更新 · 未来 v2 大版本老用户享 5 折优惠升级',
    desc: '一次买断永久使用（比连买 3 年立省 ¥3），最多支持 3 台电脑，断网可用 30 天。',
  },
  {
    id: 'pro_yearly',
    name: '按年订阅版',
    priceLabel: '¥11 / 年',
    priceFen: 1100,
    tier: 'pro_yearly',
    planScope: 'desktop',
    maxDevices: 3,
    durationYears: 1,
    autoUpgradeThresholdYears: AUTO_UPGRADE_LIFETIME_YEARS,
    badge: '满 3 年自动永久',
    desc: '每年仅需 ¥11，最多支持 3 台电脑；续费或叠加 1 年/2 年/3 年激活码累计满 3 年自动升级为永久专业版，绝不自动续扣。',
  },
];

export interface FeatureTierSpec {
  featureId: string;
  label: string;
  freeText: string;
  proText: string;
  isFree: boolean;
  proFeatureKey?: ProFeatureKey;
}

export const FEATURE_TIER_MATRIX: FeatureTierSpec[] = [
  {
    featureId: 'basic_capture',
    label: '区域截图与系统窗口吸附截图',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'local_image_open',
    label: '打开 / 拖入本地图片标注',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'common_annotations',
    label: '常用标注（矩形 / 椭圆 / 箭头 / 画笔 / 文字 / 像素标尺）',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'manual_mosaic_blur',
    label: '手动马赛克与模糊打码',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'export_and_download',
    label: '复制 / 导出（PNG / JPEG / WebP）与一键存下载目录',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'color_and_qr',
    label: '独立屏幕取色与色板、离线屏幕扫码',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'pin_windows',
    label: '桌面置顶贴图、侧边分屏停靠栏与双图卷帘对比',
    freeText: '同时 5 张 · 双图对比免费',
    proText: '不限张数 + 分组 / 穿透 / 变换',
    isFree: false,
    proFeatureKey: 'unlimited_pin',
  },
  {
    featureId: 'long_screenshot',
    label: '滚动长截图（自动滚动 + 手动引导）',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'long_screenshot',
  },
  {
    featureId: 'advanced_annotation',
    label: '高级标注（荧光笔 / 步骤序号 / 聚光灯 / 一键美化与水印）',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'advanced_annotation',
  },
  {
    featureId: 'offline_ocr',
    label: '系统原生离线识字与智能敏感信息打码',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'offline_ocr',
  },
  {
    featureId: 'screen_record',
    label: '高清录屏、快速压缩、区域 GIF 与多图拼图',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'screen_record',
  },
  {
    featureId: 'history_ocr_search',
    label: '历史截图文字全文搜索（1,000 条自动索引）',
    freeText: '仅搜标题',
    proText: '按图内文字秒搜',
    isFree: false,
    proFeatureKey: 'offline_ocr',
  },
  {
    featureId: 'cloud_upload',
    label: '自带图床自动上传（一键复制 Markdown / HTML 链接）',
    freeText: '—',
    proText: 'WebDAV / 对象存储 / 自定义接口',
    isFree: false,
    proFeatureKey: 'cloud_upload',
  },
  {
    featureId: 'operation_guide',
    label: '多图与点击录制一键生成图文 SOP 手册（HTML / Markdown / PDF / 长图）',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'guide_export',
  },
  {
    featureId: 'universal_media_playback',
    label: '全格式音视频播放、基础外挂字幕与手势调速 / 逐帧预览',
    freeText: '永久免费',
    proText: '永久免费',
    isFree: true,
  },
  {
    featureId: 'ai_subtitle_study',
    label: '本地离线 AI 语音实时双语字幕、A-B 精听复读与划词查译生词本',
    freeText: '—',
    proText: '完整支持（含 Anki 导出）',
    isFree: false,
    proFeatureKey: 'ai_subtitle_study',
  },
  {
    featureId: 'media_poster_wall',
    label: '云盘 / NAS 刮削海报墙（WebDAV / SMB / Emby / Jellyfin / 网盘）',
    freeText: '—',
    proText: '自动匹配封面、NFO 与外挂字幕',
    isFree: false,
    proFeatureKey: 'media_poster_wall',
  },
  {
    featureId: 'pro_video_enhance',
    label: '轻量 GPU 画质增强（锐化 / 降噪 / HDR 映射）与外挂字体深度渲染',
    freeText: '—',
    proText: '完整支持',
    isFree: false,
    proFeatureKey: 'pro_video_enhance',
  },
];

export type ThemeMode = 'system' | 'light' | 'dark';
export type TrayLeftClickAction = 'capture' | 'show_main';

export type HotkeyAction =
  | 'capture'
  | 'capture_window'
  | 'delay_capture'
  | 'repeat_last_capture'
  | 'pin_clipboard'
  | 'toggle_all_pins'
  | 'toggle_split_dock'
  | 'clipboard_history'
  | 'paste_stack_next'
  | 'toggle_teleprompter'
  | 'scroll_capture'
  | 'ocr_capture'
  | 'capture_text_silent'
  | 'record_screen'
  | 'record_region'
  | 'recording_marker'
  | 'gif_capture'
  | 'toggle_click_through'
  | 'color_picker'
  | 'qr_scan';

export interface HotkeyBinding {
  action: HotkeyAction;
  label: string;
  shortcut: string;
  enabled: boolean;
  conflictMessage: string;
}

export interface HotkeyRegistrationReport {
  action: HotkeyAction;
  shortcut: string;
  registered: boolean;
  conflictMessage?: string;
}

export type ToastPosition = 'bottom_right' | 'bottom_left' | 'top_right' | 'top_left';

export interface CornerToastPayload {
  title: string;
  subtitle: string;
  kind: string;
}

export type ImageUploadProvider = 'none' | 'webdav' | 's3_compatible' | 'custom_http';
export type UploadLinkFormat = 'markdown' | 'html' | 'url';

export interface ImageUploadConfig {
  enabled: boolean;
  provider: ImageUploadProvider;
  presetId?: string;
  endpoint: string;
  bucket: string;
  region: string;
  pathPrefix: string;
  accessKeyOrUser: string;
  publicBaseUrl: string;
  customFormField: string;
  customResponsePath: string;
  customHeaderName: string;
  pathStyle: boolean;
  linkFormat: UploadLinkFormat;
  autoUploadOnCapture: boolean;
  syncImages?: boolean;
  syncVideos?: boolean;
  syncClipboard?: boolean;
  autoSyncVideos?: boolean;
  autoSyncClipboard?: boolean;
  hasSecret: boolean;
}

export interface StorageLocationsConfig {
  imagesDir: string;
  videosDir: string;
  clipboardDir: string;
}

export interface DetectedStorageTarget {
  id: string;
  label: string;
  kind: 'exe_sibling' | 'cloud_sync' | 'nas_mount' | 'system' | string;
  basePath: string;
  recommendedRoot: string;
  available: boolean;
}

export interface StorageOverviewStatus {
  exeSiblingRoot: string;
  isExeSiblingWritable: boolean;
  appDataDir: string;
  effectiveImagesDir: string;
  effectiveVideosDir: string;
  effectiveClipboardDir: string;
  imagesUsingCustom: boolean;
  videosUsingCustom: boolean;
  clipboardUsingCustom: boolean;
  imagesBytes: number;
  imagesCount: number;
  videosBytes: number;
  videosCount: number;
  clipboardBytes: number;
  clipboardCount: number;
  detectedTargets: DetectedStorageTarget[];
}

export interface CloudNasSyncReport {
  imagesUploaded: number;
  videosUploaded: number;
  clipboardEntriesSynced: number;
  clipboardImagesUploaded: number;
  bytesTransferred: number;
  syncedAt: number;
  message: string;
}

export interface CloudNasPreset {
  id: string;
  name: string;
  category: 'nas' | 'cloud_drive' | 'object_storage';
  categoryLabel: string;
  provider: ImageUploadProvider;
  endpointPlaceholder: string;
  defaultEndpoint?: string;
  defaultRegion?: string;
  defaultPathPrefix: string;
  defaultPathStyle: boolean;
  accountLabel: string;
  secretLabel: string;
  hint: string;
}

export const CLOUD_NAS_PRESETS: readonly CloudNasPreset[] = [
  {
    id: 'synology_nas',
    name: '群晖 Synology NAS',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 'webdav',
    endpointPlaceholder: 'https://nas.example.com:5006 或 http://192.168.1.100:5005',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: '群晖 DSM 用户名',
    secretLabel: '群晖账号密码',
    hint: '在群晖套件中心安装并启用「WebDAV Server」（HTTP 默认 5005 / HTTPS 默认 5006），填写共享目录前缀即可直连同步。',
  },
  {
    id: 'fnos_nas',
    name: '飞牛 fnOS NAS',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 'webdav',
    endpointPlaceholder: 'http://192.168.1.100:5005 或 https://fnos.example.com:5006',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: '飞牛 NAS 用户名',
    secretLabel: '飞牛 NAS 密码',
    hint: '在飞牛 fnOS「系统设置 → 文件共享协议 → WebDAV」中开启服务并授权目标文件夹，支持自动建目录同步图片/视频/剪贴板。',
  },
  {
    id: 'qnap_nas',
    name: '威联通 QNAP NAS',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 'webdav',
    endpointPlaceholder: 'https://192.168.1.100:8081/Public 或 http://192.168.1.100:8080/Public',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: 'QNAP 用户名',
    secretLabel: 'QNAP 密码',
    hint: '在 QTS「控制台 → 应用程序 → Web 服务器」启用 WebDAV，并配置共享文件夹的 WebDAV 访问权限。',
  },
  {
    id: 'ugreen_zspace_nas',
    name: '绿联 / 极空间 NAS',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 'webdav',
    endpointPlaceholder: 'http://192.168.1.100:5005 或 https://nas-ip:5006',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: 'NAS 账号',
    secretLabel: 'NAS 密码',
    hint: '在绿联 UGOS Pro / 极空间「文件服务 → WebDAV」中打开开关并复制局域网或内网穿透地址即可直连。',
  },
  {
    id: 'nextcloud_webdav',
    name: 'Nextcloud / ownCloud',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 'webdav',
    endpointPlaceholder: 'https://cloud.example.com/remote.php/dav/files/你的用户名',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: 'Nextcloud 用户名',
    secretLabel: '应用专用密码',
    hint: '建议在 Nextcloud「个人设置 → 安全 → 设备与会话」生成独立应用密码，填写完整 WebDAV 路径。',
  },
  {
    id: 'minio_s3',
    name: '自建 MinIO (S3)',
    category: 'nas',
    categoryLabel: 'NAS 私有云',
    provider: 's3_compatible',
    endpointPlaceholder: 'http://192.168.1.100:9000 或 https://s3.example.com',
    defaultRegion: 'us-east-1',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: true,
    accountLabel: 'MinIO Access Key',
    secretLabel: 'MinIO Secret Key',
    hint: '自建 MinIO 默认启用路径风格（Path-Style），在控制台创建 Bucket 与 Access Key 后即可直接同步大体积录屏与截图。',
  },
  {
    id: 'nutstore_webdav',
    name: '坚果云 Nutstore',
    category: 'cloud_drive',
    categoryLabel: '主流云盘账号',
    provider: 'webdav',
    endpointPlaceholder: 'https://dav.jianguoyun.com/dav',
    defaultEndpoint: 'https://dav.jianguoyun.com/dav',
    defaultPathPrefix: 'PinShot',
    defaultPathStyle: true,
    accountLabel: '坚果云注册邮箱',
    secretLabel: '第三方应用密码',
    hint: '登录坚果云网页版「账户信息 → 安全选项 → 第三方应用管理」添加应用密码（注意不是网页登录密码），程序会自动创建 PinShot 目录。',
  },
  {
    id: 'alist_openlist',
    name: 'Alist / OpenList 全网盘聚合',
    category: 'cloud_drive',
    categoryLabel: '主流云盘账号',
    provider: 'webdav',
    endpointPlaceholder: 'http://127.0.0.1:5244/dav 或 https://alist.example.com/dav',
    defaultPathPrefix: '百度网盘/PinShot',
    defaultPathStyle: true,
    accountLabel: 'Alist / OpenList 用户名',
    secretLabel: 'Alist / OpenList 密码',
    hint: '通过自建 Alist / OpenList 的 /dav 接口可统一写入百度网盘、阿里云盘、夸克网盘、115、OneDrive、天翼云盘等常用网盘账号。',
  },
  {
    id: 'aliyun_oss',
    name: '阿里云 OSS',
    category: 'object_storage',
    categoryLabel: '对象存储',
    provider: 's3_compatible',
    endpointPlaceholder: 'https://oss-cn-hangzhou.aliyuncs.com',
    defaultRegion: 'oss-cn-hangzhou',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: false,
    accountLabel: 'AccessKey ID',
    secretLabel: 'AccessKey Secret',
    hint: '阿里云 OSS 使用虚拟托管域名风格（关闭 Path-Style），推荐创建仅限目标 Bucket 读写权限的 RAM 子账号密钥。',
  },
  {
    id: 'tencent_cos',
    name: '腾讯云 COS',
    category: 'object_storage',
    categoryLabel: '对象存储',
    provider: 's3_compatible',
    endpointPlaceholder: 'https://cos.ap-guangzhou.myqcloud.com',
    defaultRegion: 'ap-guangzhou',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: false,
    accountLabel: 'SecretId',
    secretLabel: 'SecretKey',
    hint: '存储桶名称需包含 APPID（如 pinshot-1250000000），区域填写对应地域标识（如 ap-guangzhou / ap-shanghai）。',
  },
  {
    id: 'huawei_obs',
    name: '华为云 OBS',
    category: 'object_storage',
    categoryLabel: '对象存储',
    provider: 's3_compatible',
    endpointPlaceholder: 'https://obs.cn-south-1.myhuaweicloud.com',
    defaultRegion: 'cn-south-1',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: false,
    accountLabel: 'AK (Access Key)',
    secretLabel: 'SK (Secret Key)',
    hint: '填写对应区域的 OBS Endpoint 与桶名，开启 S3 协议兼容后可高速存储截图、录屏与跨设备剪贴板。',
  },
  {
    id: 'qiniu_kodo',
    name: '七牛云 Kodo (S3)',
    category: 'object_storage',
    categoryLabel: '对象存储',
    provider: 's3_compatible',
    endpointPlaceholder: 'https://s3.cn-east-1.qiniucs.com',
    defaultRegion: 'cn-east-1',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: false,
    accountLabel: 'AccessKey',
    secretLabel: 'SecretKey',
    hint: '使用七牛云 S3 兼容域名（如 s3.cn-east-1.qiniucs.com），如需外链分享请同时填写自定义加速域名。',
  },
  {
    id: 'cloudflare_r2',
    name: 'Cloudflare R2',
    category: 'object_storage',
    categoryLabel: '对象存储',
    provider: 's3_compatible',
    endpointPlaceholder: 'https://<account_id>.r2.cloudflarestorage.com',
    defaultRegion: 'auto',
    defaultPathPrefix: 'pinshot',
    defaultPathStyle: true,
    accountLabel: 'R2 Access Key ID',
    secretLabel: 'R2 Secret Access Key',
    hint: '零出口流量费，Region 保持 auto，启用 Path-Style 并填写绑定的公开自定义域名即可兼作高速个人图床与同步盘。',
  },
];

export interface ImageUploadResult {
  url: string;
  formattedLink: string;
  format: UploadLinkFormat;
  copiedToClipboard: boolean;
  provider: ImageUploadProvider;
  fileName: string;
  byteSize: number;
}

export type OperationGuideFormat = 'html' | 'markdown' | 'pdf' | 'long_image';

export type TranslationProvider = 'none' | 'openai_compatible' | 'deepl';

export interface TranslationConfig {
  enabled: boolean;
  provider: TranslationProvider;
  endpoint: string;
  model: string;
  targetLang: string;
  hasSecret: boolean;
}

export type SplitDockEdge = 'left' | 'right';
export type SplitDockItemKind = 'image' | 'text';

export interface SplitDockItem {
  id: string;
  kind: SplitDockItemKind;
  title: string;
  frameId: string;
  width: number;
  height: number;
  textContent: string;
  createdAt: number;
}

export interface SplitDockConfig {
  edge: SplitDockEdge;
  widthLogical: number;
  reserveWorkArea: boolean;
  excludeFromCapture: boolean;
}

export interface SplitDockState {
  open: boolean;
  collapsed: boolean;
  edge: SplitDockEdge;
  widthLogical: number;
  reserveWorkArea: boolean;
  workAreaReservedActive: boolean;
  excludeFromCapture: boolean;
  displayId: number;
  dockRect: RectArea;
  remainingWorkRect: RectArea;
  items: SplitDockItem[];
}

export type CompareViewMode = 'curtain' | 'side_by_side' | 'onion' | 'diff';

export interface CompareImageSlot {
  label: string;
  frameId: string;
  width: number;
  height: number;
  sourceKind: string;
}

export interface SplitCompareSession {
  left?: CompareImageSlot | null;
  right?: CompareImageSlot | null;
  defaultMode: CompareViewMode;
  updatedAt: number;
}

export interface TranslatedBlockItem {
  id: string;
  sourceText: string;
  translatedText: string;
}

export interface ScreenTranslationResult {
  targetLang: string;
  providerLabel: string;
  items: TranslatedBlockItem[];
  elapsedMs: number;
}

export interface VaultMappingPreview {
  placeholder: string;
  category: string;
  maskedOriginal: string;
}

export interface PrivacyVaultStatus {
  activeMappingCount: number;
  customTerms: string[];
  previews: VaultMappingPreview[];
}

export interface VaultAnonymizeResult {
  maskedText: string;
  replacementCount: number;
  newMappingCount: number;
  status: PrivacyVaultStatus;
}

export interface VaultRestoreResult {
  restoredText: string;
  restoredCount: number;
  status: PrivacyVaultStatus;
}

export type SopRecordingStatus = 'idle' | 'recording' | 'paused' | 'completed';

export interface SopRecorderState {
  status: SopRecordingStatus;
  sessionId: string;
  title: string;
  stepCount: number;
  elapsedMs: number;
  captureActiveWindow: boolean;
  capturedHistoryIds: string[];
  lastStepTitle: string;
  statusMessage: string;
}

export interface OperationGuideStepInput {
  historyId: string;
  title: string;
  note: string;
}

export interface OperationGuideRequest {
  title: string;
  subtitle: string;
  format: OperationGuideFormat;
  steps: OperationGuideStepInput[];
  uploadImages: boolean;
  targetPath?: string | null;
}

export interface OperationGuideResult {
  outputPath: string;
  format: OperationGuideFormat;
  stepCount: number;
  fileSizeBytes: number;
}

export interface AppSettings {
  exportFormat: ImageExportFormat;
  jpegQuality: number;
  autoCopyAfterCapture: boolean;
  autoSaveToHistory: boolean;
  /** Auto-delete screenshot history older than N days (0 = keep forever; recordings/GIFs kept). */
  historyRetentionDays?: number;
  autoSaveToDownloadDir: boolean;
  minimizeToTrayOnClose: boolean;
  launchAtStartup: boolean;
  trayLeftClickAction: TrayLeftClickAction;
  trayLeftClickExplicit?: boolean;
  showMagnifier: boolean;
  playShutterSound: boolean;
  showCornerToast: boolean;
  maxScrollHeightPx: number;
  recordingFps: number;
  recordingWidth: number;
  recordingHeight: number;
  recordingSystemAudio: boolean;
  recordingMicrophone: boolean;
  recordingMode: RecordingMode;
  eyedropperDefaultFormat: ColorCopyFormat;
  preferredMicDeviceId?: string | null;
  showRecordingBorder: boolean;
  excludeSelfFromRecording: boolean;
  lastCaptureRegion?: LastCaptureRegion | null;
  toolStyles: Record<string, ToolStylePreset>;
  licenseServerUrl: string;
  videoCodecPreset: VideoCodecPreset;
  videoQualityPreset: VideoQualityPreset;
  recordCountdownSeconds: number;
  recordCountdownExplicit?: boolean;
  filenameTemplate: string;
  defaultPinOpacity: number;
  defaultDelaySeconds: number;
  gifFps: number;
  gifMaxDurationSec: number;
  enableSmartSnap: boolean;
  rightClickExitsCapture: boolean;
  themeMode: ThemeMode;
  selectedDisplayId: number;
  onboardingCompleted: boolean;
  completedCaptureCount: number;
  ratingPromptDismissed: boolean;
  hotkeys: HotkeyBinding[];
  beautifyConfig: BeautifyConfig;
  autoIndexHistoryOcr: boolean;
  imageUpload: ImageUploadConfig;
  storageLocations?: StorageLocationsConfig;
  clipboardHistoryEnabled: boolean;
  clipboardMaxItems: number;
  clipboardCaptureImages: boolean;
  clipboardAutoOcrImages?: boolean;
  clipboardSensitiveAutoBurnSecs?: number;
  clipboardIgnoredApps?: string[];
  hdrToneMappingEnabled?: boolean;
  showCrosshairGuides: boolean;
  ocrEngineMode?: OcrEngineMode;
  ocrPreferredLanguage?: string;
  ocrEnhancePreprocessing?: boolean;
  translationConfig?: TranslationConfig;
  splitDockConfig?: SplitDockConfig;
  autoCheckUpdates?: boolean;
  skippedUpdateVersion?: string;
  recordingWorkflowMode?: RecordingWorkflowMode;
  recordingAutoZoom?: boolean;
  cameraBubble?: CameraBubbleConfig;
  showQuickAccessOverlay?: boolean;
  quickAccessCorner?: QuickAccessCorner;
  quickAccessAutoDismissSec?: number;
  autoHideDesktopIconsOnCapture?: boolean;
  windowCaptureShadowPadding?: boolean;
  ocrSilentMergeLines?: boolean;
  autoCleanWallpaperOnCapture?: boolean;
  cleanWallpaperColor?: string;
  autoEnableDndOnRecord?: boolean;
  recordingShowKeystrokes?: boolean;
  recordingHighlightClicks?: boolean;
}

export type CaptureHistoryKind =
  | 'screenshot'
  | 'long_screenshot'
  | 'gif'
  | 'ocr'
  | 'recording';

export interface CaptureHistoryItem {
  id: string;
  frameId: string;
  filePath: string;
  title: string;
  kind: CaptureHistoryKind;
  width: number;
  height: number;
  createdAt: number;
  fileSizeBytes: number;
  ocrPreview: string;
  /**
   * Always empty in `listHistory()` / `searchHistory()` results: the full OCR text stays in the
   * backend (search matches it there and returns a snippet) so list refreshes stay small.
   */
  ocrFullText?: string;
  ocrIndexed?: boolean;
  thumbnailPath?: string;
  /** Starred records are kept by auto-cleanup, the 1,000-item cap and "clear history". */
  starred?: boolean;
}

export interface HistoryExportResult {
  exported: number;
  failed: number;
  targetDir: string;
}

export interface HistorySearchHit {
  item: CaptureHistoryItem;
  score: number;
  snippet: string;
}

export interface BatchOcrIndexResult {
  indexedCount: number;
  skippedCount: number;
  failedCount: number;
  totalIndexed: number;
}

export interface LocalFunnelMetrics {
  paywallViews: number;
  trialStarts: number;
  trialConversions: number;
  purchaseAttempts: number;
  purchaseSuccesses: number;
  featureGateHits: Record<string, number>;
  updatedAt: number;
}

export interface PrivacyConsentState {
  accepted: boolean;
  version: string;
  acceptedAt: number;
}

export function createDefaultCameraBubbleConfig(): CameraBubbleConfig {
  return {
    enabled: false,
    shape: 'circle',
    size: 'medium',
    corner: 'bottom_left',
    mirrored: true,
    excludeFromCapture: false,
    deviceId: null,
  };
}

export function createDefaultTranslationConfig(): TranslationConfig {
  return {
    enabled: false,
    provider: 'none',
    endpoint: 'http://127.0.0.1:11434/v1',
    model: 'qwen2.5:7b',
    targetLang: 'zh-CN',
    hasSecret: false,
  };
}

export function createDefaultSplitDockConfig(): SplitDockConfig {
  return {
    edge: 'right',
    widthLogical: 380,
    reserveWorkArea: true,
    excludeFromCapture: true,
  };
}

export function createDefaultSplitDockState(): SplitDockState {
  return {
    open: false,
    collapsed: false,
    edge: 'right',
    widthLogical: 380,
    reserveWorkArea: true,
    workAreaReservedActive: false,
    excludeFromCapture: true,
    displayId: 0,
    dockRect: { x: 0, y: 0, width: 0, height: 0 },
    remainingWorkRect: { x: 0, y: 0, width: 0, height: 0 },
    items: [],
  };
}

export function createDefaultStorageLocationsConfig(): StorageLocationsConfig {
  return {
    imagesDir: '',
    videosDir: '',
    clipboardDir: '',
  };
}

export function createDefaultStorageOverviewStatus(): StorageOverviewStatus {
  return {
    exeSiblingRoot: '',
    isExeSiblingWritable: true,
    appDataDir: '',
    effectiveImagesDir: '',
    effectiveVideosDir: '',
    effectiveClipboardDir: '',
    imagesUsingCustom: false,
    videosUsingCustom: false,
    clipboardUsingCustom: false,
    imagesBytes: 0,
    imagesCount: 0,
    videosBytes: 0,
    videosCount: 0,
    clipboardBytes: 0,
    clipboardCount: 0,
    detectedTargets: [],
  };
}

export function createDefaultImageUploadConfig(): ImageUploadConfig {
  return {
    enabled: false,
    provider: 'none',
    presetId: '',
    endpoint: '',
    bucket: '',
    region: 'auto',
    pathPrefix: 'pinshot',
    accessKeyOrUser: '',
    publicBaseUrl: '',
    customFormField: 'file',
    customResponsePath: 'data.url',
    customHeaderName: '',
    pathStyle: true,
    linkFormat: 'markdown',
    autoUploadOnCapture: false,
    syncImages: true,
    syncVideos: false,
    syncClipboard: false,
    autoSyncVideos: false,
    autoSyncClipboard: false,
    hasSecret: false,
  };
}

export function createDefaultBeautifyConfig(): BeautifyConfig {
  return {
    enabled: false,
    presetId: 'glacier_blue',
    paddingPx: 48,
    cornerRadiusPx: 14,
    shadowBlurPx: 28,
    showWindowChrome: true,
    gradientStart: '#38BDF8',
    gradientEnd: '#2563EB',
    angleDeg: 135,
    aspectRatio: 'auto',
    autoEdgeGradient: false,
    insetPx: 0,
    insetColorAuto: true,
    insetColor: '',
    transparentBg: false,
    solidBgColor: '',
    frameStyle: 'macos_dark',
    alignment: 'center',
    watermark: {
      enabled: false,
      text: '瞬贴 PinShot · 内部参考',
      opacity: 0.28,
      position: 'bottom_right',
      fontSizePx: 18,
    },
  };
}

export const DEFAULT_CLIPBOARD_IGNORED_APPS: readonly string[] = [
  '1password',
  'bitwarden',
  'keepass',
  'keepassxc',
  'enpass',
  'lastpass',
  'dashlane',
  'keychain access',
  '钥匙串访问',
];

export const DEFAULT_HOTKEYS: readonly HotkeyBinding[] = [
  { action: 'capture', label: '区域截图', shortcut: 'F1', enabled: true, conflictMessage: '' },
  { action: 'capture_window', label: '单窗口截图（透明阴影）', shortcut: 'Alt+F1', enabled: true, conflictMessage: '' },
  { action: 'delay_capture', label: '延时截图', shortcut: 'CommandOrControl+F1', enabled: true, conflictMessage: '' },
  { action: 'repeat_last_capture', label: '重复上次选区', shortcut: 'CommandOrControl+Alt+R', enabled: true, conflictMessage: '' },
  { action: 'pin_clipboard', label: '剪贴板贴图', shortcut: 'F3', enabled: true, conflictMessage: '' },
  { action: 'toggle_all_pins', label: '隐藏/显示全部贴图', shortcut: 'Shift+F3', enabled: true, conflictMessage: '' },
  { action: 'toggle_split_dock', label: '侧边分屏停靠栏', shortcut: 'CommandOrControl+Shift+D', enabled: true, conflictMessage: '' },
  { action: 'clipboard_history', label: '剪贴板历史', shortcut: 'CommandOrControl+Shift+V', enabled: true, conflictMessage: '' },
  { action: 'paste_stack_next', label: '队列粘贴下一条', shortcut: 'CommandOrControl+Alt+V', enabled: true, conflictMessage: '' },
  { action: 'toggle_teleprompter', label: '录屏隐形提词器', shortcut: 'CommandOrControl+Shift+P', enabled: true, conflictMessage: '' },
  { action: 'scroll_capture', label: '滚动长截图', shortcut: 'CommandOrControl+Shift+L', enabled: true, conflictMessage: '' },
  { action: 'ocr_capture', label: '离线 OCR 识字', shortcut: 'CommandOrControl+Shift+O', enabled: true, conflictMessage: '' },
  { action: 'capture_text_silent', label: '极速静默识字（直抄剪贴板）', shortcut: 'Alt+Shift+O', enabled: true, conflictMessage: '' },
  { action: 'record_screen', label: '全屏录屏（开始/停止）', shortcut: 'CommandOrControl+Shift+R', enabled: true, conflictMessage: '' },
  { action: 'record_region', label: '区域录屏', shortcut: 'Alt+Shift+R', enabled: true, conflictMessage: '' },
  { action: 'recording_marker', label: '录屏实时打点标记', shortcut: 'CommandOrControl+Shift+M', enabled: true, conflictMessage: '' },
  { action: 'gif_capture', label: '区域 GIF 动图', shortcut: 'CommandOrControl+Shift+G', enabled: true, conflictMessage: '' },
  { action: 'toggle_click_through', label: '解除贴图鼠标穿透', shortcut: 'CommandOrControl+Shift+T', enabled: true, conflictMessage: '' },
  { action: 'color_picker', label: '屏幕取色器', shortcut: 'CommandOrControl+Shift+C', enabled: true, conflictMessage: '' },
  { action: 'qr_scan', label: '离线屏幕扫码', shortcut: 'CommandOrControl+Shift+Q', enabled: true, conflictMessage: '' },
];

export function createDefaultAppSettings(): AppSettings {
  return {
    exportFormat: 'png',
    jpegQuality: 92,
    autoCopyAfterCapture: true,
    autoSaveToHistory: true,
    historyRetentionDays: 0,
    autoSaveToDownloadDir: false,
    minimizeToTrayOnClose: true,
    launchAtStartup: false,
    trayLeftClickAction: 'show_main',
    trayLeftClickExplicit: true,
    showMagnifier: true,
    playShutterSound: true,
    showCornerToast: true,
    maxScrollHeightPx: DEFAULT_MAX_SCROLL_HEIGHT_PX,
    recordingFps: 30,
    recordingWidth: 1920,
    recordingHeight: 1080,
    recordingSystemAudio: true,
    recordingMicrophone: false,
    recordingMode: 'fullscreen',
    eyedropperDefaultFormat: 'hex',
    preferredMicDeviceId: null,
    showRecordingBorder: true,
    excludeSelfFromRecording: true,
    lastCaptureRegion: null,
    toolStyles: {},
    licenseServerUrl: DEFAULT_LICENSE_SERVER_URL,
    videoCodecPreset: 'h264_mp4',
    videoQualityPreset: '1080p',
    recordCountdownSeconds: 0,
    recordCountdownExplicit: true,
    filenameTemplate: FILENAME_TEMPLATE_DEFAULT,
    defaultPinOpacity: 1.0,
    defaultDelaySeconds: 3,
    gifFps: 10,
    gifMaxDurationSec: 20,
    enableSmartSnap: true,
    rightClickExitsCapture: true,
    themeMode: 'system',
    selectedDisplayId: -1,
    onboardingCompleted: false,
    completedCaptureCount: 0,
    ratingPromptDismissed: false,
    hotkeys: DEFAULT_HOTKEYS.map((h) => ({ ...h })),
    beautifyConfig: createDefaultBeautifyConfig(),
    autoIndexHistoryOcr: true,
    imageUpload: createDefaultImageUploadConfig(),
    storageLocations: createDefaultStorageLocationsConfig(),
    clipboardHistoryEnabled: true,
    clipboardMaxItems: 200,
    clipboardCaptureImages: true,
    clipboardAutoOcrImages: true,
    clipboardSensitiveAutoBurnSecs: 300,
    clipboardIgnoredApps: [...DEFAULT_CLIPBOARD_IGNORED_APPS],
    hdrToneMappingEnabled: false,
    showCrosshairGuides: true,
    ocrEngineMode: 'auto',
    ocrPreferredLanguage: 'auto',
    ocrEnhancePreprocessing: true,
    translationConfig: createDefaultTranslationConfig(),
    splitDockConfig: createDefaultSplitDockConfig(),
    autoCheckUpdates: true,
    skippedUpdateVersion: '',
    recordingWorkflowMode: 'studio',
    recordingAutoZoom: true,
    cameraBubble: createDefaultCameraBubbleConfig(),
    showQuickAccessOverlay: true,
    quickAccessCorner: 'bottom_left',
    quickAccessAutoDismissSec: 8,
    autoHideDesktopIconsOnCapture: false,
    windowCaptureShadowPadding: true,
    ocrSilentMergeLines: true,
    autoCleanWallpaperOnCapture: false,
    cleanWallpaperColor: '#0F172A',
    autoEnableDndOnRecord: false,
    recordingShowKeystrokes: false,
    recordingHighlightClicks: true,
  };
}

export function createDefaultOcrEngineStatus(): OcrEngineStatus {
  return {
    activeMode: 'auto',
    nativeAvailable: true,
    nativeEngineLabel: '系统原生离线 OCR（0-MB 增强版）',
    nativeLanguages: [
      { code: 'auto', label: '自动（系统首选语言）' },
      { code: 'zh-Hans', label: '简体中文' },
      { code: 'en-US', label: 'English (US)' },
    ],
    preferredLanguage: 'auto',
    enhancePreprocessing: true,
    ppocrInstalled: false,
    ppocrVersion: '',
    ppocrModelDir: '',
    ppocrDiskBytes: 0,
    ppocrPackSizeLabel: '22.9 MB',
    ppocrManifestUrl: 'https://fwpt.cn/downloads/pinshot-ocr/manifest.json',
    platformPackKey: 'windows-x64',
  };
}

export function createDefaultEntitlementStatus(): EntitlementStatus {
  return {
    isPro: false,
    tier: 'free',
    activeProductId: '',
    expiresAt: 0,
    lastVerifiedAt: 0,
    lastSeenAt: 0,
    clockTampered: false,
    licenseId: '',
    freePinLimit: DEFAULT_FREE_PIN_LIMIT,
    verifiedBySignature: false,
    trial: {
      deviceId: '',
      used: false,
      active: false,
      expired: false,
      clockTampered: false,
      startedAt: 0,
      expiresAt: 0,
      lastSeenAt: 0,
      remainingMs: 0,
    },
    leaseExpiresAt: 0,
    planScope: 'desktop',
    accountLoggedIn: false,
    accountId: '',
    accountName: '',
    accountEmail: '',
    boundDevicesCount: 0,
    maxDevices: 0,
    durationYears: 0,
    cumulativeYears: 0,
    autoUpgradedToLifetime: false,
    autoUpgradeThresholdYears: AUTO_UPGRADE_LIFETIME_YEARS,
  };
}

export function createDefaultFwptAccountProfile(): FwptAccountProfile {
  return {
    loggedIn: false,
    sub: '',
    name: '',
    email: '',
    role: '',
    expiresAt: 0,
  };
}

export function buildPlanCheckoutUrl(planId: string, baseUrl: string = PRICING_PAGE_URL): string {
  const [withoutHash, hash = ''] = baseUrl.split('#');
  const sep = withoutHash.includes('?') ? '&' : '?';
  return `${withoutHash}${sep}plan=${encodeURIComponent(planId)}${hash ? `#${hash}` : ''}`;
}

export function formatEpochDate(epochMs: number): string {
  if (!Number.isFinite(epochMs) || epochMs <= 0) return '—';
  const d = new Date(epochMs);
  const pad = (n: number): string => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatDurationMmSs(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  const mm = String(Math.floor(safe / 60)).padStart(2, '0');
  const ss = String(safe % 60).padStart(2, '0');
  return `${mm}:${ss}`;
}

export function formatTrialRemainingText(remainingMs: number): string {
  if (!Number.isFinite(remainingMs) || remainingMs <= 0) {
    return '不足 1 小时';
  }
  const totalHours = Math.ceil(remainingMs / (60 * 60 * 1000));
  const days = Math.floor(totalHours / 24);
  const hours = totalHours % 24;
  if (days > 0 && hours > 0) {
    return `${days} 天 ${hours} 小时`;
  }
  if (days > 0) {
    return `${days} 天`;
  }
  return `${Math.max(1, hours)} 小时`;
}

export function previewFilenameTemplate(template: string, typeTag: string = 'shot'): string {
  const now = new Date();
  const pad = (n: number): string => String(n).padStart(2, '0');
  const base = (template.trim() || FILENAME_TEMPLATE_DEFAULT)
    .replaceAll('{type}', typeTag)
    .replaceAll('{yyyyMMdd}', `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}`)
    .replaceAll('{HHmmss}', `${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`)
    .replaceAll('{yyyy}', String(now.getFullYear()))
    .replaceAll('{MM}', pad(now.getMonth() + 1))
    .replaceAll('{dd}', pad(now.getDate()))
    .replaceAll('{HH}', pad(now.getHours()))
    .replaceAll('{mm}', pad(now.getMinutes()))
    .replaceAll('{ss}', pad(now.getSeconds()))
    .replaceAll('{seq}', '001')
    .replace(/[\\/:*?"<>|]/g, '_');
  return base.length > 0 ? base : 'PinShot_shot';
}

export interface FwptFeedbackInput {
  category: 'bug' | 'feature' | 'ux' | 'license' | 'other';
  rating: number;
  title: string;
  content: string;
  contact: string;
  includeDiagnostics: boolean;
  diagnosticsSummary?: Record<string, unknown>;
}

export interface FwptFeedbackTicket {
  id: number;
  ticket_no: string;
  app_key: string;
  app_name: string;
  category: string;
  rating: number;
  title: string;
  content: string;
  status: string;
  admin_reply: string;
  replied_at: string;
  user_read: boolean;
  created_at: string;
}

export interface FwptFeedbackMineResponse {
  items: FwptFeedbackTicket[];
  unread_count: number;
}

// ---------- Universal Photo Editor Studio DTOs ----------

export type PhotoExportFormat = 'png' | 'jpeg' | 'webp' | 'bmp' | 'tiff' | 'ico' | 'pdf';

export const SUPPORTED_PHOTO_EXTENSIONS: readonly string[] = [
  'png',
  'jpg',
  'jpeg',
  'jpe',
  'jfif',
  'webp',
  'bmp',
  'dib',
  'gif',
  'tif',
  'tiff',
  'ico',
  'cur',
  'heic',
  'heif',
  'hif',
  'avif',
  'svg',
  'tga',
  'pnm',
  'ppm',
  'pgm',
  'pbm',
  'pam',
  'qoi',
  'dds',
  'hdr',
  'ff',
  'psd',
  'dng',
  'cr2',
  'cr3',
  'nef',
  'nrw',
  'arw',
  'raf',
  'orf',
  'rw2',
  'pef',
  'srw',
  'jxr',
  'wdp',
  'hdp',
  'jp2',
  'j2k',
  'exr',
  'icns',
  'dxf',
  'dwg',
  'eps',
  'ai',
];

export interface PhotoExifMetadata {
  hasExif: boolean;
  cameraMake: string;
  cameraModel: string;
  lensModel: string;
  dateTaken: string;
  exposureTime: string;
  fNumber: string;
  iso: number | null;
  focalLength: string;
  focalLength35mm: string;
  exposureBias: string;
  flash: string;
  whiteBalance: string;
  meteringMode: string;
  colorSpace: string;
  software: string;
  dpiX: number | null;
  dpiY: number | null;
  gpsLat: number | null;
  gpsLon: number | null;
}

export interface PhotoSiblingEntry {
  path: string;
  fileName: string;
  formatLabel: string;
  fileSizeBytes: number;
  modifiedAtMs: number;
  thumbToken: string;
}

export type PhotoDocumentKind = 'image' | 'pdf' | 'ofd';

export interface PdfDocumentSummary {
  pageCount: number;
  pdfVersion: string;
  title: string;
  author: string;
  creator: string;
  embeddedImageCount: number;
}

export interface OfdTextRun {
  xMm: number;
  yMm: number;
  sizeMm: number;
  color: string;
  text: string;
}

export interface OfdVectorLine {
  x1Mm: number;
  y1Mm: number;
  x2Mm: number;
  y2Mm: number;
  lineWidthMm: number;
  color: string;
}

export interface OfdImagePlacement {
  xMm: number;
  yMm: number;
  wMm: number;
  hMm: number;
  dataUrl: string;
}

export interface OfdPageData {
  pageIndex: number;
  widthMm: number;
  heightMm: number;
  texts: OfdTextRun[];
  lines: OfdVectorLine[];
  images: OfdImagePlacement[];
}

export interface OfdDocumentData {
  title: string;
  creator: string;
  pageCount: number;
  pages: OfdPageData[];
}

export interface PhotoDuplicateItem {
  path: string;
  fileName: string;
  width: number;
  height: number;
  fileSizeBytes: number;
  thumbToken: string;
  recommendedKeep: boolean;
}

export interface PhotoDuplicateGroup {
  groupId: string;
  exactMatch: boolean;
  similarityPct: number;
  items: PhotoDuplicateItem[];
}

export interface PhotoDuplicateScanResult {
  scannedCount: number;
  duplicateGroups: PhotoDuplicateGroup[];
  reclaimableBytes: number;
}

export interface PhotoEditorSession {
  sessionId: string;
  frameId: string;
  sourcePath: string | null;
  fileName: string;
  formatLabel: string;
  width: number;
  height: number;
  originalWidth: number;
  originalHeight: number;
  fileSizeBytes: number;
  exifOrientation: number;
  canOverwriteOriginal: boolean;
  svgDataUrl: string | null;
  siblings: PhotoSiblingEntry[];
  currentSiblingIndex: number;
  openedAt: number;
  isAnimated: boolean;
  frameCount: number;
  frameDelaysMs: number[];
  rawMediaToken: string | null;
  exif: PhotoExifMetadata;
  createdAtMs: number;
  modifiedAtMs: number;
  folderPath: string | null;
  documentKind?: PhotoDocumentKind;
  multiPageCount?: number;
  pdfSummary?: PdfDocumentSummary | null;
  ofdDocument?: OfdDocumentData | null;
}

export type PhotoBatchMode =
  | 'convert_resize'
  | 'stitch_vertical'
  | 'stitch_horizontal'
  | 'collage_grid'
  | 'merge_pdf'
  | 'make_gif';

export type PhotoBatchResizeMode = 'original' | 'percent' | 'fit_long_edge' | 'exact';

export interface PhotoBatchRequest {
  sourcePaths: string[];
  targetDir: string;
  mode: PhotoBatchMode;
  format: PhotoExportFormat;
  quality: number;
  resizeMode: PhotoBatchResizeMode;
  resizePercent: number;
  resizeWidth: number;
  resizeHeight: number;
  renameEnabled: boolean;
  renamePrefix: string;
  renameStartIndex: number;
  renamePadDigits: number;
  stitchGapPx: number;
  pdfPageSize: PdfPageSizeMode;
  targetMaxKb?: number;
  watermarkText?: string;
  watermarkPosition?: string;
  watermarkOpacity?: number;
  collageTemplate?: string;
  collageBgColor?: string;
  collageCornerRadius?: number;
  gifFps?: number;
  gifMaxWidth?: number;
  cropAspectRatio?: string;
  logoWatermarkPath?: string;
  logoWatermarkPosition?: string;
  logoWatermarkScalePct?: number;
  logoWatermarkOpacity?: number;
}

export interface PhotoBatchItemResult {
  sourcePath: string;
  outputPath: string;
  success: boolean;
  error: string;
  outputBytes: number;
}

export interface PhotoBatchResult {
  targetDir: string;
  total: number;
  succeeded: number;
  failed: number;
  totalOutputBytes: number;
  combinedOutputPath: string | null;
  items: PhotoBatchItemResult[];
}

// ============================================================================
// v1.12.0 Universal Video/Audio Player, Offline Whisper AI Bilingual Subtitles,
// Cloud Drive / NAS Poster Wall & Pro GPU Video Enhancement DTOs
// ============================================================================

export const ALL_PLAYABLE_MEDIA_EXTENSIONS: readonly string[] = [
  // Video
  'mp4', 'm4v', 'mkv', 'webm', 'mov', 'avi', 'wmv', 'flv', 'f4v', 'rm', 'rmvb',
  'ts', 'm2ts', 'mts', 'mpg', 'mpeg', 'vob', 'ogv', '3gp', '3g2', 'asf', 'mxf',
  // Audio
  'mp3', 'flac', 'wav', 'm4a', 'aac', 'ogg', 'oga', 'opus', 'wma', 'ape', 'alac',
  'aiff', 'aif', 'ac3', 'eac3', 'dts', 'mka', 'wv', 'dsf', 'dff', 'amr', 'caf',
];

export const ALL_SUBTITLE_FILE_EXTENSIONS: readonly string[] = [
  'srt', 'vtt', 'ass', 'ssa', 'lrc', 'sub', 'sbv', 'ttml',
];

export const ALL_FONT_FILE_EXTENSIONS: readonly string[] = [
  'ttf', 'otf', 'woff', 'woff2', 'ttc',
];

export type MediaAssetKind = 'video' | 'audio' | 'subtitle' | 'font' | 'image' | 'unknown';
export type PlaybackStrategy = 'direct_native' | 'ffmpeg_remux' | 'ffmpeg_transcode';
export type ScrapedMediaType = 'movie' | 'tv_episode' | 'course' | 'music' | 'video';
export type MediaSourceKind =
  | 'local_folder'
  | 'web_dav'
  | 'smb'
  | 'emby'
  | 'jellyfin'
  | 'cloud_alist'
  | 'aliyun_drive'
  | 'baidu_netdisk'
  | 'quark_drive'
  | 'one_drive';

export interface ProbedAudioTrack {
  streamIndex: number;
  audioOrdinal: number;
  codec: string;
  language: string;
  title: string;
  channels: number;
  sampleRate: number;
}

export interface ProbedEmbeddedSubtitle {
  streamIndex: number;
  subOrdinal: number;
  codec: string;
  language: string;
  title: string;
  isTextBased: boolean;
}

export interface MediaSidecarTrack {
  id: string;
  label: string;
  language: string;
  format: string;
  pathOrUrl: string;
  isRemote: boolean;
  sourceId: string;
}

export interface RegisteredFontAsset {
  id: string;
  familyName: string;
  fileName: string;
  fontUrl: string;
}

export interface MediaPlayerSession {
  sessionId: string;
  ticketId: string;
  posterItemId: string;
  title: string;
  fileName: string;
  extension: string;
  assetKind: MediaAssetKind;
  sourceKind: MediaSourceKind;
  sourceId: string;
  filePathOrUri: string;
  streamUrl: string;
  transcodeBaseUrl: string;
  framePreviewBaseUrl: string;
  coverArtUrl: string;
  playbackStrategy: PlaybackStrategy;
  requiresFfmpegPlugin: boolean;
  durationMs: number;
  width: number;
  height: number;
  fps: number;
  videoCodec: string;
  audioCodec: string;
  bitrateBps: number;
  titleTag: string;
  artistTag: string;
  albumTag: string;
  resumePositionMs: number;
  audioTracks: ProbedAudioTrack[];
  embeddedSubtitles: ProbedEmbeddedSubtitle[];
  sidecarSubtitles: MediaSidecarTrack[];
  registeredFonts: RegisteredFontAsset[];
}

export interface SubtitleStyleMeta {
  name: string;
  fontName: string;
  fontSize: number;
  primaryColor: string;
  outlineColor: string;
  alignment: number;
  marginV: number;
  bold: boolean;
  italic: boolean;
}

export interface BilingualSubtitleCue {
  id: string;
  startMs: number;
  endMs: number;
  primaryText: string;
  secondaryText: string;
  styleName: string;
  alignment: number;
  speaker: string;
}

export interface ParsedSubtitleDocument {
  format: string;
  styles: SubtitleStyleMeta[];
  cues: BilingualSubtitleCue[];
  referencedFonts: string[];
}

export interface WordLookupResult {
  query: string;
  lemma: string;
  phonetic: string;
  pos: string;
  meaningZh: string;
  exampleEn: string;
  source: string;
  found: boolean;
}

export interface VocabCardItem {
  id: string;
  word: string;
  lemma: string;
  phonetic: string;
  pos: string;
  meaningZh: string;
  contextSentence: string;
  contextTranslation: string;
  mediaTitle: string;
  mediaPath: string;
  timestampMs: number;
  createdAt: number;
  reviewCount: number;
  mastered: boolean;
}

export interface MediaSourceConfig {
  id: string;
  name: string;
  kind: MediaSourceKind;
  presetId: string;
  endpoint: string;
  rootPath: string;
  username: string;
  hasSecret: boolean;
  tmdbApiKeyConfigured: boolean;
  autoScrape: boolean;
  enabled: boolean;
  lastScannedAt: number;
  itemCount: number;
}

export interface MediaSourcePreset {
  id: string;
  name: string;
  kind: MediaSourceKind;
  category: string;
  endpointPlaceholder: string;
  rootPathDefault: string;
  accountLabel: string;
  secretLabel: string;
  hint: string;
}

export interface RemoteDirEntry {
  name: string;
  path: string;
  isDir: boolean;
  sizeBytes: number;
  contentType: string;
  assetKind: MediaAssetKind;
  lastModified: string;
}

export interface LocalMediaQueueEntry {
  id: string;
  filePath: string;
  fileName: string;
  title: string;
  folderName: string;
  extension: string;
  assetKind: MediaAssetKind;
  sizeBytes: number;
}

export interface MediaPosterItem {
  id: string;
  sourceId: string;
  sourceKind: MediaSourceKind;
  title: string;
  originalTitle: string;
  mediaType: ScrapedMediaType;
  assetKind: MediaAssetKind;
  year: number | null;
  season: number | null;
  episode: number | null;
  rating: number | null;
  overview: string;
  genres: string[];
  filePathOrUri: string;
  fileName: string;
  extension: string;
  sizeBytes: number;
  durationMs: number;
  resolution: string;
  videoCodecTag: string;
  audioTag: string;
  hdrTag: string;
  posterUrl: string;
  backdropUrl: string;
  tmdbId: string;
  embyItemId: string;
  sidecarSubtitles: MediaSidecarTrack[];
  sidecarFonts: string[];
  resumePositionMs: number;
  lastPlayedAt: number;
  addedAt: number;
}

export interface WhisperModelSpec {
  id: string;
  label: string;
  filename: string;
  sizeMb: number;
  recommendedFor: string;
  downloadUrl: string;
  mirrorUrl: string;
  installed: boolean;
  localPath: string;
  actualSizeBytes: number;
}

export interface WhisperDetectedCandidate {
  path: string;
  source: string;
}

export interface WhisperEngineStatus {
  binaryInstalled: boolean;
  binaryPath: string;
  sourceKind: string;
  activeModelId: string;
  activeModelPath: string;
  detectedBinaries: WhisperDetectedCandidate[];
  models: WhisperModelSpec[];
}

export interface WhisperChunkEventPayload {
  sessionId: string;
  chunkIndex: number;
  chunkOffsetMs: number;
  progressPct: number;
  finished: boolean;
  cues: BilingualSubtitleCue[];
  message: string;
}

export interface WhisperDownloadProgressPayload {
  modelId: string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  status: string;
}

export interface MediaCustomBgInfo {
  installed: boolean;
  fileName: string;
  imageUrl: string;
  sizeBytes: number;
}

export function createDefaultMediaCustomBgInfo(): MediaCustomBgInfo {
  return {
    installed: false,
    fileName: '',
    imageUrl: '',
    sizeBytes: 0,
  };
}

// ============================================================================
// v1.13.0 Live Assist HUD, Branded Share Pages, Pro Photo Formats/Assoc,
// Offline Vision AI Packs & Desktop Document Scanner Studio DTOs
// ============================================================================

export interface LiveInputEvent {
  kind: string;
  label: string;
  x: number;
  y: number;
  button: string;
  timestampMs: number;
}

export interface LiveAssistState {
  showKeystrokes: boolean;
  highlightClicks: boolean;
  drawingMode: boolean;
  recordingActive: boolean;
}

export interface SharePageOptions {
  title: string;
  brandName: string;
  mediaUrl: string;
  mediaKind: 'image' | 'video';
  width: number;
  height: number;
  passwordHint: string;
  encryptedPayloadB64: string;
  saltB64: string;
  ivB64: string;
  expiresAtEpochMs: number;
  allowDownload: boolean;
  commentWebhookUrl: string;
}

export interface FileAssociationStatus {
  registeredExtensions: string[];
  contextMenuInstalled: boolean;
  supportedExtensions: string[];
  platformHint: string;
}

export interface PsdLayerInfo {
  index: number;
  name: string;
  width: number;
  height: number;
  opacity: number;
  visible: boolean;
}

export interface ColorProfileInfo {
  profileName: string;
  colorSpace: string;
  isWideGamut: boolean;
}

export interface PhotoProMetadata {
  tiffPages: number;
  psdLayers: PsdLayerInfo[];
  colorProfile: ColorProfileInfo;
  isLosslessJpeg: boolean;
}

export interface PhotoPrivacyStripResult {
  savedPath: string;
  bytesStripped: number;
}

export type VisionPackId = 'super_res' | 'portrait_matte' | 'smart_inpaint';

export interface VisionPackStatus {
  id: VisionPackId;
  displayName: string;
  description: string;
  sizeLabel: string;
  fileName: string;
  downloadUrl: string;
  installed: boolean;
  runtimeReady: boolean;
  diskBytes: number;
  filePath: string;
  sha256: string;
  installedAt: number;
}

export interface PhotoAiProcessResult {
  frameId: string;
  pngDataUrl: string;
  width: number;
  height: number;
  usedAiPack: boolean;
  elapsedMs: number;
  modeLabel: string;
}

export interface DocPoint {
  x: number;
  y: number;
}

export interface DocQuad {
  tl: DocPoint;
  tr: DocPoint;
  br: DocPoint;
  bl: DocPoint;
}

export type DocScanFilter =
  | 'original'
  | 'brightDoc'
  | 'shadowRemove'
  | 'highContrastBw'
  | 'grayscale'
  | 'inkSaver'
  | 'eraseHandwriting'
  | 'eraseBlueRedInk';

export type IdCardLayoutKind = 'idCard' | 'passport' | 'driverLicense' | 'householdBook';

export type PptxLayoutMode = 'editableOverlay' | 'editableTextOnly' | 'imageOnly';

export type PdfConvertFormat = 'images' | 'docx' | 'xlsx' | 'pptx' | 'markdown';

export interface DocFrameResult {
  frameId: string;
  width: number;
  height: number;
}

export interface DocOcrLineBox {
  text: string;
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface DocMergedCellRange {
  startRow: number;
  startCol: number;
  rowSpan: number;
  colSpan: number;
}

export interface DocRecognizedTable {
  rows: string[][];
  columnCount: number;
  mergedCells?: DocMergedCellRange[];
}

export interface DocStructuredField {
  id: string;
  label: string;
  value: string;
  category: string;
}

export interface RecognizedFormulaItem {
  id: string;
  kind: string;
  rawText: string;
  latex: string;
  mathml: string;
  omml: string;
  bounds?: { text: string; left: number; top: number; right: number; bottom: number } | null;
  confidence: number;
}

export interface FormulaRecognitionResult {
  formulas: RecognizedFormulaItem[];
}

export interface DocOcrTableExtractResult {
  rawText: string;
  formattedText: string;
  table: DocRecognizedTable | null;
  extractedFields: DocStructuredField[];
  markdown: string;
  csv: string;
  pageBoxes: DocOcrLineBox[][];
  charCount: number;
  formulas?: RecognizedFormulaItem[];
  twoColumn?: boolean;
}

export interface PdfSecuritySummary {
  pageCount: number;
  encrypted: boolean;
  pdfVersion: string;
  title: string;
  embeddedImageCount: number;
}

export interface DocCloudEntry {
  id: string;
  sourceId: string;
  name: string;
  path: string;
  isDir: boolean;
  sizeBytes: number;
  modifiedAt: string;
  ext: string;
  category: string;
  downloadUrl: string;
}

// ---------- v1.15.0 Full Commercial Gap Closure DTOs ----------

export interface DocBookPagePreview {
  frameId: string;
  width: number;
  height: number;
  label: string;
}

export interface DocBookScanResponse {
  pages: DocBookPagePreview[];
  splitApplied: boolean;
  erasedFingerPixels: number;
}

export type PdfStampShape = 'circle' | 'oval' | 'rect';
export type PdfAnnotationKind =
  | 'whiteout'
  | 'highlight'
  | 'underline'
  | 'text'
  | 'stamp'
  | 'signature';

export interface PdfStampSpec {
  shape: PdfStampShape;
  topText: string;
  centerText: string;
  bottomText: string;
  colorHex: string;
  hasStar: boolean;
}

export interface PdfPageAnnotation {
  id: string;
  kind: PdfAnnotationKind;
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  colorHex: string;
  fontSize: number;
  opacity: number;
  strokes: DocPoint[][];
  stamp: PdfStampSpec | null;
}

export interface PdfVisualPageEdit {
  sourcePageIndex: number | null;
  insertImagePath: string | null;
  rotationDeg: number;
  annotations: PdfPageAnnotation[];
  overlayPngBase64: string | null;
}

export interface PdfVisualPagePreview {
  pageIndex: number;
  frameId: string;
  width: number;
  height: number;
}

export interface DocCloudOAuthResult {
  sourceId: string;
  provider: string;
  authorized: boolean;
  hasRefreshToken: boolean;
  expiresAtEpochSec: number;
  message: string;
}

export interface DocVaultSyncReport {
  uploadedCount: number;
  downloadedCount: number;
  skippedCount: number;
  conflictResolvedCount: number;
  localVaultDir: string;
  remoteVaultDir: string;
  details: string[];
  syncedAtEpochSec: number;
}

export interface ParsedInvoiceItem {
  fileName: string;
  invoiceType: string;
  invoiceCode: string;
  invoiceNumber: string;
  issueDate: string;
  buyerName: string;
  buyerTaxId: string;
  sellerName: string;
  sellerTaxId: string;
  itemName: string;
  amount: number;
  taxAmount: number;
  totalAmount: number;
  amountValid: boolean;
  isDuplicate: boolean;
  warnings: string[];
}

export interface BatchInvoiceReport {
  items: ParsedInvoiceItem[];
  sumAmount: number;
  sumTax: number;
  sumTotal: number;
  duplicateCount: number;
  anomalyCount: number;
  savedPath: string;
}

export interface DiffInlineSpan {
  kind: string;
  text: string;
}

export interface ContractDiffRow {
  index: number;
  kind: string;
  leftLineNo: number | null;
  rightLineNo: number | null;
  leftText: string;
  rightText: string;
  riskTag: string;
  leftSpans: DiffInlineSpan[];
  rightSpans: DiffInlineSpan[];
}

export interface ContractDiffReport {
  leftTitle: string;
  rightTitle: string;
  similarityScore: number;
  addedCount: number;
  removedCount: number;
  modifiedCount: number;
  highRiskChanges: number;
  rows: ContractDiffRow[];
  savedReportPath: string;
}

export interface CountedObjectMarker {
  id: number;
  x: number;
  y: number;
  radius: number;
  confidence: number;
  manual: boolean;
}

export interface ObjectCountResult {
  totalCount: number;
  preset: string;
  markers: CountedObjectMarker[];
  previewFrameId: string;
  width: number;
  height: number;
}

export interface BusinessCardFields {
  fullName: string;
  title: string;
  company: string;
  department: string;
  mobile: string;
  phone: string;
  email: string;
  website: string;
  address: string;
  note: string;
}

export interface BusinessCardExtractResult {
  fields: BusinessCardFields;
  vcfContent: string;
  savedPath: string;
}

export interface RenderedPdfPageResult {
  pageIndex: number;
  pageCount: number;
  width: number;
  height: number;
  pngDataUrl: string;
}

export interface CadLayerInfo {
  name: string;
  colorHex: string;
  visible: boolean;
  entityCount: number;
}

export type CadEntity =
  | { kind: 'line'; layer: string; colorHex: string; x1: number; y1: number; x2: number; y2: number }
  | { kind: 'polyline'; layer: string; colorHex: string; points: [number, number][]; closed: boolean }
  | { kind: 'circle'; layer: string; colorHex: string; cx: number; cy: number; r: number }
  | { kind: 'arc'; layer: string; colorHex: string; cx: number; cy: number; r: number; startDeg: number; endDeg: number };

export interface CadTextItem {
  layer: string;
  colorHex: string;
  text: string;
  x: number;
  y: number;
  height: number;
  rotationDeg: number;
}

export interface CadVectorScene {
  formatVersion: string;
  layers: CadLayerInfo[];
  entities: CadEntity[];
  texts: CadTextItem[];
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  hasVectorEntities: boolean;
  backdropPngDataUrl: string | null;
  backdropWidth: number;
  backdropHeight: number;
}

export interface RawDevelopParams {
  temperatureK: number;
  tint: number;
  exposureEv: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
  clarity: number;
  vibrance: number;
  lensK1: number;
  lensK2: number;
  vignette: number;
  showClipping: boolean;
}

export interface RawDevelopPreviewResponse {
  frameId: string;
  pngDataUrl: string;
  width: number;
  height: number;
  histR: number[];
  histG: number[];
  histB: number[];
  histLuma: number[];
  highlightClippedPct: number;
  shadowClippedPct: number;
  bitDepthLabel: string;
}

export interface PrintSheetComposeOptions {
  presetId: string;
  copiesPerPhoto: number;
  drawCropMarks: boolean;
  fitMode: 'cover' | 'contain';
  gapMm: number;
}

export interface PrintSheetMetadata {
  presetId: string;
  presetLabel: string;
  sheetWidthPx: number;
  sheetHeightPx: number;
  dpi: number;
  cellWidthMm: number;
  cellHeightMm: number;
  placedCount: number;
}

export interface PrintSheetComposeResponse {
  frameId: string;
  pngDataUrl: string;
  metadata: PrintSheetMetadata;
  savedPdfPath: string | null;
}

export interface GalleryItemUserMeta {
  rating: number;
  colorTag: string;
}

export interface GalleryWallItem {
  path: string;
  fileName: string;
  formatLabel: string;
  fileSizeBytes: number;
  modifiedAtMs: number;
  thumbToken: string;
  rating: number;
  colorTag: string;
  gpsLat: number | null;
  gpsLon: number | null;
  gpsClusterId: string | null;
}

export interface GalleryGpsCluster {
  clusterId: string;
  label: string;
  centerLat: number;
  centerLon: number;
  photoCount: number;
}

export interface GalleryFolderScanResult {
  folderPath: string;
  totalCount: number;
  items: GalleryWallItem[];
  gpsClusters: GalleryGpsCluster[];
}

export interface OfficialCloudShareUploadOptions {
  title: string;
  mimeType: string;
  password?: string;
  expiresHours?: number;
  allowDownload?: boolean;
  folderSlug?: string;
  width?: number;
  height?: number;
  copyToClipboard?: boolean;
  filePath?: string;
  pixelFormat?: 'rgba' | 'png' | 'raw_file';
  beautify?: BeautifyConfig;
}

export interface OfficialCloudShareResult {
  shortId: string;
  shareUrl: string;
  rawUrl: string;
  folderUrl?: string | null;
  folderSlug?: string | null;
  manageToken: string;
  expiresAt: number;
  sizeBytes: number;
  mimeType: string;
  copiedToClipboard: boolean;
}

export interface OfficialCloudShareComment {
  id: string;
  pinNumber: number;
  author: string;
  text: string;
  xPct?: number | null;
  yPct?: number | null;
  createdAt: number;
}

export interface OfficialCloudShareStats {
  shortId: string;
  title: string;
  mimeType: string;
  sizeBytes: number;
  width: number;
  height: number;
  createdAt: number;
  expiresAt: number;
  allowDownload: boolean;
  passwordProtected: boolean;
  folderSlug?: string | null;
  folderUrl?: string | null;
  shareUrl: string;
  viewCount: number;
  lastViewedAt: number;
  commentCount: number;
  comments: OfficialCloudShareComment[];
}

export interface AudioKeepRange {
  startMs: number;
  endMs: number;
}

export interface SilenceAutoCutResult {
  keepRanges: AudioKeepRange[];
  segments: StudioClipSegment[];
  envelopeDb: number[];
  frameMs: number;
  originalDurationMs: number;
  keptDurationMs: number;
  removedSilenceMs: number;
  removedCount: number;
}

export interface LiveMaskedWindowRect {
  windowId: number;
  title: string;
  appName: string;
  x: number;
  y: number;
  width: number;
  height: number;
  physicalX: number;
  physicalY: number;
  physicalWidth: number;
  physicalHeight: number;
  visible: boolean;
  maskStyle: string;
}

export interface ScrollSubViewport {
  left: number;
  top: number;
  width: number;
  height: number;
  stickyTopRows: number;
  stickyBottomRows: number;
  hasNestedFrame: boolean;
}
