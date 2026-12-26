/**
 * 瞬贴 PinShot Desktop — Typed Tauri v2 IPC Client
 * Every invoke() command name & camelCase argument matches src-tauri/src/commands/*.rs 1:1.
 * Includes safe headless/browser fallback when running outside Tauri runtime (e.g. Vitest / vite preview).
 */

import { invoke } from '@tauri-apps/api/core';
import { emit, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open as openFileDialog, save as saveFileDialog } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import {
  APP_VERSION,
  ALL_FONT_FILE_EXTENSIONS,
  ALL_PLAYABLE_MEDIA_EXTENSIONS,
  ALL_SUBTITLE_FILE_EXTENSIONS,
  DEFAULT_PIN_GROUP_ID,
  FEATURE_TIER_MATRIX,
  LANDING_PAGE_URL,
  PRIVACY_POLICY_VERSION,
  SUPPORTED_PHOTO_EXTENSIONS,
  createDefaultAppSettings,
  createDefaultCameraBubbleConfig,
  createDefaultEntitlementStatus,
  createDefaultFwptAccountProfile,
  createDefaultOcrEngineStatus,
  createDefaultSplitDockState,
  createDefaultStorageOverviewStatus,
  type AccountEntitlementsSnapshot,
  type AppSettings,
  type AudioInputDeviceInfo,
  type BatchOcrIndexResult,
  type BeautifyConfig,
  type CameraBubbleConfig,
  type CaptureHistoryItem,
  type CaptureHistoryKind,
  type CaptureMode,
  type CaptureSessionData,
  type ClipboardEntry,
  type ClipboardItemKind,
  type ClipboardMonitorStatus,
  type ClipboardTextTransform,
  type CloudNasSyncReport,
  type ColorSwatchItem,
  type CompareViewMode,
  type CornerToastPayload,
  type DisplayTargetInfo,
  type EntitlementStatus,
  createDefaultFfmpegDownloadGuide,
  type FeatureTierSpec,
  type FfmpegDetectedCandidate,
  type FfmpegDownloadGuide,
  type FfmpegPluginStatus,
  type FwptAccountProfile,
  type FwptFeedbackInput,
  type FwptFeedbackMineResponse,
  type GifRecordingConfig,
  type GifRecordingState,
  type HistoryExportResult,
  type HistorySearchHit,
  type HotkeyAction,
  type HotkeyBinding,
  type HotkeyRegistrationReport,
  type ImageUploadConfig,
  type ImageUploadResult,
  type InAppOrderSnapshot,
  type InAppOrderStatusResult,
  type LeaseHeartbeatResult,
  type LocalFunnelMetrics,
  type MultiStitchOptions,
  type OcrEngineMode,
  type OcrEngineStatus,
  type OcrResultData,
  type OcrTextBlock,
  type OperationGuideRequest,
  type OperationGuideResult,
  type PdfPageSizeMode,
  type PhotoBatchRequest,
  type PhotoBatchResult,
  type PhotoDuplicateScanResult,
  type PhotoEditorSession,
  type PhotoExportFormat,
  type PiiMatchItem,
  type PinGroupInfo,
  type PinWindowMeta,
  type PixelColorSample,
  type PrivacyConsentState,
  type PrivacyVaultStatus,
  type ProFeatureKey,
  type QrScanResultData,
  type QuickAccessItem,
  type RecordableWindowInfo,
  type RecordingConfig,
  type RecordingMarker,
  type RecordingState,
  type RectArea,
  type ScreenTranslationResult,
  type ScrollStitchProgress,
  type SopRecorderState,
  type SplitCompareSession,
  type SplitDockEdge,
  type SplitDockState,
  type StagingShelfItem,
  type StorageLocationsConfig,
  type StorageOverviewStatus,
  type StudioCaptionCue,
  type StudioExportRequest,
  type StudioExportResult,
  type StudioZoomSegment,
  type TranslationConfig,
  type UpdateCheckResult,
  type VideoStudioProject,
  type VaultAnonymizeResult,
  type VaultRestoreResult,
  type VideoExportSession,
  type VideoSegmentRequest,
  type VideoTranscodeProfile,
  type VideoTrimSpeedRequest,
  type BilingualSubtitleCue,
  type LocalMediaQueueEntry,
  type MediaCustomBgInfo,
  type MediaPlayerSession,
  type MediaPosterItem,
  type MediaSourceConfig,
  type MediaSourcePreset,
  type ParsedSubtitleDocument,
  type RegisteredFontAsset,
  type RemoteDirEntry,
  type VocabCardItem,
  type WhisperEngineStatus,
  type WordLookupResult,
  type DocBookScanResponse,
  type DocCloudEntry,
  type DocCloudOAuthResult,
  type DocFrameResult,
  type DocOcrTableExtractResult,
  type DocPoint,
  type DocQuad,
  type DocRecognizedTable,
  type DocScanFilter,
  type DocVaultSyncReport,
  type FileAssociationStatus,
  type FormulaRecognitionResult,
  type GalleryFolderScanResult,
  type GalleryItemUserMeta,
  type IdCardLayoutKind,
  type LiveAssistState,
  type LiveMaskedWindowRect,
  type ObjectCountResult,
  type OfficialCloudShareResult,
  type OfficialCloudShareStats,
  type OfficialCloudShareUploadOptions,
  type BatchInvoiceReport,
  type BusinessCardExtractResult,
  type BusinessCardFields,
  type CadVectorScene,
  type ContractDiffReport,
  type CountedObjectMarker,
  type PdfConvertFormat,
  type PdfSecuritySummary,
  type PdfVisualPageEdit,
  type PdfVisualPagePreview,
  type PhotoAiProcessResult,
  type PhotoPrivacyStripResult,
  type PhotoProMetadata,
  type PptxLayoutMode,
  type PrintSheetComposeOptions,
  type PrintSheetComposeResponse,
  type RawDevelopParams,
  type RawDevelopPreviewResponse,
  type RenderedPdfPageResult,
  type ScrollSubViewport,
  type SharePageOptions,
  type SilenceAutoCutResult,
  type VisionPackId,
  type VisionPackStatus,
} from './types';

export interface CaptureActionResponse {
  action: string;
  success: boolean;
  savedPath: string;
  frameId: string;
  message: string;
  pinMeta?: PinWindowMeta;
}

export interface PlatformPermissions {
  screenCaptureGranted: boolean;
  accessibilityGranted: boolean;
  nativeOcrAvailable: boolean;
  platformName: string;
}

export type BinaryPixelFormat = 'rgba' | 'png';

/**
 * Packs a framed binary Tauri v2 raw-body IPC payload:
 * `[u32_le meta_len][meta_json_utf8 (meta_len bytes)][raw_payload_bytes]`
 * Avoids slow JSON byte-array serialization completely.
 */
export function packBinaryCommandPayload(
  meta: Record<string, unknown>,
  payload: Uint8Array
): Uint8Array {
  const metaBytes = new TextEncoder().encode(JSON.stringify(meta));
  const out = new Uint8Array(4 + metaBytes.byteLength + payload.byteLength);
  const view = new DataView(out.buffer, out.byteOffset, out.byteLength);
  view.setUint32(0, metaBytes.byteLength, true);
  out.set(metaBytes, 4);
  out.set(payload, 4 + metaBytes.byteLength);
  return out;
}

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

/**
 * Zero-Base64 binary frame URI served directly by Rust `register_uri_scheme_protocol("pinshot")`.
 * Uses `http://pinshot.localhost/frame/<id>` on Windows WebView2 and
 * canonical `pinshot://localhost/frame/<id>` on macOS WKWebView / Linux WebKitGTK.
 */
export function frameUrl(frameId: string, forceWindows?: boolean): string {
  if (!frameId) return '';
  const isWin =
    forceWindows !== undefined
      ? forceWindows
      : typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const encoded = encodeURIComponent(frameId);
  return isWin
    ? `http://pinshot.localhost/frame/${encoded}`
    : `pinshot://localhost/frame/${encoded}`;
}

/**
 * Lightweight 480px JPEG thumbnail URI served by Rust `pinshot://` protocol (`/thumb/<id>`),
 * transparently falling back to full frame bytes when no thumbnail cache applies (e.g. GIF).
 */
export function thumbUrl(frameId: string, forceWindows?: boolean): string {
  if (!frameId) return '';
  const isWin =
    forceWindows !== undefined
      ? forceWindows
      : typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const encoded = encodeURIComponent(frameId);
  return isWin
    ? `http://pinshot.localhost/thumb/${encoded}`
    : `pinshot://localhost/thumb/${encoded}`;
}

/**
 * Zero-copy HTTP 206 Byte-Range media URI served by Rust `pinshot://` protocol (`/media/<id>`).
 * Uses `http://pinshot.localhost/media/<id>` on Windows WebView2 and
 * `pinshot://localhost/media/<id>` on macOS WKWebView / Linux WebKitGTK.
 */
export function mediaUrl(mediaId: string, forceWindows?: boolean): string {
  if (!mediaId) return '';
  const isWin =
    forceWindows !== undefined
      ? forceWindows
      : typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const encoded = encodeURIComponent(mediaId);
  return isWin
    ? `http://pinshot.localhost/media/${encoded}`
    : `pinshot://localhost/media/${encoded}`;
}

/**
 * Compact 220px JPEG thumbnail URI for active photo viewer filmstrip & gallery grid.
 */
export function photoThumbUrl(token: string, forceWindows?: boolean): string {
  if (!token) return '';
  const isWin =
    forceWindows !== undefined
      ? forceWindows
      : typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const encoded = encodeURIComponent(token);
  return isWin
    ? `http://pinshot.localhost/photo-thumb/${encoded}`
    : `pinshot://localhost/photo-thumb/${encoded}`;
}

/**
 * Lossless raw image/animation URI for native GIF / Animated WebP / APNG playback in the photo viewer.
 */
export function photoRawUrl(token: string, forceWindows?: boolean): string {
  if (!token) return '';
  const isWin =
    forceWindows !== undefined
      ? forceWindows
      : typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const encoded = encodeURIComponent(token);
  return isWin
    ? `http://pinshot.localhost/photo-raw/${encoded}`
    : `pinshot://localhost/photo-raw/${encoded}`;
}

export async function subscribeEvent<T>(
  eventName: string,
  handler: (payload: T) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<T>(eventName, (event) => handler(event.payload));
}

export async function startWindowDragging(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().startDragging();
  } catch {
    // Ignore drag cancel errors
  }
}

const NON_DRAGGABLE_TARGET_SELECTOR =
  'button, a, input, select, textarea, .selectable, .text-pin-body';

/**
 * Returns true when a mouse-down target is an interactive control or selectable text container
 * so OS window dragging does not hijack clicks or text drag-selection (e.g. clipboard text pin cards).
 */
export function shouldIgnoreWindowDragTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const maybeNode = target as {
    closest?: (selector: string) => unknown;
    parentElement?: { closest?: (selector: string) => unknown } | null;
  };
  if (typeof maybeNode.closest === 'function') {
    return Boolean(maybeNode.closest(NON_DRAGGABLE_TARGET_SELECTOR));
  }
  if (maybeNode.parentElement && typeof maybeNode.parentElement.closest === 'function') {
    return Boolean(maybeNode.parentElement.closest(NON_DRAGGABLE_TARGET_SELECTOR));
  }
  return false;
}

/**
 * Initiates native OS window drag on primary mouse-down ONLY when the target is not
 * an interactive child control or selectable text area.
 */
export function startWindowDragFromEvent(e: MouseEvent): void {
  if (e.button !== 0) return;
  if (shouldIgnoreWindowDragTarget(e.target)) return;
  void startWindowDragging();
}

const SAFE_EXTERNAL_URL_RE = /^(https?:\/\/|mailto:)/i;

export function isSafeExternalUrl(url: string): boolean {
  const trimmed = url.trim();
  if (!trimmed || trimmed.length > 4096) return false;
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return false;
  return SAFE_EXTERNAL_URL_RE.test(trimmed);
}

export async function openExternalUrl(url: string): Promise<void> {
  const trimmed = url.trim();
  if (!isSafeExternalUrl(trimmed)) {
    throw new Error('仅允许打开 https://、http:// 或 mailto: 链接');
  }
  if (isTauriRuntime()) {
    await openUrl(trimmed);
  } else if (typeof window !== 'undefined') {
    window.open(trimmed, '_blank', 'noopener,noreferrer');
  }
}

export async function pickLocalImagePath(title = '选择照片或图片文件'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title,
    filters: [
      {
        name: '所有常见照片、图片与 PDF / OFD 文档',
        extensions: [...SUPPORTED_PHOTO_EXTENSIONS, 'pdf', 'ofd'],
      },
      {
        name: '常用照片 (JPG / PNG / HEIC / WebP / AVIF / BMP / GIF / TIFF)',
        extensions: ['jpg', 'jpeg', 'png', 'heic', 'heif', 'webp', 'avif', 'bmp', 'gif', 'tif', 'tiff', 'ico'],
      },
      {
        name: '电子发票与版式文档 (PDF / OFD)',
        extensions: ['pdf', 'ofd'],
      },
      {
        name: '相机 RAW / 设计与矢量 (DNG / CR2 / CR3 / NEF / ARW / PSD / SVG)',
        extensions: ['dng', 'cr2', 'cr3', 'nef', 'arw', 'raf', 'orf', 'rw2', 'psd', 'svg', 'tga', 'qoi', 'exr'],
      },
    ],
  });
  if (typeof selected === 'string' && selected.length > 0) {
    return selected;
  }
  return null;
}

export async function pickLocalExecutablePath(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const isWin = typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title: '选择本机 ffmpeg 可执行文件',
    filters: isWin ? [{ name: '可执行文件', extensions: ['exe'] }] : undefined,
  });
  if (typeof selected === 'string' && selected.length > 0) {
    return selected;
  }
  return null;
}

export async function pickLocalZipPath(title = '选择离线 OCR 引擎压缩包 (.zip)'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title,
    filters: [{ name: 'ZIP 压缩包', extensions: ['zip'] }],
  });
  if (typeof selected === 'string' && selected.length > 0) {
    return selected;
  }
  return null;
}

export async function pickDirectoryPath(
  title = '选择存储文件夹',
  defaultPath?: string
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    directory: true,
    title,
    defaultPath: defaultPath && defaultPath.trim().length > 0 ? defaultPath.trim() : undefined,
  });
  if (typeof selected === 'string' && selected.length > 0) {
    return selected;
  }
  return null;
}

export async function pickSaveFilePath(
  defaultPath: string,
  filterName: string,
  extensions: string[]
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await saveFileDialog({
    defaultPath,
    filters: [{ name: filterName, extensions }],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}

/**
 * Resolves the target save path honoring `autoSaveToDownloadDir`:
 * - `true`: returns `undefined` so the backend writes directly to the configured Images/Videos storage directory.
 * - `false`: prompts a native Save-As dialog; returns chosen path or `null` if user canceled.
 */
export async function resolveSaveTargetPath(
  autoSaveToDownloadDir: boolean,
  fileBaseName: string,
  extension: string,
  filterName: string,
  preferredDir?: string
): Promise<string | null | undefined> {
  if (autoSaveToDownloadDir || !isTauriRuntime()) {
    return undefined;
  }
  const cleanExt = extension.replace(/^\./, '');
  const baseDir = preferredDir?.trim();
  const defaultFile = baseDir
    ? `${baseDir.replace(/[\\/]+$/, '')}/${fileBaseName}.${cleanExt}`
    : `${fileBaseName}.${cleanExt}`;
  return pickSaveFilePath(defaultFile, filterName, [cleanExt]);
}

export async function exitApplication(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('exit_application');
}

// ---------- Capture Commands ----------

export async function listDisplays(): Promise<DisplayTargetInfo[]> {
  if (!isTauriRuntime()) {
    return [
      {
        displayId: 0,
        name: '主显示器 (预览)',
        x: 0,
        y: 0,
        widthPx: 1920,
        heightPx: 1080,
        scaleFactor: 1,
        isDefault: true,
      },
    ];
  }
  return invoke<DisplayTargetInfo[]>('list_displays');
}

export async function startCapture(
  mode?: CaptureMode,
  displayId?: number
): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('start_capture', {
    mode: mode ?? null,
    displayId: displayId ?? null,
  });
}

export async function startDelayedCapture(
  delaySeconds?: number,
  mode?: CaptureMode,
  displayId?: number
): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('start_delayed_capture', {
    delaySeconds: delaySeconds ?? null,
    mode: mode ?? null,
    displayId: displayId ?? null,
  });
}

export async function loadHistoryFrameIntoOverlay(
  historyId: string
): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('load_history_frame_into_overlay', { historyId });
}

export async function focusOverlayWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>('focus_overlay_window');
  } catch {
    // Non-fatal focus helper
  }
}

export async function switchCaptureDisplay(displayId: number): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('switch_capture_display', { displayId });
}

export async function startWindowPickCapture(windowId: number): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('start_window_pick_capture', { windowId });
}

export async function openLocalImageForAnnotation(filePath: string): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('open_local_image_for_annotation', { filePath });
}

export async function getActiveCaptureSession(): Promise<CaptureSessionData | null> {
  if (!isTauriRuntime()) return null;
  return invoke<CaptureSessionData | null>('get_active_capture_session');
}

export async function cancelCapture(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('cancel_capture');
}

export async function sampleFrameColor(
  frameId: string,
  x: number,
  y: number
): Promise<PixelColorSample> {
  return invoke<PixelColorSample>('sample_frame_color', { frameId, x, y });
}

export async function completeColorPick(
  sample: PixelColorSample,
  format: string,
  keepOpen?: boolean
): Promise<ColorSwatchItem> {
  return invoke<ColorSwatchItem>('complete_color_pick', {
    sample,
    format,
    keepOpen: keepOpen ?? false,
  });
}

export async function completeCaptureRegionAction(params: {
  frameId: string;
  cropRect: RectArea;
  action: 'copy' | 'save' | 'pin' | 'dock' | 'ocr' | 'ocr_silent' | 'qr';
  rect?: RectArea;
  beautify?: BeautifyConfig;
  targetPath?: string;
}): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('complete_capture_region_action', {
    frameId: params.frameId,
    cropRect: params.cropRect,
    action: params.action,
    rect: params.rect ?? null,
    beautify: params.beautify ?? null,
    targetPath: params.targetPath ?? null,
  });
}

export async function completeCaptureActionBinary(params: {
  action: 'copy' | 'save' | 'pin' | 'dock' | 'ocr' | 'ocr_silent' | 'qr';
  bytes: Uint8Array;
  pixelFormat: BinaryPixelFormat;
  width?: number;
  height?: number;
  rect?: RectArea;
  beautify?: BeautifyConfig;
  targetPath?: string;
}): Promise<CaptureActionResponse> {
  const packed = packBinaryCommandPayload(
    {
      action: params.action,
      pixelFormat: params.pixelFormat,
      width: params.width ?? null,
      height: params.height ?? null,
      rect: params.rect ?? null,
      beautify: params.beautify ?? null,
      targetPath: params.targetPath ?? null,
    },
    params.bytes
  );
  return invoke<CaptureActionResponse>('complete_capture_action_binary', packed);
}

export async function completeCaptureAction(params: {
  action: 'copy' | 'save' | 'pin' | 'dock' | 'ocr' | 'ocr_silent' | 'qr';
  pngBytes: Uint8Array;
  rect?: RectArea;
  beautify?: BeautifyConfig;
  targetPath?: string;
}): Promise<CaptureActionResponse> {
  return completeCaptureActionBinary({
    action: params.action,
    bytes: params.pngBytes,
    pixelFormat: 'png',
    rect: params.rect,
    beautify: params.beautify,
    targetPath: params.targetPath,
  });
}

export async function getColorSwatches(): Promise<ColorSwatchItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ColorSwatchItem[]>('get_color_swatches');
}

export async function clearColorSwatches(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('clear_color_swatches');
}

export async function deleteColorSwatch(swatchId: string): Promise<ColorSwatchItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ColorSwatchItem[]>('delete_color_swatch', { swatchId });
}

export async function repeatLastCapture(autoCopy?: boolean): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('repeat_last_capture', {
    autoCopy: autoCopy ?? null,
  });
}

// ---------- Pin & Group Commands ----------

export async function listPins(): Promise<PinWindowMeta[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PinWindowMeta[]>('list_pins');
}

export async function getPinMeta(pinId: string): Promise<PinWindowMeta | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PinWindowMeta | null>('get_pin_meta', { pinId });
}

export async function pinFromClipboard(): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('pin_from_clipboard');
}

export async function pinFrame(
  frameId: string,
  rect?: RectArea,
  isTextCard?: boolean
): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('pin_frame', {
    frameId,
    rect: rect ?? null,
    isTextCard: isTextCard ?? null,
  });
}

export async function updatePinTransform(params: {
  pinId: string;
  scale?: number;
  opacity?: number;
  rotationDeg?: number;
  flipHorizontal?: boolean;
  flipVertical?: boolean;
  grayscale?: boolean;
  collapsed?: boolean;
  thumbnailMode?: boolean;
  locked?: boolean;
}): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('update_pin_transform', {
    pinId: params.pinId,
    scale: params.scale ?? null,
    opacity: params.opacity ?? null,
    rotationDeg: params.rotationDeg ?? null,
    flipHorizontal: params.flipHorizontal ?? null,
    flipVertical: params.flipVertical ?? null,
    grayscale: params.grayscale ?? null,
    collapsed: params.collapsed ?? null,
    thumbnailMode: params.thumbnailMode ?? null,
    locked: params.locked ?? null,
  });
}

export async function nudgePinPosition(
  pinId: string,
  dx: number,
  dy: number
): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('nudge_pin_position', { pinId, dx, dy });
}

export async function showPinContextMenu(pinId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('show_pin_context_menu', { pinId });
}

export async function setPinClickThrough(
  pinId: string,
  enabled: boolean
): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('set_pin_click_through', { pinId, enabled });
}

export async function clearAllPinClickThrough(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>('clear_all_pin_click_through');
}

export async function toggleAllPinsVisibility(): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('toggle_all_pins_visibility');
}

export async function closePinWindow(pinId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_pin_window', { pinId });
}

export async function closeAllPins(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_all_pins');
}

export async function reAnnotatePin(pinId: string): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('re_annotate_pin', { pinId });
}

export async function savePinImage(
  pinId: string,
  targetPath?: string,
  beautify?: BeautifyConfig
): Promise<string> {
  return invoke<string>('save_pin_image', {
    pinId,
    targetPath: targetPath ?? null,
    beautify: beautify ?? null,
  });
}

export async function copyPinImage(pinId: string): Promise<void> {
  await invoke<void>('copy_pin_image', { pinId });
}

export async function listPinGroups(): Promise<PinGroupInfo[]> {
  if (!isTauriRuntime()) {
    return [{ id: DEFAULT_PIN_GROUP_ID, name: '默认分组', visible: true, createdAt: 0 }];
  }
  return invoke<PinGroupInfo[]>('list_pin_groups');
}

export async function createPinGroup(name: string): Promise<PinGroupInfo> {
  return invoke<PinGroupInfo>('create_pin_group', { name });
}

export async function assignPinToGroup(pinId: string, groupId: string): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('assign_pin_to_group', { pinId, groupId });
}

export async function togglePinGroupVisibility(groupId: string): Promise<boolean> {
  return invoke<boolean>('toggle_pin_group_visibility', { groupId });
}

// ---------- Media (Scroll, GIF, Native Video Studio, Optional FFmpeg Plugin) ----------

export async function listAudioInputDevices(): Promise<AudioInputDeviceInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AudioInputDeviceInfo[]>('list_audio_input_devices');
}

export async function setRecordingMicMuted(muted: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return muted;
  return invoke<boolean>('set_recording_mic_muted', { muted });
}

export async function startScrollCapture(
  region: RectArea,
  displayId?: number,
  autoScroll?: boolean
): Promise<ScrollStitchProgress> {
  return invoke<ScrollStitchProgress>('start_scroll_capture', {
    region,
    displayId: displayId ?? null,
    autoScroll: autoScroll ?? null,
  });
}

export async function getScrollProgress(): Promise<ScrollStitchProgress> {
  return invoke<ScrollStitchProgress>('get_scroll_progress');
}

export async function toggleScrollAuto(enabled: boolean): Promise<ScrollStitchProgress> {
  return invoke<ScrollStitchProgress>('toggle_scroll_auto', { enabled });
}

export async function finishScrollCapture(
  action: 'save' | 'pin' | 'copy' | 'annotate',
  targetPath?: string
): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('finish_scroll_capture', {
    action,
    targetPath: targetPath ?? null,
  });
}

export async function cancelScrollCapture(): Promise<void> {
  await invoke<void>('cancel_scroll_capture');
}

export async function startGifRecording(
  region: RectArea,
  displayId?: number,
  config?: GifRecordingConfig
): Promise<GifRecordingState> {
  return invoke<GifRecordingState>('start_gif_recording', {
    region,
    displayId: displayId ?? null,
    config: config ?? null,
  });
}

export async function getGifRecordingState(): Promise<GifRecordingState> {
  return invoke<GifRecordingState>('get_gif_recording_state');
}

export async function setGifRecordingPaused(paused: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return paused;
  return invoke<boolean>('set_gif_recording_paused', { paused });
}

export async function stopGifRecording(targetPath?: string): Promise<string> {
  return invoke<string>('stop_gif_recording', { targetPath: targetPath ?? null });
}

export async function cancelGifRecording(): Promise<void> {
  await invoke<void>('cancel_gif_recording');
}

export async function startScreenRecording(config?: RecordingConfig): Promise<RecordingState> {
  return invoke<RecordingState>('start_screen_recording', { config: config ?? null });
}

export async function listRecordableWindows(): Promise<RecordableWindowInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<RecordableWindowInfo[]>('list_recordable_windows');
}

export async function restartScreenRecording(): Promise<RecordingState> {
  return invoke<RecordingState>('restart_screen_recording');
}

export async function addRecordingMarker(label?: string | null): Promise<RecordingMarker> {
  return invoke<RecordingMarker>('add_recording_marker', { label: label ?? null });
}

export async function getCameraBubbleConfig(): Promise<CameraBubbleConfig> {
  if (!isTauriRuntime()) return createDefaultCameraBubbleConfig();
  return invoke<CameraBubbleConfig>('get_camera_bubble_config');
}

export async function openCameraBubble(
  config?: CameraBubbleConfig | null
): Promise<CameraBubbleConfig> {
  if (!isTauriRuntime()) {
    return { ...(config ?? createDefaultCameraBubbleConfig()), enabled: true };
  }
  return invoke<CameraBubbleConfig>('open_camera_bubble', { config: config ?? null });
}

export async function closeCameraBubble(): Promise<CameraBubbleConfig> {
  if (!isTauriRuntime()) {
    return createDefaultCameraBubbleConfig();
  }
  return invoke<CameraBubbleConfig>('close_camera_bubble');
}

export async function updateCameraBubble(config: CameraBubbleConfig): Promise<CameraBubbleConfig> {
  if (!isTauriRuntime()) return config;
  return invoke<CameraBubbleConfig>('update_camera_bubble', { config });
}

export async function hideRecorderBar(): Promise<void> {
  await invoke<void>('hide_recorder_bar');
}

export async function showRecorderBar(): Promise<boolean> {
  return invoke<boolean>('show_recorder_bar');
}

export async function pauseOrResumeRecording(paused: boolean): Promise<RecordingState> {
  return invoke<RecordingState>('pause_or_resume_recording', { paused });
}

export async function getRecordingState(): Promise<RecordingState> {
  return invoke<RecordingState>('get_recording_state');
}

export async function stopScreenRecording(): Promise<VideoExportSession> {
  return invoke<VideoExportSession>('stop_screen_recording');
}

export async function cancelScreenRecording(): Promise<void> {
  await invoke<void>('cancel_screen_recording');
}

export async function getActiveVideoExport(): Promise<VideoExportSession | null> {
  if (!isTauriRuntime()) return null;
  return invoke<VideoExportSession | null>('get_active_video_export');
}

export async function openVideoExportStudio(videoPath: string): Promise<VideoExportSession> {
  return invoke<VideoExportSession>('open_video_export_studio', { videoPath });
}

export async function closeVideoExportStudio(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_video_export_studio');
}

export async function loadVideoStudioProject(
  videoPath?: string | null
): Promise<VideoStudioProject> {
  return invoke<VideoStudioProject>('load_video_studio_project', {
    videoPath: videoPath ?? null,
  });
}

export async function saveVideoStudioProject(project: VideoStudioProject): Promise<string> {
  if (!isTauriRuntime()) return '';
  return invoke<string>('save_video_studio_project', { project });
}

export async function generateStudioAutoZooms(
  project: VideoStudioProject,
  defaultScale?: number | null
): Promise<StudioZoomSegment[]> {
  return invoke<StudioZoomSegment[]>('generate_studio_auto_zooms', {
    project,
    defaultScale: defaultScale ?? null,
  });
}

export async function exportStudioVideo(
  request: StudioExportRequest
): Promise<StudioExportResult> {
  return invoke<StudioExportResult>('export_studio_video', { request });
}

export async function importSrtCaptions(srtText: string): Promise<StudioCaptionCue[]> {
  return invoke<StudioCaptionCue[]>('import_srt_captions', { srtText });
}

export async function exportSrtCaptions(cues: StudioCaptionCue[]): Promise<string> {
  return invoke<string>('export_srt_captions', { cues });
}

export async function exportActiveVideoRaw(targetPath?: string): Promise<string> {
  return invoke<string>('export_active_video_raw', { targetPath: targetPath ?? null });
}

export async function extractActiveVideoCover(
  pinAfter?: boolean,
  targetPath?: string
): Promise<string> {
  return invoke<string>('extract_active_video_cover', {
    pinAfter: pinAfter ?? null,
    targetPath: targetPath ?? null,
  });
}

export async function transcodeActiveVideo(
  profile: VideoTranscodeProfile,
  targetPath?: string
): Promise<string> {
  return invoke<string>('transcode_active_video', {
    profile,
    targetPath: targetPath ?? null,
  });
}

export async function convertActiveVideoToGif(
  maxSeconds?: number,
  targetPath?: string
): Promise<string> {
  return invoke<string>('convert_active_video_to_gif', {
    maxSeconds: maxSeconds ?? null,
    targetPath: targetPath ?? null,
  });
}

export async function extractVideoCoverAt(params: {
  videoPath?: string | null;
  timeMs: number;
  pinAfter?: boolean | null;
  targetPath?: string | null;
}): Promise<string> {
  return invoke<string>('extract_video_cover_at', {
    videoPath: params.videoPath ?? null,
    timeMs: Math.max(0, Math.round(params.timeMs)),
    pinAfter: params.pinAfter ?? null,
    targetPath: params.targetPath ?? null,
  });
}

export async function extractVideoSopFrames(params: {
  videoPath?: string | null;
  timestampsMs: number[];
}): Promise<CaptureHistoryItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CaptureHistoryItem[]>('extract_video_sop_frames', {
    videoPath: params.videoPath ?? null,
    timestampsMs: params.timestampsMs.map((t) => Math.max(0, Math.round(t))),
  });
}

export async function convertVideoSegmentToGif(
  request: VideoSegmentRequest,
  targetPath?: string
): Promise<string> {
  return invoke<string>('convert_video_segment_to_gif', {
    request,
    targetPath: targetPath ?? null,
  });
}

export async function trimSpeedVideoWithFfmpeg(request: VideoTrimSpeedRequest): Promise<string> {
  return invoke<string>('trim_speed_video_with_ffmpeg', { request });
}

export async function detectSystemFfmpeg(): Promise<FfmpegDetectedCandidate[]> {
  if (!isTauriRuntime()) return [];
  return invoke<FfmpegDetectedCandidate[]>('detect_system_ffmpeg');
}

export async function enableSystemFfmpeg(binaryPath: string): Promise<FfmpegPluginStatus> {
  return invoke<FfmpegPluginStatus>('enable_system_ffmpeg', { binaryPath });
}

export async function getFfmpegPluginStatus(): Promise<FfmpegPluginStatus> {
  if (!isTauriRuntime()) {
    return {
      installed: false,
      binaryPath: '',
      version: '',
      sha256: '',
      verified: false,
      capabilities: [],
      detectedSystemCandidates: [],
      sourceKind: 'none',
      meetsMinVersion: true,
      minVersionRequired: '5.0',
    };
  }
  return invoke<FfmpegPluginStatus>('get_ffmpeg_plugin_status');
}

export async function getFfmpegDownloadGuide(): Promise<FfmpegDownloadGuide> {
  if (!isTauriRuntime()) {
    return createDefaultFfmpegDownloadGuide();
  }
  return invoke<FfmpegDownloadGuide>('get_ffmpeg_download_guide');
}

export async function downloadOfficialFfmpeg(): Promise<FfmpegPluginStatus> {
  return invoke<FfmpegPluginStatus>('download_official_ffmpeg');
}

export async function cancelFfmpegDownload(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('cancel_ffmpeg_download');
}

export async function installFfmpegPlugin(
  sourcePath: string,
  expectedSha256: string
): Promise<FfmpegPluginStatus> {
  return invoke<FfmpegPluginStatus>('install_ffmpeg_plugin', { sourcePath, expectedSha256 });
}

export async function uninstallFfmpegPlugin(): Promise<FfmpegPluginStatus> {
  return invoke<FfmpegPluginStatus>('uninstall_ffmpeg_plugin');
}

// ---------- Tools, OCR, QR, Beautify & History ----------

export async function runOcrOnFrame(frameId: string): Promise<OcrResultData> {
  return invoke<OcrResultData>('run_ocr_on_frame', { frameId });
}

export async function ocrPinImage(pinId: string): Promise<OcrResultData> {
  return invoke<OcrResultData>('ocr_pin_image', { pinId });
}

export async function runOcrOnBinary(
  bytes: Uint8Array,
  pixelFormat: BinaryPixelFormat,
  width?: number,
  height?: number
): Promise<OcrResultData> {
  const packed = packBinaryCommandPayload(
    { pixelFormat, width: width ?? null, height: height ?? null },
    bytes
  );
  return invoke<OcrResultData>('run_ocr_on_binary', packed);
}

export async function runOcrOnPng(pngBytes: Uint8Array): Promise<OcrResultData> {
  return runOcrOnBinary(pngBytes, 'png');
}

export async function getActiveOcrResult(): Promise<OcrResultData | null> {
  if (!isTauriRuntime()) return null;
  return invoke<OcrResultData | null>('get_active_ocr_result');
}

export async function closeOcrResultWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_ocr_result_window');
}

export async function rerunOcrOnActiveFrame(params: {
  engineMode?: OcrEngineMode;
  language?: string;
  enhancePreprocessing?: boolean;
}): Promise<OcrResultData> {
  return invoke<OcrResultData>('rerun_ocr_on_active_frame', {
    engineMode: params.engineMode ?? null,
    language: params.language ?? null,
    enhancePreprocessing: params.enhancePreprocessing ?? null,
  });
}

export async function getOcrEngineStatus(): Promise<OcrEngineStatus> {
  if (!isTauriRuntime()) return createDefaultOcrEngineStatus();
  return invoke<OcrEngineStatus>('get_ocr_engine_status');
}

export async function downloadPpocrEngine(): Promise<OcrEngineStatus> {
  return invoke<OcrEngineStatus>('download_ppocr_engine');
}

export async function installPpocrEngineFromZip(zipPath: string): Promise<OcrEngineStatus> {
  return invoke<OcrEngineStatus>('install_ppocr_engine_from_zip', { zipPath });
}

export async function uninstallPpocrEngine(): Promise<OcrEngineStatus> {
  return invoke<OcrEngineStatus>('uninstall_ppocr_engine');
}

export async function runSmartAutoRedactRegion(
  frameId: string,
  cropRect: RectArea
): Promise<PiiMatchItem[]> {
  return invoke<PiiMatchItem[]>('run_smart_auto_redact_region', {
    frameId,
    cropRect,
  });
}

export async function runSmartAutoRedactBinary(
  bytes: Uint8Array,
  pixelFormat: BinaryPixelFormat,
  width?: number,
  height?: number
): Promise<PiiMatchItem[]> {
  const packed = packBinaryCommandPayload(
    { pixelFormat, width: width ?? null, height: height ?? null },
    bytes
  );
  return invoke<PiiMatchItem[]>('run_smart_auto_redact_binary', packed);
}

export async function runSmartAutoRedact(pngBytes: Uint8Array): Promise<PiiMatchItem[]> {
  return runSmartAutoRedactBinary(pngBytes, 'png');
}

export async function scanQrOnFrame(frameId: string): Promise<QrScanResultData> {
  return invoke<QrScanResultData>('scan_qr_on_frame', { frameId });
}

export async function scanQrOnPin(pinId: string): Promise<QrScanResultData> {
  return invoke<QrScanResultData>('scan_qr_on_pin', { pinId });
}

export async function scanQrOnRegion(
  frameId: string,
  cropRect: RectArea
): Promise<QrScanResultData> {
  return invoke<QrScanResultData>('scan_qr_on_region', {
    frameId,
    cropRect,
  });
}

export async function scanQrOnBinary(
  bytes: Uint8Array,
  pixelFormat: BinaryPixelFormat,
  width?: number,
  height?: number
): Promise<QrScanResultData> {
  const packed = packBinaryCommandPayload(
    { pixelFormat, width: width ?? null, height: height ?? null },
    bytes
  );
  return invoke<QrScanResultData>('scan_qr_on_binary', packed);
}

export async function scanQrOnPng(pngBytes: Uint8Array): Promise<QrScanResultData> {
  return scanQrOnBinary(pngBytes, 'png');
}

export async function getActiveQrResult(): Promise<QrScanResultData | null> {
  if (!isTauriRuntime()) return null;
  return invoke<QrScanResultData | null>('get_active_qr_result');
}

export async function copyTextToClipboard(text: string): Promise<void> {
  if (!isTauriRuntime()) {
    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      await navigator.clipboard.writeText(text);
    }
    return;
  }
  await invoke<void>('copy_text_to_clipboard', { text });
}

export async function saveTextFile(
  content: string,
  targetPath?: string,
  prefix?: string
): Promise<string> {
  if (!isTauriRuntime()) {
    return targetPath ?? '';
  }
  return invoke<string>('save_text_file', {
    content,
    targetPath: targetPath ?? null,
    prefix: prefix ?? null,
  });
}

export async function beautifyBinaryPreview(
  bytes: Uint8Array,
  config: BeautifyConfig,
  pixelFormat: BinaryPixelFormat = 'png',
  width?: number,
  height?: number
): Promise<string> {
  const packed = packBinaryCommandPayload(
    { config, pixelFormat, width: width ?? null, height: height ?? null },
    bytes
  );
  return invoke<string>('beautify_binary_preview', packed);
}

export async function beautifyPngPreview(
  pngBytes: Uint8Array,
  config: BeautifyConfig
): Promise<string> {
  return beautifyBinaryPreview(pngBytes, config, 'png');
}

export async function listHistory(): Promise<CaptureHistoryItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CaptureHistoryItem[]>('list_history');
}

export async function deleteHistoryItem(historyId: string): Promise<void> {
  await invoke<void>('delete_history_item', { historyId });
}

export async function deleteHistoryItemsBatch(historyIds: string[]): Promise<number> {
  return invoke<number>('delete_history_items_batch', { historyIds });
}

export async function clearAllHistory(): Promise<number> {
  return invoke<number>('clear_all_history');
}

export async function toggleHistoryItemStarred(
  historyId: string,
  starred?: boolean
): Promise<CaptureHistoryItem> {
  return invoke<CaptureHistoryItem>('toggle_history_item_starred', {
    historyId,
    starred: starred ?? null,
  });
}

export async function renameHistoryItem(
  historyId: string,
  title: string
): Promise<CaptureHistoryItem> {
  return invoke<CaptureHistoryItem>('rename_history_item', { historyId, title });
}

export async function revealHistoryItemInFolder(historyId: string): Promise<void> {
  await invoke<void>('reveal_history_item_in_folder', { historyId });
}

export async function exportHistoryItemsToFolder(
  historyIds: string[],
  targetDir: string
): Promise<HistoryExportResult> {
  return invoke<HistoryExportResult>('export_history_items_to_folder', { historyIds, targetDir });
}

export async function reEditHistoryItem(historyId: string): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('re_edit_history_item', { historyId });
}

export async function pinHistoryItem(historyId: string): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('pin_history_item', { historyId });
}

export async function copyHistoryItem(historyId: string): Promise<void> {
  await invoke<void>('copy_history_item', { historyId });
}

export async function stitchHistoryItems(params: {
  historyIds: string[];
  options: MultiStitchOptions;
  action: 'save' | 'pin' | 'copy';
  targetPath?: string;
}): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('stitch_history_items', {
    historyIds: params.historyIds,
    options: params.options,
    action: params.action,
    targetPath: params.targetPath ?? null,
  });
}

export async function exportHistoryToPdf(params: {
  historyIds: string[];
  pageSizeMode: PdfPageSizeMode;
  targetPath?: string;
}): Promise<string> {
  return invoke<string>('export_history_to_pdf', {
    historyIds: params.historyIds,
    pageSizeMode: params.pageSizeMode,
    targetPath: params.targetPath ?? null,
  });
}

// ---------- v1.3.0 OCR History Search, Cloud Image Upload & Operation Guide ----------

export async function searchHistory(
  query: string,
  kind?: CaptureHistoryKind | null
): Promise<HistorySearchHit[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HistorySearchHit[]>('search_history', {
    query,
    kind: kind ?? null,
  });
}

export async function indexHistoryOcrBatch(maxItems?: number): Promise<BatchOcrIndexResult> {
  if (!isTauriRuntime()) {
    return { indexedCount: 0, skippedCount: 0, failedCount: 0, totalIndexed: 0 };
  }
  return invoke<BatchOcrIndexResult>('index_history_ocr_batch', {
    maxItems: maxItems ?? null,
  });
}

export async function exportOperationGuide(
  request: OperationGuideRequest
): Promise<OperationGuideResult> {
  return invoke<OperationGuideResult>('export_operation_guide', {
    request: {
      ...request,
      targetPath: request.targetPath ?? null,
    },
  });
}

export async function saveImageUploadConfig(
  config: ImageUploadConfig,
  secret?: string | null,
  clearSecret?: boolean
): Promise<ImageUploadConfig> {
  if (!isTauriRuntime()) {
    return {
      ...config,
      hasSecret: clearSecret ? false : Boolean(secret?.trim()) || config.hasSecret,
    };
  }
  return invoke<ImageUploadConfig>('save_image_upload_config', {
    config,
    secret: secret ?? null,
    clearSecret: clearSecret ?? null,
  });
}

export async function testImageUploadConfig(): Promise<ImageUploadResult> {
  return invoke<ImageUploadResult>('test_image_upload_config');
}

export async function uploadHistoryItem(historyId: string): Promise<ImageUploadResult> {
  return invoke<ImageUploadResult>('upload_history_item', { historyId });
}

export async function uploadCaptureRegion(
  frameId: string,
  cropRect: RectArea
): Promise<ImageUploadResult> {
  return invoke<ImageUploadResult>('upload_capture_region', { frameId, cropRect });
}

export async function uploadCaptureBinary(params: {
  bytes: Uint8Array;
  pixelFormat: BinaryPixelFormat;
  width?: number;
  height?: number;
  beautify?: BeautifyConfig;
}): Promise<ImageUploadResult> {
  const packed = packBinaryCommandPayload(
    {
      pixelFormat: params.pixelFormat,
      width: params.width ?? null,
      height: params.height ?? null,
      beautify: params.beautify ?? null,
    },
    params.bytes
  );
  return invoke<ImageUploadResult>('upload_capture_binary', packed);
}

// ---------- License, Trial & Paywall ----------

export async function getEntitlementStatus(): Promise<EntitlementStatus> {
  if (!isTauriRuntime()) return createDefaultEntitlementStatus();
  return invoke<EntitlementStatus>('get_entitlement_status');
}

export async function getFeatureTierMatrix(): Promise<FeatureTierSpec[]> {
  if (!isTauriRuntime()) return FEATURE_TIER_MATRIX;
  return invoke<FeatureTierSpec[]>('get_feature_tier_matrix');
}

export async function startFreeTrial(): Promise<EntitlementStatus> {
  return invoke<EntitlementStatus>('start_free_trial');
}

export async function activateLicenseKey(licenseKey: string): Promise<EntitlementStatus> {
  return invoke<EntitlementStatus>('activate_license_key', { licenseKey });
}

export async function deactivateLicenseKey(): Promise<EntitlementStatus> {
  return invoke<EntitlementStatus>('deactivate_license_key');
}

export async function activateLicenseOnline(licenseCode: string): Promise<EntitlementStatus> {
  return invoke<EntitlementStatus>('activate_license_online', { licenseCode });
}

export async function deactivateDeviceLicense(): Promise<EntitlementStatus> {
  return invoke<EntitlementStatus>('deactivate_device_license');
}

export async function loginFwptAccount(): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('login_fwpt_account');
}

export async function loginFwptAccountDirect(
  account: string,
  password: string
): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('login_fwpt_account_direct', {
    account,
    password,
  });
}

export async function registerFwptAccountDirect(
  username: string,
  password: string,
  email?: string,
  phone?: string
): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('register_fwpt_account_direct', {
    username,
    password,
    email: email || null,
    phone: phone || null,
  });
}

export async function cancelFwptAccountLogin(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('cancel_fwpt_account_login');
}

export async function logoutFwptAccount(): Promise<EntitlementStatus> {
  if (!isTauriRuntime()) return createDefaultEntitlementStatus();
  return invoke<EntitlementStatus>('logout_fwpt_account');
}

export async function getFwptAccountProfile(): Promise<FwptAccountProfile> {
  if (!isTauriRuntime()) return createDefaultFwptAccountProfile();
  return invoke<FwptAccountProfile>('get_fwpt_account_profile');
}

export async function syncFwptAccountLicense(): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('sync_fwpt_account_license');
}

export async function claimLicenseCodeToAccount(
  licenseCode: string
): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('claim_license_code_to_account', { licenseCode });
}

export async function unbindAccountDevice(
  licenseId: string,
  deviceIdHash: string
): Promise<AccountEntitlementsSnapshot> {
  if (!isTauriRuntime()) {
    return {
      profile: createDefaultFwptAccountProfile(),
      licenses: [],
      entitlement: createDefaultEntitlementStatus(),
      syncedAt: Date.now(),
    };
  }
  return invoke<AccountEntitlementsSnapshot>('unbind_account_device', {
    licenseId,
    deviceIdHash,
  });
}

export async function heartbeatRefreshLease(): Promise<LeaseHeartbeatResult> {
  if (!isTauriRuntime()) {
    return {
      refreshed: false,
      revoked: false,
      leaseExpiresAt: 0,
      message: '预览模式无需刷新离线授权',
      entitlement: createDefaultEntitlementStatus(),
    };
  }
  return invoke<LeaseHeartbeatResult>('heartbeat_refresh_lease');
}

export async function createInAppOrder(
  planId: string,
  payChannel: 'wechat' | 'alipay',
  contactEmail?: string
): Promise<InAppOrderSnapshot> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      orderId: `ORD-PREVIEW-${String(now).slice(-6)}`,
      planId,
      planName: '永久买断版',
      amountYuan: '48.00',
      payChannel,
      status: 'pending',
      guestAccessToken: 'preview-token',
      paymentTip: '扫码支付并备注订单号，确认后自动激活本机专业版',
      createdAt: now,
      expiresAt: now + 30 * 60 * 1000,
    };
  }
  return invoke<InAppOrderSnapshot>('create_in_app_order', {
    planId,
    payChannel,
    contactEmail: contactEmail?.trim() ? contactEmail.trim() : null,
  });
}

export async function pollInAppOrderStatus(
  orderId: string,
  guestToken?: string
): Promise<InAppOrderStatusResult> {
  if (!isTauriRuntime()) {
    return {
      orderId,
      status: 'pending',
      paid: false,
      autoActivated: false,
      licenseCode: '',
      message: '等待支付确认中…',
      entitlement: createDefaultEntitlementStatus(),
    };
  }
  return invoke<InAppOrderStatusResult>('poll_in_app_order_status', {
    orderId,
    guestToken: guestToken?.trim() ? guestToken.trim() : null,
  });
}

export async function getDeviceRequestCode(): Promise<string> {
  if (!isTauriRuntime()) {
    return 'hw2-preview000000000000000000000000';
  }
  return invoke<string>('get_device_request_code');
}

export async function openPaywall(
  triggerFeature?: ProFeatureKey,
  preserveCapture?: boolean
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_paywall', {
    triggerFeature: triggerFeature ?? null,
    preserveCapture: preserveCapture ?? null,
  });
}

export async function closePaywall(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_paywall');
}

export async function getPaywallTrigger(): Promise<ProFeatureKey | null> {
  if (!isTauriRuntime()) return null;
  return invoke<ProFeatureKey | null>('get_paywall_trigger');
}

export async function getLocalFunnelMetrics(): Promise<LocalFunnelMetrics> {
  if (!isTauriRuntime()) {
    return {
      paywallViews: 0,
      trialStarts: 0,
      trialConversions: 0,
      purchaseAttempts: 0,
      purchaseSuccesses: 0,
      featureGateHits: {},
      updatedAt: 0,
    };
  }
  return invoke<LocalFunnelMetrics>('get_local_funnel_metrics');
}

// ---------- Settings, Hotkeys, Privacy, Permissions & Diagnostics ----------

let inFlightSettingsPromise: Promise<AppSettings> | null = null;

export async function getAppSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) return createDefaultAppSettings();
  if (inFlightSettingsPromise) return inFlightSettingsPromise;
  const req = invoke<AppSettings>('get_app_settings').finally(() => {
    if (inFlightSettingsPromise === req) {
      inFlightSettingsPromise = null;
    }
  });
  inFlightSettingsPromise = req;
  return req;
}

export async function saveAppSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) return settings;
  return invoke<AppSettings>('save_app_settings', { settings });
}

export async function updateHotkeyBinding(
  action: HotkeyAction,
  shortcut: string,
  enabled: boolean
): Promise<HotkeyBinding[]> {
  return invoke<HotkeyBinding[]>('update_hotkey_binding', { action, shortcut, enabled });
}

export async function rebindHotkeys(
  bindings: HotkeyBinding[]
): Promise<HotkeyRegistrationReport[]> {
  if (!isTauriRuntime()) {
    return bindings.map((b) => ({
      action: b.action,
      shortcut: b.shortcut,
      registered: b.enabled,
    }));
  }
  return invoke<HotkeyRegistrationReport[]>('rebind_hotkeys', { bindings });
}

/** Releases PinShot's own global shortcuts while a new one is being recorded (auto-restores after 60s). */
export async function suspendGlobalHotkeys(suspend: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('suspend_global_hotkeys', { suspend });
}

export async function resetDefaultHotkeys(): Promise<HotkeyRegistrationReport[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HotkeyRegistrationReport[]>('reset_default_hotkeys');
}

export async function getHotkeyStatuses(): Promise<HotkeyRegistrationReport[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HotkeyRegistrationReport[]>('get_hotkey_statuses');
}

export async function showCornerToast(payload: CornerToastPayload): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('show_corner_toast', { payload });
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  return invoke<boolean>('set_autostart_enabled', { enabled });
}

export async function getPrivacyConsent(): Promise<PrivacyConsentState> {
  if (!isTauriRuntime()) {
    return { accepted: true, version: PRIVACY_POLICY_VERSION, acceptedAt: Date.now() };
  }
  return invoke<PrivacyConsentState>('get_privacy_consent');
}

export async function acceptPrivacyConsent(): Promise<PrivacyConsentState> {
  return invoke<PrivacyConsentState>('accept_privacy_consent');
}

export async function withdrawPrivacyConsent(): Promise<void> {
  await invoke<void>('withdraw_privacy_consent');
}

export async function completeOnboarding(startTrialNow: boolean): Promise<AppSettings> {
  return invoke<AppSettings>('complete_onboarding', { startTrialNow });
}

export async function dismissRatingPrompt(): Promise<AppSettings> {
  return invoke<AppSettings>('dismiss_rating_prompt');
}

export async function getPlatformPermissions(): Promise<PlatformPermissions> {
  if (!isTauriRuntime()) {
    return {
      screenCaptureGranted: true,
      accessibilityGranted: true,
      nativeOcrAvailable: true,
      platformName: 'Desktop Preview',
    };
  }
  return invoke<PlatformPermissions>('get_platform_permissions');
}

export async function requestScreenCapturePermission(): Promise<boolean> {
  return invoke<boolean>('request_screen_capture_permission');
}

export async function buildSupportDiagnostics(): Promise<string> {
  return invoke<string>('build_support_diagnostics');
}

export async function copySupportDiagnostics(): Promise<string> {
  return invoke<string>('copy_support_diagnostics');
}

export async function checkForUpdates(): Promise<UpdateCheckResult> {
  if (!isTauriRuntime()) {
    return {
      currentVersion: APP_VERSION,
      latestVersion: APP_VERSION,
      hasUpdate: false,
      releaseUrl: LANDING_PAGE_URL,
      notes: `当前已是最新版本 v${APP_VERSION}`,
      checkedAt: Date.now(),
    };
  }
  return invoke<UpdateCheckResult>('check_for_updates');
}

export async function installAppUpdate(): Promise<string> {
  if (!isTauriRuntime()) {
    return '预览模式不支持自动安装更新';
  }
  return invoke<string>('install_app_update');
}

export async function showMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('show_main_window');
}

export async function notifyWindowReady(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>('notify_window_ready');
  } catch {
    // Non-fatal in legacy / non-Tauri environments
  }
}

// ---------- Clipboard Manager, Paste Stack, Teleprompter & Staging Shelf ----------

export async function listClipboardEntries(params?: {
  query?: string;
  kind?: ClipboardItemKind | null;
  pinnedOnly?: boolean;
  sourceApp?: string | null;
}): Promise<ClipboardEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ClipboardEntry[]>('list_clipboard_entries', {
    query: params?.query ?? null,
    kind: params?.kind ?? null,
    pinnedOnly: params?.pinnedOnly ?? null,
    sourceApp: params?.sourceApp ?? null,
  });
}

export async function getClipboardStatus(): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return {
      enabled: true,
      paused: false,
      totalItems: 0,
      pinnedItems: 0,
      maxItems: 200,
      queueMode: false,
      queueLength: 0,
      autoBurnSeconds: 300,
    };
  }
  return invoke<ClipboardMonitorStatus>('get_clipboard_status');
}

export async function setClipboardPaused(paused: boolean): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return {
      enabled: true,
      paused,
      totalItems: 0,
      pinnedItems: 0,
      maxItems: 200,
      queueMode: false,
      queueLength: 0,
      autoBurnSeconds: 300,
    };
  }
  return invoke<ClipboardMonitorStatus>('set_clipboard_paused', { paused });
}

export async function setClipboardQueueMode(enabled: boolean): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return {
      enabled: true,
      paused: false,
      totalItems: 0,
      pinnedItems: 0,
      maxItems: 200,
      queueMode: enabled,
      queueLength: 0,
      autoBurnSeconds: 300,
    };
  }
  return invoke<ClipboardMonitorStatus>('set_clipboard_queue_mode', { enabled });
}

export async function getClipboardQueue(): Promise<ClipboardEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ClipboardEntry[]>('get_clipboard_queue');
}

export async function enqueueClipboardEntries(entryIds: string[]): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return getClipboardStatus();
  }
  return invoke<ClipboardMonitorStatus>('enqueue_clipboard_entries', { entryIds });
}

export async function removeClipboardQueueItem(entryId: string): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return getClipboardStatus();
  }
  return invoke<ClipboardMonitorStatus>('remove_clipboard_queue_item', { entryId });
}

export async function clearClipboardQueue(): Promise<ClipboardMonitorStatus> {
  if (!isTauriRuntime()) {
    return getClipboardStatus();
  }
  return invoke<ClipboardMonitorStatus>('clear_clipboard_queue');
}

export async function popPasteStackNext(): Promise<ClipboardEntry | null> {
  if (!isTauriRuntime()) return null;
  return invoke<ClipboardEntry | null>('pop_paste_stack_next');
}

export async function copyClipboardEntry(
  entryId: string,
  plainText?: boolean
): Promise<ClipboardEntry> {
  return invoke<ClipboardEntry>('copy_clipboard_entry', {
    entryId,
    plainText: plainText ?? null,
  });
}

export async function transformAndCopyClipboardEntry(
  entryId: string,
  transform: ClipboardTextTransform
): Promise<string> {
  return invoke<string>('transform_and_copy_clipboard_entry', {
    entryId,
    transform,
  });
}

export async function mergeCopyClipboardEntries(
  entryIds: string[],
  separator?: string
): Promise<string> {
  return invoke<string>('merge_copy_clipboard_entries', {
    entryIds,
    separator: separator ?? null,
  });
}

export async function pinClipboardEntry(entryId: string): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('pin_clipboard_entry', { entryId });
}

export async function reAnnotateClipboardEntry(entryId: string): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('re_annotate_clipboard_entry', { entryId });
}

export async function toggleClipboardEntryPinned(entryId: string): Promise<ClipboardEntry> {
  return invoke<ClipboardEntry>('toggle_clipboard_entry_pinned', { entryId });
}

export async function updateClipboardEntryNote(
  entryId: string,
  note: string,
  textContent?: string | null
): Promise<ClipboardEntry> {
  return invoke<ClipboardEntry>('update_clipboard_entry_note', {
    entryId,
    note,
    textContent: textContent ?? null,
  });
}

export async function addManualClipboardSnippet(
  text: string,
  note?: string,
  pinned?: boolean
): Promise<ClipboardEntry> {
  return invoke<ClipboardEntry>('add_manual_clipboard_snippet', {
    text,
    note: note ?? null,
    pinned: pinned ?? null,
  });
}

export async function deleteClipboardEntry(entryId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('delete_clipboard_entry', { entryId });
}

export async function clearClipboardEntries(keepPinned: boolean = true): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>('clear_clipboard_entries', { keepPinned });
}

export async function openClipboardPopup(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_clipboard_popup');
}

export async function closeClipboardPopup(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_clipboard_popup');
}

export async function openTeleprompterWithText(text?: string | null): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_teleprompter_with_text', { text: text ?? null });
}

export async function getTeleprompterText(): Promise<string> {
  if (!isTauriRuntime()) return '';
  return invoke<string>('get_teleprompter_text');
}

export async function setTeleprompterText(text: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('set_teleprompter_text', { text });
}

export async function closeTeleprompterWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_teleprompter_window');
}

export async function listStagingShelf(): Promise<StagingShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<StagingShelfItem[]>('list_staging_shelf');
}

export async function addToStagingShelf(item: StagingShelfItem): Promise<StagingShelfItem[]> {
  if (!isTauriRuntime()) return [item];
  return invoke<StagingShelfItem[]>('add_to_staging_shelf', { item });
}

export async function removeFromStagingShelf(itemId: string): Promise<StagingShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<StagingShelfItem[]>('remove_from_staging_shelf', { itemId });
}

export async function clearStagingShelf(): Promise<StagingShelfItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<StagingShelfItem[]>('clear_staging_shelf');
}

// ---------- Local In-Memory Bidirectional Privacy Redaction Vault ----------

export async function getPrivacyVaultStatus(): Promise<PrivacyVaultStatus> {
  if (!isTauriRuntime()) {
    return { activeMappingCount: 0, customTerms: [], previews: [] };
  }
  return invoke<PrivacyVaultStatus>('get_privacy_vault_status');
}

export async function setPrivacyVaultCustomTerms(terms: string[]): Promise<PrivacyVaultStatus> {
  if (!isTauriRuntime()) {
    return { activeMappingCount: 0, customTerms: terms, previews: [] };
  }
  return invoke<PrivacyVaultStatus>('set_privacy_vault_custom_terms', { terms });
}

export async function clearPrivacyVault(clearCustomTerms?: boolean): Promise<PrivacyVaultStatus> {
  if (!isTauriRuntime()) {
    return { activeMappingCount: 0, customTerms: [], previews: [] };
  }
  return invoke<PrivacyVaultStatus>('clear_privacy_vault', {
    clearCustomTerms: clearCustomTerms ?? false,
  });
}

export async function anonymizeTextWithVault(
  text?: string | null,
  copyToClipboard?: boolean
): Promise<VaultAnonymizeResult> {
  return invoke<VaultAnonymizeResult>('anonymize_text_with_vault', {
    text: text ?? null,
    copyToClipboard: copyToClipboard ?? true,
  });
}

export async function restoreTextWithVault(
  text?: string | null,
  copyToClipboard?: boolean
): Promise<VaultRestoreResult> {
  return invoke<VaultRestoreResult>('restore_text_with_vault', {
    text: text ?? null,
    copyToClipboard: copyToClipboard ?? true,
  });
}

// ---------- BYO In-Place Screen Translation & Rendered PNG Actions ----------

export async function saveTranslationConfig(
  config: TranslationConfig,
  secret?: string | null,
  clearSecret?: boolean
): Promise<TranslationConfig> {
  return invoke<TranslationConfig>('save_translation_config', {
    config,
    secret: secret ?? null,
    clearSecret: clearSecret ?? false,
  });
}

export async function testTranslationConfig(
  config: TranslationConfig,
  secretOverride?: string | null
): Promise<string> {
  return invoke<string>('test_translation_config', {
    config,
    secretOverride: secretOverride ?? null,
  });
}

export async function translateOcrBlocks(
  blocks: OcrTextBlock[],
  targetLang?: string | null
): Promise<ScreenTranslationResult> {
  return invoke<ScreenTranslationResult>('translate_ocr_blocks', {
    blocks,
    targetLang: targetLang ?? null,
  });
}

export async function storeRenderedPngFrame(pngBytes: Uint8Array): Promise<string> {
  return invoke<string>('store_rendered_png_frame', pngBytes);
}

export async function copyRenderedPng(pngBytes: Uint8Array): Promise<void> {
  await invoke<void>('copy_rendered_png', pngBytes);
}

export async function saveRenderedPng(
  pngBytes: Uint8Array,
  targetPath?: string | null,
  tag?: string | null
): Promise<string> {
  const packed = packBinaryCommandPayload(
    { targetPath: targetPath ?? null, tag: tag ?? null },
    pngBytes
  );
  return invoke<string>('save_rendered_png', packed);
}

// ---------- Click-Driven Auto SOP Recorder ----------

export async function startSopRecording(params?: {
  title?: string | null;
  captureActiveWindow?: boolean;
}): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('start_sop_recording', {
    title: params?.title ?? null,
    captureActiveWindow: params?.captureActiveWindow ?? true,
  });
}

export async function getSopRecordingState(): Promise<SopRecorderState> {
  if (!isTauriRuntime()) {
    return {
      status: 'idle',
      sessionId: '',
      title: '',
      stepCount: 0,
      elapsedMs: 0,
      captureActiveWindow: true,
      capturedHistoryIds: [],
      lastStepTitle: '',
      statusMessage: '',
    };
  }
  return invoke<SopRecorderState>('get_sop_recording_state');
}

export async function pauseOrResumeSopRecording(): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('pause_or_resume_sop_recording');
}

export async function captureSopManualStep(): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('capture_sop_manual_step');
}

export async function undoLastSopStep(): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('undo_last_sop_step');
}

export async function setSopCaptureActiveWindow(
  captureActiveWindow: boolean
): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('set_sop_capture_active_window', { captureActiveWindow });
}

export async function finishSopRecording(): Promise<SopRecorderState> {
  return invoke<SopRecorderState>('finish_sop_recording');
}

export async function cancelSopRecording(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('cancel_sop_recording');
}

// ---------- Single-Monitor Split-Screen Reference Dock & Dual-Image Compare ----------

export async function getSplitDockState(): Promise<SplitDockState> {
  if (!isTauriRuntime()) return createDefaultSplitDockState();
  return invoke<SplitDockState>('get_split_dock_state');
}

export async function openOrToggleSplitDock(params?: {
  edge?: SplitDockEdge | null;
  displayId?: number | null;
}): Promise<SplitDockState> {
  if (!isTauriRuntime()) return { ...createDefaultSplitDockState(), open: true };
  return invoke<SplitDockState>('open_or_toggle_split_dock', {
    edge: params?.edge ?? null,
    displayId: params?.displayId ?? null,
  });
}

export async function closeSplitDock(): Promise<SplitDockState> {
  if (!isTauriRuntime()) return createDefaultSplitDockState();
  return invoke<SplitDockState>('close_split_dock');
}

export async function setSplitDockCollapsed(collapsed: boolean): Promise<SplitDockState> {
  if (!isTauriRuntime()) return { ...createDefaultSplitDockState(), open: true, collapsed };
  return invoke<SplitDockState>('set_split_dock_collapsed', { collapsed });
}

export async function updateSplitDockLayout(params: {
  edge?: SplitDockEdge | null;
  widthLogical?: number | null;
  reserveWorkArea?: boolean | null;
  excludeFromCapture?: boolean | null;
  displayId?: number | null;
}): Promise<SplitDockState> {
  if (!isTauriRuntime()) {
    return {
      ...createDefaultSplitDockState(),
      open: true,
      edge: params.edge ?? 'right',
      widthLogical: params.widthLogical ?? 380,
      reserveWorkArea: params.reserveWorkArea ?? true,
      excludeFromCapture: params.excludeFromCapture ?? true,
    };
  }
  return invoke<SplitDockState>('update_split_dock_layout', {
    edge: params.edge ?? null,
    widthLogical: params.widthLogical ?? null,
    reserveWorkArea: params.reserveWorkArea ?? null,
    excludeFromCapture: params.excludeFromCapture ?? null,
    displayId: params.displayId ?? null,
  });
}

export async function fitActiveWindowBesideDock(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>('fit_active_window_beside_dock');
}

export async function addItemToSplitDock(params: {
  sourceKind: 'pin' | 'all_pins' | 'history' | 'clipboard' | 'frame' | 'text' | 'file';
  sourceId?: string | null;
  text?: string | null;
}): Promise<SplitDockState> {
  if (!isTauriRuntime()) return { ...createDefaultSplitDockState(), open: true };
  return invoke<SplitDockState>('add_item_to_split_dock', {
    sourceKind: params.sourceKind,
    sourceId: params.sourceId ?? null,
    text: params.text ?? null,
  });
}

export async function popDockItemToPin(itemId: string): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('pop_dock_item_to_pin', { itemId });
}

export async function removeSplitDockItem(itemId: string): Promise<SplitDockState> {
  if (!isTauriRuntime()) return createDefaultSplitDockState();
  return invoke<SplitDockState>('remove_split_dock_item', { itemId });
}

export async function reorderSplitDockItem(
  itemId: string,
  direction: -1 | 1
): Promise<SplitDockState> {
  if (!isTauriRuntime()) return createDefaultSplitDockState();
  return invoke<SplitDockState>('reorder_split_dock_item', { itemId, direction });
}

export async function clearSplitDockItems(): Promise<SplitDockState> {
  if (!isTauriRuntime()) return createDefaultSplitDockState();
  return invoke<SplitDockState>('clear_split_dock_items');
}

export async function copySplitDockItem(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('copy_split_dock_item', { itemId });
}

export async function saveSplitDockItem(
  itemId: string,
  targetPath?: string | null
): Promise<string> {
  if (!isTauriRuntime()) return targetPath ?? '';
  return invoke<string>('save_split_dock_item', {
    itemId,
    targetPath: targetPath ?? null,
  });
}

export async function getSplitCompareSession(): Promise<SplitCompareSession> {
  if (!isTauriRuntime()) {
    return { left: null, right: null, defaultMode: 'curtain', updatedAt: 0 };
  }
  return invoke<SplitCompareSession>('get_split_compare_session');
}

export async function openSplitCompare(params?: {
  leftSourceKind?: string | null;
  leftSourceId?: string | null;
  rightSourceKind?: string | null;
  rightSourceId?: string | null;
  mode?: CompareViewMode | null;
}): Promise<SplitCompareSession> {
  if (!isTauriRuntime()) {
    return { left: null, right: null, defaultMode: params?.mode ?? 'curtain', updatedAt: Date.now() };
  }
  return invoke<SplitCompareSession>('open_split_compare', {
    leftSourceKind: params?.leftSourceKind ?? null,
    leftSourceId: params?.leftSourceId ?? null,
    rightSourceKind: params?.rightSourceKind ?? null,
    rightSourceId: params?.rightSourceId ?? null,
    mode: params?.mode ?? null,
  });
}

export async function setSplitCompareSlot(params: {
  slot: 'left' | 'right';
  sourceKind: 'pin' | 'history' | 'clipboard' | 'dock' | 'file' | 'frame';
  sourceId?: string | null;
}): Promise<SplitCompareSession> {
  return invoke<SplitCompareSession>('set_split_compare_slot', {
    slot: params.slot,
    sourceKind: params.sourceKind,
    sourceId: params.sourceId ?? null,
  });
}

export async function swapSplitCompareSlots(): Promise<SplitCompareSession> {
  return invoke<SplitCompareSession>('swap_split_compare_slots');
}

// ---------- Storage Locations & Cloud Drive / NAS Sync ----------

export async function getStorageOverview(): Promise<StorageOverviewStatus> {
  if (!isTauriRuntime()) {
    return createDefaultStorageOverviewStatus();
  }
  return invoke<StorageOverviewStatus>('get_storage_overview');
}

export async function updateStorageLocations(
  locations: StorageLocationsConfig,
  migrateExisting: boolean = true
): Promise<StorageOverviewStatus> {
  if (!isTauriRuntime()) {
    return {
      ...createDefaultStorageOverviewStatus(),
      effectiveImagesDir: locations.imagesDir,
      effectiveVideosDir: locations.videosDir,
      effectiveClipboardDir: locations.clipboardDir,
      imagesUsingCustom: locations.imagesDir.trim().length > 0,
      videosUsingCustom: locations.videosDir.trim().length > 0,
      clipboardUsingCustom: locations.clipboardDir.trim().length > 0,
    };
  }
  return invoke<StorageOverviewStatus>('update_storage_locations', {
    locations,
    migrateExisting,
  });
}

export async function openStorageDirectory(
  target: 'images' | 'videos' | 'clipboard' | 'root' | 'appdata'
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_storage_directory', { target });
}

export async function syncStorageToCloudNas(
  scope?: 'all' | 'images' | 'videos' | 'clipboard'
): Promise<CloudNasSyncReport> {
  if (!isTauriRuntime()) {
    return {
      imagesUploaded: 0,
      videosUploaded: 0,
      clipboardEntriesSynced: 0,
      clipboardImagesUploaded: 0,
      bytesTransferred: 0,
      syncedAt: Date.now(),
      message: '预览模式无法连接远端云盘或 NAS',
    };
  }
  return invoke<CloudNasSyncReport>('sync_storage_to_cloud_nas', {
    scope: scope ?? null,
  });
}

export async function pullClipboardFromCloudNas(): Promise<CloudNasSyncReport> {
  if (!isTauriRuntime()) {
    return {
      imagesUploaded: 0,
      videosUploaded: 0,
      clipboardEntriesSynced: 0,
      clipboardImagesUploaded: 0,
      bytesTransferred: 0,
      syncedAt: Date.now(),
      message: '预览模式无法连接远端云盘或 NAS',
    };
  }
  return invoke<CloudNasSyncReport>('pull_clipboard_from_cloud_nas');
}

// ---------- Authenticated Feedback & Self-Service Account Cancellation ----------

export async function submitFwptFeedback(
  input: FwptFeedbackInput
): Promise<{ data?: { ticket_no?: string; guest?: boolean } }> {
  if (!isTauriRuntime()) {
    return { data: { guest: true, ticket_no: 'FB-PREVIEW' } };
  }
  return invoke<{ data?: { ticket_no?: string; guest?: boolean } }>('submit_fwpt_feedback', {
    input,
  });
}

export async function listFwptFeedbacks(): Promise<FwptFeedbackMineResponse> {
  if (!isTauriRuntime()) {
    return { items: [], unread_count: 0 };
  }
  return invoke<FwptFeedbackMineResponse>('list_fwpt_feedbacks');
}

export async function markFwptFeedbackRead(
  feedbackId: number | null,
  all: boolean = false
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('mark_fwpt_feedback_read', {
    feedbackId,
    all,
  });
}

export async function deleteFwptAccountDirect(password: string): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error('请在桌面客户端登录账号后执行注销');
  }
  return invoke<string>('delete_fwpt_account_direct', { password });
}

// ---------- Universal Photo Viewer & Studio Commands ----------

export async function openPhotoInEditor(filePath: string): Promise<PhotoEditorSession> {
  return invoke<PhotoEditorSession>('open_photo_in_editor', { filePath });
}

export async function openPhotoFolderInViewer(folderPath: string): Promise<PhotoEditorSession> {
  return invoke<PhotoEditorSession>('open_photo_folder_in_viewer', { folderPath });
}

export async function openPhotoViewerEmpty(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_photo_viewer_empty');
}

export async function isPhotoViewerStandalone(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>('is_photo_viewer_standalone').catch(() => false);
}

export async function openMainDashboardFromViewer(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_main_dashboard_from_viewer');
}

export async function createPhotoViewerShortcut(): Promise<string> {
  if (!isTauriRuntime()) return '桌面快捷方式仅在桌面客户端可用';
  return invoke<string>('create_photo_viewer_shortcut');
}

export async function photoExtractIcoEntry(
  filePath: string,
  entryIndex: number
): Promise<string> {
  return invoke<string>('photo_extract_ico_entry', { filePath, entryIndex });
}

export async function photoExtractPdfImages(
  filePath: string,
  targetDir: string
): Promise<number> {
  return invoke<number>('photo_extract_pdf_images', { filePath, targetDir });
}

export async function photoFindDuplicatesInFolder(
  folderPath: string,
  maxHamming = 6
): Promise<PhotoDuplicateScanResult> {
  return invoke<PhotoDuplicateScanResult>('photo_find_duplicates_in_folder', {
    folderPath,
    maxHamming,
  });
}

export async function photoSetWallpaper(filePath: string): Promise<string> {
  return invoke<string>('photo_set_wallpaper', { filePath });
}

export async function photoRenameFile(
  filePath: string,
  newName: string
): Promise<PhotoEditorSession> {
  return invoke<PhotoEditorSession>('photo_rename_file', { filePath, newName });
}

export async function photoTrashFile(filePath: string): Promise<PhotoEditorSession | null> {
  return invoke<PhotoEditorSession | null>('photo_trash_file', { filePath });
}

export async function photoRevealInFolder(filePath: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('photo_reveal_in_folder', { filePath });
}

export async function photoExtractAnimationFrame(
  filePath: string,
  frameIndex: number
): Promise<string> {
  return invoke<string>('photo_extract_animation_frame', { filePath, frameIndex });
}

export async function photoExportAnimationFrames(
  filePath: string,
  targetDir: string
): Promise<number> {
  return invoke<number>('photo_export_animation_frames', { filePath, targetDir });
}

export async function photoBatchProcess(request: PhotoBatchRequest): Promise<PhotoBatchResult> {
  return invoke<PhotoBatchResult>('photo_batch_process', { request });
}

export async function photoPrefetchSibling(filePath: string): Promise<void> {
  if (!isTauriRuntime() || !filePath) return;
  await invoke<void>('photo_prefetch_sibling', { filePath }).catch(() => {});
}

export async function pickMultipleImagePaths(
  title = '选择多张图片进行批量处理'
): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const selected = await openFileDialog({
    title,
    multiple: true,
    directory: false,
    filters: [
      {
        name: '全部常见照片与图片格式',
        extensions: [...SUPPORTED_PHOTO_EXTENSIONS],
      },
    ],
  });
  if (Array.isArray(selected)) {
    return selected.filter((p): p is string => typeof p === 'string' && p.length > 0);
  }
  return [];
}

export async function openFrameInPhotoEditor(
  frameId: string,
  title?: string
): Promise<PhotoEditorSession> {
  return invoke<PhotoEditorSession>('open_frame_in_photo_editor', {
    frameId,
    title: title ?? null,
  });
}

export async function openHistoryItemInPhotoEditor(historyId: string): Promise<PhotoEditorSession> {
  return invoke<PhotoEditorSession>('open_history_item_in_photo_editor', { historyId });
}

export async function getActivePhotoEditorSession(): Promise<PhotoEditorSession | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PhotoEditorSession | null>('get_active_photo_editor_session');
}

export async function closePhotoEditor(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_photo_editor');
}

export async function saveEditedPhotoBinary(params: {
  rgbaBytes?: Uint8Array;
  pngBytes?: Uint8Array;
  width?: number;
  height?: number;
  format: PhotoExportFormat;
  quality?: number;
  targetPath?: string | null;
  overwriteOriginal?: boolean;
  sourcePath?: string | null;
  title?: string;
  saveToHistory?: boolean;
}): Promise<string> {
  const payload = params.rgbaBytes ?? params.pngBytes ?? new Uint8Array(0);
  const pixelFormat = params.rgbaBytes ? 'rgba8' : 'png';
  const packed = packBinaryCommandPayload(
    {
      pixelFormat,
      width: params.width,
      height: params.height,
      format: params.format,
      quality: params.quality ?? 92,
      targetPath: params.targetPath ?? null,
      overwriteOriginal: params.overwriteOriginal ?? false,
      sourcePath: params.sourcePath ?? null,
      title: params.title ?? '',
      saveToHistory: params.saveToHistory ?? true,
    },
    payload
  );
  return invoke<string>('save_edited_photo_binary', packed);
}

export async function copyEditedPhotoBinary(params: {
  rgbaBytes?: Uint8Array;
  pngBytes?: Uint8Array;
  width?: number;
  height?: number;
}): Promise<string> {
  const payload = params.rgbaBytes ?? params.pngBytes ?? new Uint8Array(0);
  const pixelFormat = params.rgbaBytes ? 'rgba8' : 'png';
  const packed = packBinaryCommandPayload(
    {
      pixelFormat,
      width: params.width,
      height: params.height,
    },
    payload
  );
  return invoke<string>('copy_edited_photo_binary', packed);
}

export async function pinEditedPhotoBinary(params: {
  rgbaBytes?: Uint8Array;
  pngBytes?: Uint8Array;
  width?: number;
  height?: number;
}): Promise<PinWindowMeta> {
  const payload = params.rgbaBytes ?? params.pngBytes ?? new Uint8Array(0);
  const pixelFormat = params.rgbaBytes ? 'rgba8' : 'png';
  const packed = packBinaryCommandPayload(
    {
      pixelFormat,
      width: params.width,
      height: params.height,
    },
    payload
  );
  return invoke<PinWindowMeta>('pin_edited_photo_binary', packed);
}

export async function uploadEditedPhotoBinary(params: {
  rgbaBytes?: Uint8Array;
  pngBytes?: Uint8Array;
  width?: number;
  height?: number;
  title?: string;
}): Promise<ImageUploadResult> {
  const payload = params.rgbaBytes ?? params.pngBytes ?? new Uint8Array(0);
  const pixelFormat = params.rgbaBytes ? 'rgba8' : 'png';
  const packed = packBinaryCommandPayload(
    {
      pixelFormat,
      width: params.width,
      height: params.height,
      title: params.title ?? 'Photo',
    },
    payload
  );
  return invoke<ImageUploadResult>('upload_edited_photo_binary', packed);
}

export async function getInitialLocale(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<string | null>('get_initial_locale');
  } catch {
    return null;
  }
}

export async function broadcastLocaleChanged(locale: string): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await emit('locale-changed', locale);
  } catch {
    // Ignore when running outside full Tauri event bus
  }
}

export async function broadcastMediaPlayerPrefsUpdated(prefs: unknown): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await emit('media-player-prefs-updated', prefs);
  } catch {
    // Ignore when running outside full Tauri event bus
  }
}

export async function scanLocalMediaFolder(
  folderPath: string,
  recursive = true
): Promise<LocalMediaQueueEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalMediaQueueEntry[]>('scan_local_media_folder', {
    folderPath,
    recursive,
  });
}

export async function broadcastMediaQueueUpdated(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>('broadcast_media_queue_updated');
  } catch {
    // Ignore when running outside full Tauri event bus
  }
}

export async function syncAppLocale(locale: string): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>('sync_app_locale', { locale });
  } catch {
    // Non-fatal in non-Tauri or test runtimes
  }
}

// ============================================================================
// v1.12.0 Universal Media Player, Offline Whisper AI Subtitles & Poster Wall
// ============================================================================

export async function pickLocalMediaFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    title: '选择视频或音频文件（全格式支持）',
    filters: [
      {
        name: '全部视频与音频格式',
        extensions: [...ALL_PLAYABLE_MEDIA_EXTENSIONS],
      },
      { name: '所有文件', extensions: ['*'] },
    ],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickLocalSubtitleFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    title: '选择外挂字幕文件（SRT / ASS / VTT / LRC）',
    filters: [
      { name: '字幕与歌词文件', extensions: [...ALL_SUBTITLE_FILE_EXTENSIONS] },
    ],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickLocalFontFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    title: '选择外挂字幕字体（TTF / OTF / WOFF2）',
    filters: [
      { name: '字体文件', extensions: [...ALL_FONT_FILE_EXTENSIONS] },
    ],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickLocalBackgroundImage(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    title: '选择影音自定义背景图片',
    filters: [
      { name: '图片文件', extensions: ['png', 'jpg', 'jpeg', 'jpe', 'jfif', 'webp', 'gif', 'bmp', 'avif'] },
    ],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickSaveExportFilePath(
  title: string,
  defaultName: string,
  filterName: string,
  extensions: string[]
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await saveFileDialog({
    title,
    defaultPath: defaultName,
    filters: [{ name: filterName, extensions }],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function openMediaFileInPlayer(
  path: string,
  openWindow = false
): Promise<MediaPlayerSession> {
  return invoke<MediaPlayerSession>('open_media_file_in_player', { path, openWindow });
}

export async function openPosterItemInPlayer(
  itemId: string,
  openWindow = false
): Promise<MediaPlayerSession> {
  return invoke<MediaPlayerSession>('open_poster_item_in_player', { itemId, openWindow });
}

export async function getActiveMediaPlayerSession(): Promise<MediaPlayerSession | null> {
  if (!isTauriRuntime()) return null;
  return invoke<MediaPlayerSession | null>('get_active_media_player_session');
}

export async function openMediaPlayerPopout(): Promise<void> {
  await invoke<void>('open_media_player_popout');
}

export async function closeMediaPlayerWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_media_player_window');
}

export async function loadSubtitleFile(
  pathOrUrl: string,
  sourceId?: string,
  isRemote = false
): Promise<ParsedSubtitleDocument> {
  return invoke<ParsedSubtitleDocument>('load_subtitle_file', {
    pathOrUrl,
    sourceId: sourceId ?? null,
    isRemote,
  });
}

export async function extractEmbeddedMediaSubtitle(
  ticketId: string,
  subOrdinal: number,
  preferredFormat = 'srt'
): Promise<ParsedSubtitleDocument> {
  return invoke<ParsedSubtitleDocument>('extract_embedded_media_subtitle', {
    ticketId,
    subOrdinal,
    preferredFormat,
  });
}

export async function registerExternalFontFile(path: string): Promise<RegisteredFontAsset> {
  return invoke<RegisteredFontAsset>('register_external_font_file', { path });
}

export async function getMediaCustomBackground(): Promise<MediaCustomBgInfo> {
  if (!isTauriRuntime()) {
    return { installed: false, fileName: '', imageUrl: '', sizeBytes: 0 };
  }
  return invoke<MediaCustomBgInfo>('get_media_custom_background');
}

export async function setMediaCustomBackground(path: string): Promise<MediaCustomBgInfo> {
  return invoke<MediaCustomBgInfo>('set_media_custom_background', { path });
}

export async function clearMediaCustomBackground(): Promise<MediaCustomBgInfo> {
  if (!isTauriRuntime()) {
    return { installed: false, fileName: '', imageUrl: '', sizeBytes: 0 };
  }
  return invoke<MediaCustomBgInfo>('clear_media_custom_background');
}

export async function saveMediaPlaybackProgress(
  itemId: string,
  positionMs: number,
  durationMs: number
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('save_media_playback_progress', { itemId, positionMs, durationMs });
}

export async function getWhisperEngineStatus(): Promise<WhisperEngineStatus> {
  if (!isTauriRuntime()) {
    return {
      binaryInstalled: false,
      binaryPath: '',
      sourceKind: 'none',
      activeModelId: 'base',
      activeModelPath: '',
      detectedBinaries: [],
      models: [],
    };
  }
  return invoke<WhisperEngineStatus>('get_whisper_engine_status');
}

export async function ensureWhisperEngineReady(useMirror = true): Promise<WhisperEngineStatus> {
  if (!isTauriRuntime()) {
    return getWhisperEngineStatus();
  }
  return invoke<WhisperEngineStatus>('ensure_whisper_engine_ready', { useMirror });
}

export async function enableWhisperBinary(binaryPath: string): Promise<WhisperEngineStatus> {
  return invoke<WhisperEngineStatus>('enable_whisper_binary', { binaryPath });
}

export async function setActiveWhisperModel(modelId: string): Promise<WhisperEngineStatus> {
  return invoke<WhisperEngineStatus>('set_active_whisper_model', { modelId });
}

export async function deleteWhisperModel(modelId: string): Promise<WhisperEngineStatus> {
  return invoke<WhisperEngineStatus>('delete_whisper_model', { modelId });
}

export async function downloadWhisperModel(
  modelId: string,
  useMirror = true
): Promise<WhisperEngineStatus> {
  return invoke<WhisperEngineStatus>('download_whisper_model', { modelId, useMirror });
}

export async function startWhisperRealtimeTranscribe(params: {
  ticketId: string;
  sessionId: string;
  language?: string;
  startSec?: number;
  durationTotalSec?: number;
  chunkSec?: number;
  autoTranslate?: boolean;
  targetLang?: string;
  chineseScript?: string;
}): Promise<void> {
  await invoke<void>('start_whisper_realtime_transcribe', params);
}

export async function cancelWhisperTranscribe(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('cancel_whisper_transcribe');
}

export async function translateSubtitleCues(
  cues: BilingualSubtitleCue[],
  targetLang = 'zh-CN',
  chineseScript?: string
): Promise<BilingualSubtitleCue[]> {
  return invoke<BilingualSubtitleCue[]>('translate_subtitle_cues', {
    cues,
    targetLang,
    chineseScript: chineseScript ?? null,
  });
}

export async function lookupStudyWord(
  word: string,
  contextSentence?: string,
  useAiContext = false
): Promise<WordLookupResult> {
  return invoke<WordLookupResult>('lookup_study_word', {
    word,
    contextSentence: contextSentence ?? null,
    useAiContext,
  });
}

export async function listVocabCards(): Promise<VocabCardItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<VocabCardItem[]>('list_vocab_cards');
}

export async function saveVocabCard(card: VocabCardItem): Promise<VocabCardItem[]> {
  return invoke<VocabCardItem[]>('save_vocab_card', { card });
}

export async function deleteVocabCard(cardId: string): Promise<VocabCardItem[]> {
  return invoke<VocabCardItem[]>('delete_vocab_card', { cardId });
}

export async function toggleVocabMastered(cardId: string): Promise<VocabCardItem[]> {
  return invoke<VocabCardItem[]>('toggle_vocab_mastered', { cardId });
}

export async function exportVocabCards(
  format: 'anki' | 'markdown',
  targetPath: string
): Promise<string> {
  return invoke<string>('export_vocab_cards', { format, targetPath });
}

export async function exportBilingualSubtitleFile(
  cues: BilingualSubtitleCue[],
  format: 'srt' | 'ass' | 'lrc',
  fontName: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('export_bilingual_subtitle_file', {
    cues,
    format,
    fontName,
    targetPath,
  });
}

export async function getMediaSourcePresets(): Promise<MediaSourcePreset[]> {
  if (!isTauriRuntime()) return [];
  return invoke<MediaSourcePreset[]>('get_media_source_presets');
}

export async function listMediaSources(): Promise<MediaSourceConfig[]> {
  if (!isTauriRuntime()) return [];
  return invoke<MediaSourceConfig[]>('list_media_sources');
}

export async function saveMediaSource(
  config: MediaSourceConfig,
  secret?: string,
  clearSecret = false
): Promise<MediaSourceConfig[]> {
  return invoke<MediaSourceConfig[]>('save_media_source', {
    config,
    secret: secret ?? null,
    clearSecret,
  });
}

export async function deleteMediaSource(sourceId: string): Promise<MediaSourceConfig[]> {
  return invoke<MediaSourceConfig[]>('delete_media_source', { sourceId });
}

export async function testMediaSourceConnection(
  config: MediaSourceConfig,
  secretOverride?: string
): Promise<string> {
  return invoke<string>('test_media_source_connection', {
    config,
    secretOverride: secretOverride ?? null,
  });
}

export async function browseMediaSourceDir(
  sourceId: string,
  subPath?: string
): Promise<RemoteDirEntry[]> {
  return invoke<RemoteDirEntry[]>('browse_media_source_dir', {
    sourceId,
    subPath: subPath ?? null,
  });
}

export async function listPosterWallItems(): Promise<MediaPosterItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<MediaPosterItem[]>('list_poster_wall_items');
}

export async function scrapeMediaSourceLibrary(
  sourceId: string,
  tmdbApiKey?: string
): Promise<MediaPosterItem[]> {
  return invoke<MediaPosterItem[]>('scrape_media_source_library', {
    sourceId,
    tmdbApiKey: tmdbApiKey ?? null,
  });
}

export async function checkMediaProFeature(
  feature: ProFeatureKey,
  label?: string
): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('check_media_pro_feature', { feature, label: label ?? null });
}

export async function getDesktopIconsHidden(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>('get_desktop_icons_hidden');
}

export async function setDesktopIconsHidden(hidden: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return hidden;
  return invoke<boolean>('set_desktop_icons_hidden', { hidden });
}

export async function getQuickAccessItems(): Promise<QuickAccessItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<QuickAccessItem[]>('get_quick_access_items');
}

export async function dismissQuickAccessItem(itemId: string): Promise<QuickAccessItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<QuickAccessItem[]>('dismiss_quick_access_item', { itemId });
}

export async function closeQuickAccessOverlay(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('close_quick_access_overlay');
}

export async function quickAccessCopyItem(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('quick_access_copy_item', { itemId });
}

export async function quickAccessSaveItem(
  itemId: string,
  targetPath?: string | null
): Promise<string> {
  if (!isTauriRuntime()) return '';
  return invoke<string>('quick_access_save_item', {
    itemId,
    targetPath: targetPath ?? null,
  });
}

export async function quickAccessPinItem(itemId: string): Promise<PinWindowMeta> {
  return invoke<PinWindowMeta>('quick_access_pin_item', { itemId });
}

export async function quickAccessAnnotateItem(itemId: string): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('quick_access_annotate_item', { itemId });
}

export async function quickAccessOcrItem(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('quick_access_ocr_item', { itemId });
}

export async function quickAccessUploadItem(itemId: string): Promise<ImageUploadResult> {
  return invoke<ImageUploadResult>('quick_access_upload_item', { itemId });
}

export async function quickAccessRevealItem(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('quick_access_reveal_item', { itemId });
}

export async function quickAccessDeleteItem(itemId: string): Promise<QuickAccessItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<QuickAccessItem[]>('quick_access_delete_item', { itemId });
}

export async function startQuickAccessFileDrag(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('start_quick_access_file_drag', { itemId });
}

export async function quickAccessOpenVideoEditor(itemId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('quick_access_open_video_editor', { itemId });
}

export async function openStandaloneAnnotator(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_standalone_annotator');
}

// ---------- Live Recording Assist HUD Commands ----------

export async function setLiveAssistDrawMode(drawing: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return drawing;
  return invoke<boolean>('set_live_assist_draw_mode', { drawing });
}

export async function clearLiveAssistDrawings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('clear_live_assist_drawings');
}

export async function getLiveAssistState(): Promise<LiveAssistState> {
  if (!isTauriRuntime()) {
    return {
      showKeystrokes: false,
      highlightClicks: false,
      drawingMode: false,
      recordingActive: false,
    };
  }
  return invoke<LiveAssistState>('get_live_assist_state');
}

// ---------- Branded Share Page Upload ----------

export async function uploadSharePageBinary(
  options: SharePageOptions
): Promise<ImageUploadResult> {
  return invoke<ImageUploadResult>('upload_share_page_binary', { options });
}

// ---------- Pro Photo File Association, Metadata & Lossless Ops ----------

export async function getPhotoFileAssociationStatus(): Promise<FileAssociationStatus> {
  if (!isTauriRuntime()) {
    return {
      registeredExtensions: [],
      contextMenuInstalled: false,
      supportedExtensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp', 'tiff', 'heic', 'avif'],
      platformHint: '选择要关联的图片格式，一键设为默认看图软件。',
    };
  }
  return invoke<FileAssociationStatus>('get_photo_file_association_status');
}

export async function registerPhotoFileAssociations(
  extensions: string[],
  registerContextMenu: boolean
): Promise<FileAssociationStatus> {
  return invoke<FileAssociationStatus>('register_photo_file_associations', {
    extensions,
    registerContextMenu,
  });
}

export async function unregisterPhotoFileAssociations(): Promise<FileAssociationStatus> {
  return invoke<FileAssociationStatus>('unregister_photo_file_associations');
}

export async function openOsDefaultAppsSettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_os_default_apps_settings');
}

export async function photoInspectProMetadata(filePath: string): Promise<PhotoProMetadata> {
  return invoke<PhotoProMetadata>('photo_inspect_pro_metadata', { filePath });
}

export async function photoExtractTiffPage(
  filePath: string,
  pageIndex: number
): Promise<string> {
  return invoke<string>('photo_extract_tiff_page', { filePath, pageIndex });
}

export async function photoLosslessRotateJpeg(
  filePath: string,
  clockwiseDegrees: number
): Promise<number> {
  return invoke<number>('photo_lossless_rotate_jpeg', { filePath, clockwiseDegrees });
}

export async function photoStripExifPrivacy(
  filePath: string,
  overwrite: boolean
): Promise<PhotoPrivacyStripResult> {
  return invoke<PhotoPrivacyStripResult>('photo_strip_exif_privacy', { filePath, overwrite });
}

export async function photoStripExifPrivacyBatch(
  sourcePaths: string[],
  targetDir: string
): Promise<PhotoBatchResult> {
  return invoke<PhotoBatchResult>('photo_strip_exif_privacy_batch', {
    sourcePaths,
    targetDir,
  });
}

export async function photoUpdateExifDatetime(
  filePath: string,
  datetimeText: string
): Promise<string> {
  return invoke<string>('photo_update_exif_datetime', { filePath, datetimeText });
}

// ---------- Local Offline Vision AI Packs & Processing ----------

export async function getVisionAiPacks(): Promise<VisionPackStatus[]> {
  if (!isTauriRuntime()) return [];
  return invoke<VisionPackStatus[]>('get_vision_ai_packs');
}

export async function downloadVisionAiPack(
  packId: VisionPackId,
  mirrorBaseUrl?: string
): Promise<VisionPackStatus> {
  return invoke<VisionPackStatus>('download_vision_ai_pack', {
    packId,
    mirrorBaseUrl: mirrorBaseUrl ?? null,
  });
}

export async function importVisionAiPackFile(
  packId: VisionPackId,
  localPath: string
): Promise<VisionPackStatus> {
  return invoke<VisionPackStatus>('import_vision_ai_pack_file', { packId, localPath });
}

export async function uninstallVisionAiPack(packId: VisionPackId): Promise<VisionPackStatus> {
  return invoke<VisionPackStatus>('uninstall_vision_ai_pack', { packId });
}

export async function photoAiSuperRes(params: {
  bytes: Uint8Array;
  pixelFormat: BinaryPixelFormat;
  width?: number;
  height?: number;
  frameId?: string;
  scale?: number;
  sharpenAmount?: number;
}): Promise<PhotoAiProcessResult> {
  const packed = packBinaryCommandPayload(
    {
      pixelFormat: params.pixelFormat,
      width: params.width ?? null,
      height: params.height ?? null,
      frameId: params.frameId ?? null,
      scale: params.scale ?? 2,
      sharpenAmount: params.sharpenAmount ?? 0.35,
    },
    params.bytes
  );
  return invoke<PhotoAiProcessResult>('photo_ai_super_res', packed);
}

export async function photoAiSmartCutout(params: {
  bytes: Uint8Array;
  pixelFormat: BinaryPixelFormat;
  width?: number;
  height?: number;
  frameId?: string;
  featherPx?: number;
}): Promise<PhotoAiProcessResult> {
  const packed = packBinaryCommandPayload(
    {
      pixelFormat: params.pixelFormat,
      width: params.width ?? null,
      height: params.height ?? null,
      frameId: params.frameId ?? null,
      featherPx: params.featherPx ?? 2.0,
    },
    params.bytes
  );
  return invoke<PhotoAiProcessResult>('photo_ai_smart_cutout', packed);
}

export async function photoAiSmartInpaint(params: {
  bytes: Uint8Array;
  pixelFormat: BinaryPixelFormat;
  width?: number;
  height?: number;
  frameId?: string;
  rect: RectArea;
}): Promise<PhotoAiProcessResult> {
  const packed = packBinaryCommandPayload(
    {
      pixelFormat: params.pixelFormat,
      width: params.width ?? null,
      height: params.height ?? null,
      frameId: params.frameId ?? null,
      rect: params.rect,
    },
    params.bytes
  );
  return invoke<PhotoAiProcessResult>('photo_ai_smart_inpaint', packed);
}

// ---------- Desktop Document Scanner & Format Converter Studio ----------

export async function docAutoDetectQuad(filePath: string): Promise<DocQuad> {
  return invoke<DocQuad>('doc_auto_detect_quad', { filePath });
}

export async function docScanEnhanceFile(
  filePath: string,
  quad: DocQuad,
  filter: DocScanFilter,
  signatureStrokes?: DocPoint[][] | null,
  watermarkText?: string | null
): Promise<DocFrameResult> {
  return invoke<DocFrameResult>('doc_scan_enhance_file', {
    filePath,
    quad,
    filter,
    signatureStrokes: signatureStrokes ?? null,
    watermarkText: watermarkText ?? null,
  });
}

export async function docComposeIdCardA4(
  frontPath: string,
  backPath: string | null,
  layoutKind: IdCardLayoutKind,
  watermarkText: string
): Promise<DocFrameResult> {
  return invoke<DocFrameResult>('doc_compose_id_card_a4', {
    frontPath,
    backPath,
    layoutKind,
    watermarkText,
  });
}

export async function docExportPptx(
  imagePaths: string[],
  title: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_pptx', { imagePaths, title, targetPath });
}

export async function docExportDocx(
  imagePaths: string[],
  title: string,
  runOcr: boolean,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_docx', { imagePaths, title, runOcr, targetPath });
}

export async function docExportEncryptedPdf(
  imagePaths: string[],
  password: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_encrypted_pdf', { imagePaths, password, targetPath });
}

export async function docSaveFrameToFile(
  frameId: string,
  format: string,
  password: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_save_frame_to_file', { frameId, format, password, targetPath });
}

export async function docCopyFrameToClipboard(frameId: string): Promise<void> {
  await invoke<void>('doc_copy_frame_to_clipboard', { frameId });
}

export async function docOcrTableExtract(imagePaths: string[]): Promise<DocOcrTableExtractResult> {
  return invoke<DocOcrTableExtractResult>('doc_ocr_table_extract', { imagePaths });
}

export async function docExportXlsx(
  sheetName: string,
  table: DocRecognizedTable,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_xlsx', { sheetName, table, targetPath });
}

export async function docExportPptxRich(
  imagePaths: string[],
  title: string,
  mode: PptxLayoutMode | string,
  runOcr: boolean,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_pptx_rich', {
    imagePaths,
    title,
    mode,
    runOcr,
    targetPath,
  });
}

export async function docExportDocxRich(
  imagePaths: string[],
  title: string,
  runOcr: boolean,
  includeImages: boolean,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_export_docx_rich', {
    imagePaths,
    title,
    runOcr,
    includeImages,
    targetPath,
  });
}

export async function docPdfInspect(pdfPath: string): Promise<PdfSecuritySummary> {
  return invoke<PdfSecuritySummary>('doc_pdf_inspect', { pdfPath });
}

export async function docPdfSplit(
  pdfPath: string,
  pageRange: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_split', { pdfPath, pageRange, targetPath });
}

export async function docPdfMerge(pdfPaths: string[], targetPath: string): Promise<string> {
  return invoke<string>('doc_pdf_merge', { pdfPaths, targetPath });
}

export async function docPdfCompressWatermark(
  pdfPath: string,
  quality: number,
  watermarkText: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_compress_watermark', {
    pdfPath,
    quality,
    watermarkText,
    targetPath,
  });
}

export async function docPdfEncrypt(
  pdfPath: string,
  password: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_encrypt', { pdfPath, password, targetPath });
}

export async function docPdfUnlock(
  pdfPath: string,
  password: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_unlock', { pdfPath, password, targetPath });
}

export async function docPdfConvert(
  pdfPath: string,
  targetFormat: PdfConvertFormat | string,
  layoutMode: PptxLayoutMode | string | null,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_convert', {
    pdfPath,
    targetFormat,
    layoutMode,
    targetPath,
  });
}

export async function docCloudListDir(
  sourceId: string,
  dirPath: string
): Promise<DocCloudEntry[]> {
  return invoke<DocCloudEntry[]>('doc_cloud_list_dir', { sourceId, dirPath });
}

export async function docCloudDownloadFile(
  sourceId: string,
  remotePath: string,
  fileName: string
): Promise<string> {
  return invoke<string>('doc_cloud_download_file', { sourceId, remotePath, fileName });
}

export async function docCloudUploadFile(
  sourceId: string,
  remoteDir: string,
  localPath: string
): Promise<string> {
  return invoke<string>('doc_cloud_upload_file', { sourceId, remoteDir, localPath });
}

export async function pickLocalPdfPath(title = '选择 PDF 文档'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    title,
    multiple: false,
    directory: false,
    filters: [{ name: 'PDF 文档', extensions: ['pdf'] }],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickMultiplePdfPaths(title = '选择多个 PDF 文档'): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const selected = await openFileDialog({
    title,
    multiple: true,
    directory: false,
    filters: [{ name: 'PDF 文档', extensions: ['pdf'] }],
  });
  if (Array.isArray(selected)) {
    return selected.filter((p): p is string => typeof p === 'string' && p.length > 0);
  }
  return [];
}

export async function pickLocalDocumentPath(title = '选择要上传的文档或图片'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    title,
    multiple: false,
    directory: false,
    filters: [
      {
        name: '文档与图片文件',
        extensions: [
          'pdf',
          'docx',
          'doc',
          'xlsx',
          'xls',
          'pptx',
          'ppt',
          'md',
          'txt',
          'ofd',
          ...SUPPORTED_PHOTO_EXTENSIONS,
        ],
      },
      { name: '所有文件', extensions: ['*'] },
    ],
  });
  return typeof selected === 'string' && selected.trim() ? selected : null;
}

export async function pickMultipleDocumentPaths(
  title = '选择多个文档或图片',
  extensions?: string[]
): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const exts =
    extensions && extensions.length > 0
      ? extensions
      : [
          'pdf',
          'ofd',
          'docx',
          'xlsx',
          'pptx',
          'md',
          'txt',
          ...SUPPORTED_PHOTO_EXTENSIONS,
        ];
  const selected = await openFileDialog({
    title,
    multiple: true,
    directory: false,
    filters: [
      { name: '文档与票据文件', extensions: exts },
      { name: '所有文件', extensions: ['*'] },
    ],
  });
  if (Array.isArray(selected)) {
    return selected.filter((p): p is string => typeof p === 'string' && p.length > 0);
  }
  return [];
}

// ---------- v1.15.0 Full Commercial Gap Closure IPC Wrappers ----------

export async function docRecognizeFormulas(
  imagePaths: string[],
  manualExpression?: string | null
): Promise<FormulaRecognitionResult> {
  return invoke<FormulaRecognitionResult>('doc_recognize_formulas', {
    imagePaths,
    manualExpression: manualExpression ?? null,
  });
}

export async function docBookScanProcess(params: {
  filePath: string;
  splitSpread: boolean;
  rightToLeft: boolean;
  decurveSpine: boolean;
  eraseFingers: boolean;
  filter: DocScanFilter;
}): Promise<DocBookScanResponse> {
  return invoke<DocBookScanResponse>('doc_book_scan_process', params);
}

export async function docOfficeToPdf(
  officePath: string,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_office_to_pdf', { officePath, targetPath });
}

export async function docPdfRenderPagesPreview(
  pdfPath: string,
  password?: string | null
): Promise<PdfVisualPagePreview[]> {
  return invoke<PdfVisualPagePreview[]>('doc_pdf_render_pages_preview', {
    pdfPath,
    password: password ?? null,
  });
}

export async function docLoadImagePreviewFrame(
  filePath: string
): Promise<PdfVisualPagePreview> {
  return invoke<PdfVisualPagePreview>('doc_load_image_preview_frame', { filePath });
}

export async function docPdfApplyVisualEdits(
  pdfPath: string,
  password: string | null,
  edits: PdfVisualPageEdit[],
  watermarkText: string | null,
  targetPath: string
): Promise<string> {
  return invoke<string>('doc_pdf_apply_visual_edits', {
    pdfPath,
    password,
    edits,
    watermarkText,
    targetPath,
  });
}

export async function docCloudOauthAuthorize(params: {
  sourceId: string;
  provider: string;
  clientId: string;
  clientSecret?: string | null;
  timeoutSec?: number | null;
}): Promise<DocCloudOAuthResult> {
  return invoke<DocCloudOAuthResult>('doc_cloud_oauth_authorize', {
    sourceId: params.sourceId,
    provider: params.provider,
    clientId: params.clientId,
    clientSecret: params.clientSecret ?? null,
    timeoutSec: params.timeoutSec ?? null,
  });
}

export async function docCloudSyncVault(
  sourceId: string,
  localDir?: string | null
): Promise<DocVaultSyncReport> {
  return invoke<DocVaultSyncReport>('doc_cloud_sync_vault', {
    sourceId,
    localDir: localDir ?? null,
  });
}

export async function docBatchInvoicesToXlsx(
  filePaths: string[],
  targetPath?: string | null
): Promise<BatchInvoiceReport> {
  return invoke<BatchInvoiceReport>('doc_batch_invoices_to_xlsx', {
    filePaths,
    targetPath: targetPath ?? null,
  });
}

export async function docCompareContracts(params: {
  leftPath: string;
  rightPath: string;
  exportFormat?: string | null;
  targetPath?: string | null;
}): Promise<ContractDiffReport> {
  return invoke<ContractDiffReport>('doc_compare_contracts', {
    leftPath: params.leftPath,
    rightPath: params.rightPath,
    exportFormat: params.exportFormat ?? null,
    targetPath: params.targetPath ?? null,
  });
}

export async function docAutoCountObjects(
  filePath: string,
  preset: string,
  sensitivity?: number | null
): Promise<ObjectCountResult> {
  return invoke<ObjectCountResult>('doc_auto_count_objects', {
    filePath,
    preset,
    sensitivity: sensitivity ?? null,
  });
}

export async function docSaveCountedProofImage(
  filePath: string,
  markers: CountedObjectMarker[],
  targetPath?: string | null
): Promise<ObjectCountResult> {
  return invoke<ObjectCountResult>('doc_save_counted_proof_image', {
    filePath,
    markers,
    targetPath: targetPath ?? null,
  });
}

export async function docBusinessCardToVcf(params: {
  filePath?: string | null;
  overrideFields?: BusinessCardFields | null;
  targetPath?: string | null;
}): Promise<BusinessCardExtractResult> {
  return invoke<BusinessCardExtractResult>('doc_business_card_to_vcf', {
    filePath: params.filePath ?? null,
    overrideFields: params.overrideFields ?? null,
    targetPath: params.targetPath ?? null,
  });
}

export async function photoRenderPdfPage(
  filePath: string,
  pageIndex: number,
  maxDim = 2200
): Promise<RenderedPdfPageResult> {
  return invoke<RenderedPdfPageResult>('photo_render_pdf_page', { filePath, pageIndex, maxDim });
}

export async function photoParseCadScene(filePath: string): Promise<CadVectorScene> {
  return invoke<CadVectorScene>('photo_parse_cad_scene', { filePath });
}

export async function photoDevelopRawPreview(params: {
  filePath?: string | null;
  frameId?: string | null;
  params: RawDevelopParams;
  maxPreviewEdge?: number | null;
}): Promise<RawDevelopPreviewResponse> {
  return invoke<RawDevelopPreviewResponse>('photo_develop_raw_preview', {
    filePath: params.filePath ?? null,
    frameId: params.frameId ?? null,
    params: params.params,
    maxPreviewEdge: params.maxPreviewEdge ?? null,
  });
}

export async function photoComposePrintSheet(params: {
  sourcePaths: string[];
  frameId?: string | null;
  options: PrintSheetComposeOptions;
  exportPdfPath?: string | null;
}): Promise<PrintSheetComposeResponse> {
  return invoke<PrintSheetComposeResponse>('photo_compose_print_sheet', {
    sourcePaths: params.sourcePaths,
    frameId: params.frameId ?? null,
    options: params.options,
    exportPdfPath: params.exportPdfPath ?? null,
  });
}

export async function photoScanGalleryFolder(folderPath: string): Promise<GalleryFolderScanResult> {
  return invoke<GalleryFolderScanResult>('photo_scan_gallery_folder', { folderPath });
}

export async function photoSetItemRatingTag(
  filePath: string,
  rating?: number | null,
  colorTag?: string | null
): Promise<GalleryItemUserMeta> {
  return invoke<GalleryItemUserMeta>('photo_set_item_rating_tag', {
    filePath,
    rating: rating ?? null,
    colorTag: colorTag ?? null,
  });
}

export async function photoAiRestoreOldPhoto(params: {
  rgbaBytes: Uint8Array;
  width: number;
  height: number;
  removeScratches?: boolean;
  colorize?: boolean;
  warmth?: number;
}): Promise<PhotoAiProcessResult> {
  const packed = packBinaryCommandPayload(
    {
      pixelFormat: 'rgba',
      width: params.width,
      height: params.height,
      removeScratches: params.removeScratches ?? true,
      colorize: params.colorize ?? true,
      warmth: params.warmth ?? 0.25,
    },
    params.rgbaBytes
  );
  return invoke<PhotoAiProcessResult>('photo_ai_restore_old_photo', packed);
}

export async function uploadOfficialCloudShareBinary(
  options: OfficialCloudShareUploadOptions,
  bytes: Uint8Array = new Uint8Array(0)
): Promise<OfficialCloudShareResult> {
  const packed = packBinaryCommandPayload({ ...options }, bytes);
  return invoke<OfficialCloudShareResult>('upload_official_cloud_share_binary', packed);
}

export async function getOfficialCloudShareStats(
  shortId: string,
  manageToken?: string | null
): Promise<OfficialCloudShareStats> {
  return invoke<OfficialCloudShareStats>('get_official_cloud_share_stats', {
    shortId,
    manageToken: manageToken ?? null,
  });
}

export async function deleteOfficialCloudShare(
  shortId: string,
  manageToken?: string | null
): Promise<boolean> {
  return invoke<boolean>('delete_official_cloud_share', {
    shortId,
    manageToken: manageToken ?? null,
  });
}

export async function generateCursorAutoZooms(params: {
  videoPath?: string | null;
  project?: VideoStudioProject | null;
  maxZoom?: number | null;
  sensitivity?: number | null;
}): Promise<StudioZoomSegment[]> {
  return invoke<StudioZoomSegment[]>('generate_cursor_auto_zooms', {
    videoPath: params.videoPath ?? null,
    project: params.project ?? null,
    maxZoom: params.maxZoom ?? null,
    sensitivity: params.sensitivity ?? null,
  });
}

export async function autoCutVideoSilences(params: {
  videoPath?: string | null;
  thresholdDb?: number | null;
  minSilenceMs?: number | null;
  padMs?: number | null;
}): Promise<SilenceAutoCutResult> {
  return invoke<SilenceAutoCutResult>('auto_cut_video_silences', {
    videoPath: params.videoPath ?? null,
    thresholdDb: params.thresholdDb ?? null,
    minSilenceMs: params.minSilenceMs ?? null,
    padMs: params.padMs ?? null,
  });
}

export async function setLiveAssistMaskedWindows(
  windowIds: number[],
  maskStyle: 'pixelate' | 'solid' = 'pixelate'
): Promise<LiveMaskedWindowRect[]> {
  return invoke<LiveMaskedWindowRect[]>('set_live_assist_masked_windows', {
    windowIds,
    maskStyle,
  });
}

export * from './apiPhotoUltimate';
export * from './apiCaptureUltimate';
export * from './apiScannerVaultUltimate';
export * from './apiPhotoV17';
export * from './apiCaptureStudioV17';
export * from './apiDocV17';
export * from './apiVaultV17';
export * from './apiMediaV17';

export async function detectScrollSubviewport(
  firstImagePath: string,
  secondImagePath: string
): Promise<ScrollSubViewport> {
  return invoke<ScrollSubViewport>('detect_scroll_subviewport', {
    firstImagePath,
    secondImagePath,
  });
}
