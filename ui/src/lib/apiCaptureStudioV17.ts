/**
 * 瞬贴 PinShot Desktop — v1.17.0 录屏按键 HUD、双流演播室导出、动图贴图贴边、跨屏捕捉与拼接缝微调客户端
 *
 * 与后台 studio_export / pin / capture 命令保持 1:1 对齐。
 */

import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime, type CaptureActionResponse } from './api';
import type {
  CaptureMode,
  CaptureSessionData,
  DisplayTargetInfo,
  PinWindowMeta,
  RectArea,
  StudioExportRequest,
} from './types';

// ============================================================================
// Item 6: Real-Time Keystroke & Shortcut HUD Overlay + Studio Keystroke Track
// ============================================================================

export type KeystrokeHudPosition =
  | 'bottom_center'
  | 'bottom_left'
  | 'bottom_right'
  | 'top_center';

export type KeystrokeHudTheme =
  | 'glass_dark'
  | 'frost_light'
  | 'neon_accent'
  | 'minimal_mono';

export interface RecordedKeystrokeEvent {
  timestampMs: number;
  label: string;
  modifiers: string[];
  isShortcut: boolean;
}

export interface KeystrokeHudConfig {
  enabled: boolean;
  /** Privacy default: false — suppresses plain single-character typing so passwords never leak. */
  showAllKeys: boolean;
  position: KeystrokeHudPosition;
  theme: KeystrokeHudTheme;
  holdDurationMs: number;
  scale: number;
}

export interface StudioKeystrokeTrackSidecar {
  version: number;
  videoPath: string;
  config: KeystrokeHudConfig;
  events: RecordedKeystrokeEvent[];
}

export function createDefaultKeystrokeHudConfig(): KeystrokeHudConfig {
  return {
    enabled: false,
    showAllKeys: false,
    position: 'bottom_center',
    theme: 'glass_dark',
    holdDurationMs: 1450,
    scale: 1.0,
  };
}

const SAFE_ACTION_KEYS = new Set<string>([
  'enter',
  'return',
  'esc',
  'escape',
  'tab',
  'backspace',
  'delete',
  'del',
  'insert',
  'home',
  'end',
  'pageup',
  'pagedown',
  'arrowup',
  'arrowdown',
  'arrowleft',
  'arrowright',
  'up',
  'down',
  'left',
  'right',
  'space',
  'spacebar',
  'printscreen',
  'capslock',
]);

function isFunctionKeyName(lower: string): boolean {
  if (!lower.startsWith('f') || lower.length < 2 || lower.length > 3) return false;
  const num = Number(lower.slice(1));
  return Number.isInteger(num) && num >= 1 && num <= 24;
}

function normalizeModifierDisplay(raw: string, preferMacSymbols: boolean): string | null {
  const lower = raw.trim().toLowerCase();
  if (lower === 'ctrl' || lower === 'control') return preferMacSymbols ? '⌃' : 'Ctrl';
  if (lower === 'shift') return preferMacSymbols ? '⇧' : 'Shift';
  if (lower === 'alt' || lower === 'option') return preferMacSymbols ? '⌥' : 'Alt';
  if (lower === 'meta' || lower === 'cmd' || lower === 'command' || lower === 'super' || lower === 'win') {
    return preferMacSymbols ? '⌘' : 'Win';
  }
  return null;
}

function normalizeKeyDisplay(raw: string): string {
  const trimmed = raw.trim();
  const lower = trimmed.toLowerCase();
  switch (lower) {
    case 'enter':
    case 'return':
      return 'Enter';
    case 'escape':
    case 'esc':
      return 'Esc';
    case 'tab':
      return 'Tab';
    case 'backspace':
      return 'Backspace';
    case 'delete':
    case 'del':
      return 'Del';
    case 'arrowup':
    case 'up':
      return '↑';
    case 'arrowdown':
    case 'down':
      return '↓';
    case 'arrowleft':
    case 'left':
      return '←';
    case 'arrowright':
    case 'right':
      return '→';
    case ' ':
    case 'space':
    case 'spacebar':
      return 'Space';
    case 'pageup':
      return 'PgUp';
    case 'pagedown':
      return 'PgDn';
    default:
      if (trimmed.length === 1) return trimmed.toUpperCase();
      if (isFunctionKeyName(lower)) return trimmed.toUpperCase();
      return trimmed;
  }
}

/**
 * Pure client-side mirror of the privacy-safe keystroke filter.
 * When `showAllKeys === false`, only modifier combos (`Ctrl/Cmd/Alt + key`) and safe action/nav/fn
 * keys (`Enter`, `Esc`, arrows, `F1..F24`, etc.) pass through; plain letters/digits and bare
 * `Shift + letter` typing are suppressed so passwords can never leak onto recordings.
 */
export function formatClientKeystrokeEvent(
  timestampMs: number,
  modifiers: string[],
  rawKey: string,
  showAllKeys: boolean,
  preferMacSymbols = false
): RecordedKeystrokeEvent | null {
  const trimmed = rawKey.trim();
  if (!trimmed && rawKey !== ' ') return null;

  const lowerKey = rawKey === ' ' ? 'space' : trimmed.toLowerCase();
  if (
    lowerKey === 'control' ||
    lowerKey === 'shift' ||
    lowerKey === 'alt' ||
    lowerKey === 'meta' ||
    lowerKey === 'os'
  ) {
    return null;
  }

  const normalizedMods: string[] = [];
  let hasCommandMod = false;
  for (const rawMod of modifiers) {
    const disp = normalizeModifierDisplay(rawMod, preferMacSymbols);
    if (!disp) continue;
    if (!normalizedMods.includes(disp)) {
      normalizedMods.push(disp);
    }
    if (disp !== 'Shift' && disp !== '⇧') {
      hasCommandMod = true;
    }
  }

  const isNavOrFn = SAFE_ACTION_KEYS.has(lowerKey) || isFunctionKeyName(lowerKey);
  const isShortcut = hasCommandMod || isNavOrFn;

  if (!showAllKeys && !isShortcut) {
    return null;
  }

  const keyLabel = normalizeKeyDisplay(rawKey === ' ' ? 'space' : trimmed);
  const parts = [...normalizedMods, keyLabel];
  return {
    timestampMs: Math.max(0, Math.round(timestampMs)),
    label: parts.join(' + '),
    modifiers: normalizedMods,
    isShortcut,
  };
}

export function getActiveKeystrokesAtMs(
  events: RecordedKeystrokeEvent[],
  tMs: number,
  holdDurationMs: number,
  maxPills = 3
): Array<{ event: RecordedKeystrokeEvent; alpha: number }> {
  const hold = Math.max(400, Math.min(4000, holdDurationMs));
  const fadeMs = Math.min(260, Math.round(hold * 0.25));
  const active: Array<{ event: RecordedKeystrokeEvent; alpha: number }> = [];
  for (const ev of events) {
    if (tMs >= ev.timestampMs && tMs <= ev.timestampMs + hold) {
      const age = tMs - ev.timestampMs;
      let alpha = 1.0;
      if (age < 90) {
        alpha = Math.max(0.25, age / 90);
      } else if (hold - age < fadeMs) {
        alpha = Math.max(0, (hold - age) / Math.max(1, fadeMs));
      }
      active.push({ event: ev, alpha });
    }
  }
  if (active.length <= maxPills) return active;
  return active.slice(active.length - maxPills);
}

export async function recordLiveKeystrokeEvent(
  timestampMs: number,
  key: string,
  modifiers: string[],
  showAllKeys?: boolean
): Promise<RecordedKeystrokeEvent | null> {
  if (!isTauriRuntime()) {
    return formatClientKeystrokeEvent(timestampMs, modifiers, key, Boolean(showAllKeys), false);
  }
  return invoke<RecordedKeystrokeEvent | null>('record_live_keystroke_event', {
    timestampMs: Math.max(0, Math.round(timestampMs)),
    key,
    modifiers,
    showAllKeys: showAllKeys ?? null,
  });
}

export async function setRecordingKeystrokeHudConfig(
  config: KeystrokeHudConfig,
  clearBuffer = false
): Promise<KeystrokeHudConfig> {
  if (!isTauriRuntime()) return config;
  return invoke<KeystrokeHudConfig>('set_recording_keystroke_hud_config', {
    config,
    clearBuffer,
  });
}

export async function getRecordingKeystrokeEvents(): Promise<StudioKeystrokeTrackSidecar> {
  if (!isTauriRuntime()) {
    return {
      version: 1,
      videoPath: '',
      config: createDefaultKeystrokeHudConfig(),
      events: [],
    };
  }
  return invoke<StudioKeystrokeTrackSidecar>('get_recording_keystroke_events');
}

export async function saveStudioKeystrokeTrack(
  videoPath: string | null,
  config: KeystrokeHudConfig,
  events: RecordedKeystrokeEvent[]
): Promise<StudioKeystrokeTrackSidecar> {
  if (!isTauriRuntime()) {
    return {
      version: 1,
      videoPath: videoPath ?? '',
      config,
      events,
    };
  }
  return invoke<StudioKeystrokeTrackSidecar>('save_studio_keystroke_track', {
    videoPath: videoPath ?? null,
    config,
    events,
  });
}

export async function loadStudioKeystrokeTrack(
  videoPath: string | null
): Promise<StudioKeystrokeTrackSidecar> {
  if (!isTauriRuntime()) {
    return {
      version: 1,
      videoPath: videoPath ?? '',
      config: createDefaultKeystrokeHudConfig(),
      events: [],
    };
  }
  return invoke<StudioKeystrokeTrackSidecar>('load_studio_keystroke_track', {
    videoPath: videoPath ?? null,
  });
}

// ============================================================================
// Item 7: Dual-Stream Camera PiP Video & Dual-Audio Mix Export
// ============================================================================

export interface DualStreamAudioMixConfig {
  systemAudioGain: number;
  cameraMicGain: number;
  muteSystemAudio: boolean;
  muteCameraMic: boolean;
  voiceDuckingEnabled: boolean;
  duckingReductionDb: number;
  duckingThresholdDb: number;
}

export interface DualStreamHiddenRange {
  startMs: number;
  endMs: number;
}

export interface DualStreamPipExportConfig {
  enabled: boolean;
  pipVideoPath?: string | null;
  corner: string;
  shape: string;
  scale: number;
  mirrored: boolean;
  shadowStrength: number;
  speakerPulseEnabled: boolean;
  hiddenSegmentIds: string[];
  hiddenRanges: DualStreamHiddenRange[];
}

export interface DualStreamStudioExportRequest {
  studioRequest: StudioExportRequest;
  pipConfig: DualStreamPipExportConfig;
  audioMix: DualStreamAudioMixConfig;
  keystrokeHud?: KeystrokeHudConfig | null;
  keystrokes?: RecordedKeystrokeEvent[];
}

export interface DualStreamStudioExportResult {
  outputPath: string;
  width: number;
  height: number;
  durationMs: number;
  fileSizeBytes: number;
  uploadedUrl: string;
  pipelineUsed: string;
  pipComposited: boolean;
  dualAudioMixed: boolean;
  duckingApplied: boolean;
  keystrokeEventsRendered: number;
}

export function createDefaultDualAudioMixConfig(): DualStreamAudioMixConfig {
  return {
    systemAudioGain: 1.0,
    cameraMicGain: 1.0,
    muteSystemAudio: false,
    muteCameraMic: false,
    voiceDuckingEnabled: false,
    duckingReductionDb: -10.0,
    duckingThresholdDb: -32.0,
  };
}

export function clampDualAudioGain(raw: number): number {
  if (!Number.isFinite(raw)) return 1.0;
  return Math.max(0.0, Math.min(2.0, Number(raw.toFixed(2))));
}

export function formatDualAudioGainPct(gain: number, muted: boolean): string {
  if (muted) return '已静音';
  return `${Math.round(clampDualAudioGain(gain) * 100)}%`;
}

export async function exportStudioDualStreamVideo(
  request: DualStreamStudioExportRequest
): Promise<DualStreamStudioExportResult> {
  return invoke<DualStreamStudioExportResult>('export_studio_dual_stream_video', { request });
}

// ============================================================================
// Item 8: Dynamic Animated GIF/APNG/WebP & Video Pin + Screen-Edge Peek Docking
// ============================================================================

export type DynamicPinMediaKind = 'gif' | 'apng' | 'webp' | 'mp4' | 'webm';
export type PinDockEdge = 'none' | 'top' | 'left' | 'right';

export interface PinDynamicMediaState {
  pinId: string;
  mediaKind: DynamicPinMediaKind | string;
  isVideo: boolean;
  mediaId: string;
  sourcePath: string;
  fileName: string;
  width: number;
  height: number;
  frameCount: number;
  durationMs: number;
  inlineDataUrl?: string | null;
}

export interface PinDynamicMediaPinResult {
  meta: PinWindowMeta;
  dynamicMedia: PinDynamicMediaState;
}

export interface PinDecodedAnimFrame {
  pinId: string;
  frameId: string;
  frameIndex: number;
  frameCount: number;
  delayMs: number;
  width: number;
  height: number;
}

export interface PinEdgeDockState {
  pinId: string;
  edge: PinDockEdge | string;
  peekCollapsed: boolean;
  locked: boolean;
  accentColor: string;
  label: string;
  restoredX: number;
  restoredY: number;
  restoredWidth: number;
  restoredHeight: number;
  monitorX: number;
  monitorY: number;
  monitorWidth: number;
  monitorHeight: number;
  scaleFactor: number;
}

export function classifyDynamicMediaFilePath(
  filePath: string
): { kind: DynamicPinMediaKind; isVideo: boolean } | null {
  const clean = filePath.trim().toLowerCase();
  const dot = clean.lastIndexOf('.');
  if (dot < 0) return null;
  const ext = clean.slice(dot + 1);
  if (ext === 'gif') return { kind: 'gif', isVideo: false };
  if (ext === 'apng') return { kind: 'apng', isVideo: false };
  if (ext === 'webp') return { kind: 'webp', isVideo: false };
  if (ext === 'mp4' || ext === 'm4v' || ext === 'mov') return { kind: 'mp4', isVideo: true };
  if (ext === 'webm') return { kind: 'webm', isVideo: true };
  return null;
}

export function computePinEdgeSnapPreview(
  winX: number,
  winY: number,
  winW: number,
  monX: number,
  monY: number,
  monW: number,
  thresholdPx = 12
): PinDockEdge {
  const thresh = Math.max(1, thresholdPx);
  const distTop = Math.abs(winY - monY);
  const distLeft = Math.abs(winX - monX);
  const monRight = monX + monW;
  const winRight = winX + winW;
  const distRight = Math.abs(monRight - winRight);

  let best: PinDockEdge = 'none';
  let bestDist = thresh + 1;
  if (winY <= monY + thresh && distTop < bestDist) {
    bestDist = distTop;
    best = 'top';
  }
  if (winX <= monX + thresh && distLeft < bestDist) {
    bestDist = distLeft;
    best = 'left';
  }
  if (winRight >= monRight - thresh && distRight < bestDist) {
    best = 'right';
  }
  return best;
}

export async function pinAnimatedMediaFile(
  filePath: string,
  rect?: RectArea | null
): Promise<PinDynamicMediaPinResult> {
  return invoke<PinDynamicMediaPinResult>('pin_animated_media_file', {
    filePath,
    rect: rect ?? null,
  });
}

export async function getPinDynamicMedia(pinId: string): Promise<PinDynamicMediaState | null> {
  if (!isTauriRuntime() || !pinId) return null;
  return invoke<PinDynamicMediaState | null>('get_pin_dynamic_media', { pinId });
}

export async function decodePinAnimatedFrame(
  pinId: string,
  frameIndex: number
): Promise<PinDecodedAnimFrame> {
  return invoke<PinDecodedAnimFrame>('decode_pin_animated_frame', {
    pinId,
    frameIndex: Math.max(0, Math.floor(frameIndex)),
  });
}

export async function getPinEdgeDockState(pinId: string): Promise<PinEdgeDockState | null> {
  if (!isTauriRuntime() || !pinId) return null;
  return invoke<PinEdgeDockState>('get_pin_edge_dock_state', { pinId });
}

export async function checkAndDockPinToEdge(
  pinId: string,
  snapThresholdPx = 12,
  accentColor?: string | null,
  label?: string | null
): Promise<PinEdgeDockState> {
  return invoke<PinEdgeDockState>('check_and_dock_pin_to_edge', {
    pinId,
    snapThresholdPx,
    accentColor: accentColor ?? null,
    label: label ?? null,
  });
}

export async function setPinEdgePeekExpanded(
  pinId: string,
  expanded: boolean
): Promise<PinEdgeDockState> {
  return invoke<PinEdgeDockState>('set_pin_edge_peek_expanded', {
    pinId,
    expanded,
  });
}

export async function undockPinFromEdge(
  pinId: string,
  lockUndocked = false
): Promise<PinEdgeDockState> {
  return invoke<PinEdgeDockState>('undock_pin_from_edge', {
    pinId,
    lockUndocked,
  });
}

// ============================================================================
// Item 9: Cross-Monitor Spanning Capture + 2-Axis Scroll Injection
// ============================================================================

export interface VirtualDesktopBounds {
  minX: number;
  minY: number;
  totalWidth: number;
  totalHeight: number;
}

export function computeVirtualDesktopBounds(
  displays: DisplayTargetInfo[]
): VirtualDesktopBounds | null {
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  let count = 0;

  for (const d of displays) {
    if (d.widthPx <= 0 || d.heightPx <= 0) continue;
    minX = Math.min(minX, d.x);
    minY = Math.min(minY, d.y);
    maxX = Math.max(maxX, d.x + d.widthPx);
    maxY = Math.max(maxY, d.y + d.heightPx);
    count += 1;
  }

  if (count === 0 || maxX <= minX || maxY <= minY) return null;
  return {
    minX,
    minY,
    totalWidth: Math.min(16384, maxX - minX),
    totalHeight: Math.min(16384, maxY - minY),
  };
}

export async function captureVirtualDesktopAllMonitors(
  mode?: CaptureMode
): Promise<CaptureSessionData> {
  return invoke<CaptureSessionData>('capture_virtual_desktop_all_monitors', {
    mode: mode ?? null,
  });
}

export async function injectScrollWheel2Axis(
  verticalNotches: number,
  horizontalNotches: number
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('inject_scroll_wheel_2axis', {
    verticalNotches: Math.round(verticalNotches),
    horizontalNotches: Math.round(horizontalNotches),
  });
}

// ============================================================================
// Item 10: Scrolling Capture Interactive Seam Alignment & Overlap Fine-Tuner
// ============================================================================

export interface ScrollSeamOffset {
  seamIndex: number;
  fromFrameIndex: number;
  toFrameIndex: number;
  dx: number;
  dy: number;
  overlapPx: number;
  confidence: number;
  trimTopPx: number;
  trimBottomPx: number;
  frameWidth: number;
  frameHeight: number;
}

export interface ScrollSeamSessionSnapshot {
  sessionId: string;
  direction: 'vertical' | 'horizontal' | string;
  frameCount: number;
  seams: ScrollSeamOffset[];
  estimatedOutputWidth: number;
  estimatedOutputHeight: number;
}

export interface ScrollSeamAdjustmentInput {
  seamIndex: number;
  dx: number;
  dy: number;
  overlapPx: number;
  trimTopPx: number;
  trimBottomPx: number;
}

export interface ScrollSeamPreviewResult {
  seamIndex: number;
  previewFrameId: string;
  previewWidth: number;
  previewHeight: number;
  seamLinePosPx: number;
  alignmentScore: number;
  direction: string;
  overlapPx: number;
  dx: number;
  dy: number;
  trimTopPx: number;
  trimBottomPx: number;
}

export function clampSeamAdjustment(
  input: ScrollSeamAdjustmentInput,
  axisSpanPx: number
): ScrollSeamAdjustmentInput {
  const maxOverlap = Math.max(0, Math.floor(axisSpanPx) - 1);
  const maxTrim = Math.max(0, Math.floor(axisSpanPx / 3));
  return {
    seamIndex: Math.max(0, Math.floor(input.seamIndex)),
    dx: Math.max(-240, Math.min(240, Math.round(input.dx))),
    dy: Math.max(-240, Math.min(240, Math.round(input.dy))),
    overlapPx: Math.max(0, Math.min(maxOverlap, Math.round(input.overlapPx))),
    trimTopPx: Math.max(0, Math.min(maxTrim, Math.round(input.trimTopPx))),
    trimBottomPx: Math.max(0, Math.min(maxTrim, Math.round(input.trimBottomPx))),
  };
}

export async function captureScrollSeamSnapshot(): Promise<ScrollSeamSessionSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<ScrollSeamSessionSnapshot>('capture_scroll_seam_snapshot');
}

export async function getScrollSeamFrames(): Promise<ScrollSeamSessionSnapshot> {
  if (!isTauriRuntime()) {
    return {
      sessionId: '',
      direction: 'vertical',
      frameCount: 0,
      seams: [],
      estimatedOutputWidth: 0,
      estimatedOutputHeight: 0,
    };
  }
  return invoke<ScrollSeamSessionSnapshot>('get_scroll_seam_frames');
}

export async function previewScrollSeamAdjustment(
  adjustment: ScrollSeamAdjustmentInput
): Promise<ScrollSeamPreviewResult> {
  return invoke<ScrollSeamPreviewResult>('preview_scroll_seam_adjustment', { adjustment });
}

export async function commitScrollSeamStitch(
  adjustments: ScrollSeamAdjustmentInput[],
  action: 'copy' | 'save' | 'pin' | 'annotate',
  targetPath?: string | null
): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('commit_scroll_seam_stitch', {
    adjustments,
    action,
    targetPath: targetPath ?? null,
  });
}
