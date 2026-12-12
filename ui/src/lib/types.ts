/**
 * 瞬贴 PinShot Desktop — Canonical TypeScript DTOs
 * Aligned 1:1 with crates/pinshot-core/src/types.rs (#[serde(rename_all = "camelCase")]).
 */

export const APP_DISPLAY_NAME = '瞬贴 PinShot';
export const APP_IDENTIFIER = 'cn.fwpt.pinshot.desktop';
export const APP_VERSION = '1.8.5';
export const DEVELOPER_LEGAL_ENTITY = 'FWPT.CN';
export const DEVELOPER_ENTITY_ICP = '陕ICP备2026025219号';
export const SUPPORT_EMAIL = 'admin@fwpt.cn';
export const LANDING_PAGE_URL = 'https://fwpt.cn/pinshot.html';
export const PRICING_PAGE_URL = 'https://fwpt.cn/pinshot.html#pricing';
export const PRIVACY_POLICY_URL = 'https://fwpt.cn/pinshot-privacy.html';
export const TERMS_OF_SERVICE_URL = 'https://fwpt.cn/pinshot-terms.html';
export const PRIVACY_POLICY_VERSION = '2.0.0';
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
  | 'scroll'
  | 'gif_region'
  | 'record_fullscreen'
  | 'record_region'
  | 'qr_scan'
  | 'eyedropper'
  | 're_annotate';

export type RecordingMode = 'fullscreen' | 'region';
export type ColorCopyFormat = 'hex' | 'hex_no_hash' | 'rgb' | 'hsl' | 'tailwind';

export type AspectRatioPreset = 'free' | '16:9' | '4:3' | '1:1';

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
}

export type PdfPageSizeMode = 'fit_image' | 'a4_portrait';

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
];

export interface WatermarkConfig {
  enabled: boolean;
  text: string;
  opacity: number;
  position: string;
  fontSizePx: number;
}

export type BeautifyAspectRatio = 'auto' | '16:9' | '4:3' | '3:4' | '1:1';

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
  watermark: WatermarkConfig;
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
  | 'guide_export';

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
];

export type ThemeMode = 'system' | 'light' | 'dark';
export type TrayLeftClickAction = 'capture' | 'show_main';

export type HotkeyAction =
  | 'capture'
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
  | 'record_screen'
  | 'record_region'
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
  hasSecret: boolean;
}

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
  autoSaveToDownloadDir: boolean;
  minimizeToTrayOnClose: boolean;
  launchAtStartup: boolean;
  trayLeftClickAction: TrayLeftClickAction;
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
  ocrFullText?: string;
  ocrIndexed?: boolean;
  thumbnailPath?: string;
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

export function createDefaultImageUploadConfig(): ImageUploadConfig {
  return {
    enabled: false,
    provider: 'none',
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
  { action: 'record_screen', label: '全屏录屏（开始/停止）', shortcut: 'CommandOrControl+Shift+R', enabled: true, conflictMessage: '' },
  { action: 'record_region', label: '区域录屏', shortcut: 'Alt+Shift+R', enabled: true, conflictMessage: '' },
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
    autoSaveToDownloadDir: false,
    minimizeToTrayOnClose: true,
    launchAtStartup: false,
    trayLeftClickAction: 'capture',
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
