/**
 * 瞬贴 PinShot Desktop — 专业捕捉与后期精修扩展客户端
 * 严格对齐 src-tauri/src/commands/capture.rs 与 media.rs 新增命令。
 */

import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime, type CaptureActionResponse } from './api';
import type { AnnotationItem } from './annotationEngine';
import type { MockupFrameConfig } from './mockupFrames';
import type {
  BeautifyConfig,
  CaptureMode,
  CaptureSessionData,
  LastCaptureRegion,
  RectArea,
  ScrollStitchProgress,
} from './types';

// ============================================================================
// Item 6: Non-Destructive Re-Editable Vector Annotation Projects
// ============================================================================

export interface SaveAnnotationProjectRequest {
  projectKey?: string | null;
  historyId?: string | null;
  savedPath?: string | null;
  quickAccessFrameId?: string | null;
  sourceSessionId?: string | null;
  baseFrameId?: string | null;
  baseCropRect?: RectArea | null;
  basePngBase64?: string | null;
  canvasWidth: number;
  canvasHeight: number;
  annotations: AnnotationItem[];
  beautify?: BeautifyConfig | null;
  showBeautifyPanel?: boolean;
  mockup?: MockupFrameConfig | null;
}

export interface AnnotationProjectSummary {
  projectKey: string;
  annotationCount: number;
  canvasWidth: number;
  canvasHeight: number;
  updatedAt: number;
}

export interface LoadedAnnotationProjectSidecar {
  projectKey: string;
  baseFrameId: string;
  canvasWidth: number;
  canvasHeight: number;
  annotations: AnnotationItem[];
  annotationCount: number;
  beautify?: BeautifyConfig | null;
  showBeautifyPanel: boolean;
  mockup?: MockupFrameConfig | null;
  savedPath: string;
  historyId: string;
  updatedAt: number;
}

export async function saveAnnotationProjectSidecar(
  request: SaveAnnotationProjectRequest
): Promise<AnnotationProjectSummary | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AnnotationProjectSummary>('save_annotation_project_sidecar', { request });
}

export async function loadAnnotationProjectSidecar(
  lookupKey: string
): Promise<LoadedAnnotationProjectSidecar | null> {
  if (!isTauriRuntime() || !lookupKey.trim()) return null;
  return invoke<LoadedAnnotationProjectSidecar | null>('load_annotation_project_sidecar', {
    lookupKey,
  });
}

export async function hasAnnotationProjectSidecar(lookupKey: string): Promise<boolean> {
  if (!isTauriRuntime() || !lookupKey.trim()) return false;
  return invoke<boolean>('has_annotation_project_sidecar', { lookupKey });
}

export async function listAnnotationProjectKeys(lookupKeys: string[]): Promise<string[]> {
  if (!isTauriRuntime() || lookupKeys.length === 0) return [];
  return invoke<string[]>('list_annotation_project_keys', { lookupKeys });
}

export async function openAnnotationProjectInAnnotator(
  lookupKey: string
): Promise<LoadedAnnotationProjectSidecar> {
  return invoke<LoadedAnnotationProjectSidecar>('open_annotation_project_in_annotator', {
    lookupKey,
  });
}

export async function takePendingAnnotatorProject(): Promise<LoadedAnnotationProjectSidecar | null> {
  if (!isTauriRuntime()) return null;
  return invoke<LoadedAnnotationProjectSidecar | null>('take_pending_annotator_project');
}

// ============================================================================
// Item 7: All-in-One Floating Capture Dock + 3s/5s/10s Timer + Repeat Region
// ============================================================================

export type SelfTimerDelaySecs = 3 | 5 | 10;

export interface TimedCaptureRequest {
  delaySecs: number;
  region?: RectArea | null;
  displayId?: number | null;
  mode?: CaptureMode | null;
  autoCopy?: boolean | null;
}

export interface TimedCaptureResult {
  kind: 'overlay' | 'direct_region' | string;
  session?: CaptureSessionData | null;
  actionResponse?: CaptureActionResponse | null;
  restoredRegion?: RectArea | null;
}

export async function setActiveCaptureMode(
  mode: CaptureMode
): Promise<CaptureSessionData | null> {
  if (!isTauriRuntime()) return null;
  return invoke<CaptureSessionData | null>('set_active_capture_mode', { mode });
}

export async function startTimedCapture(
  request: TimedCaptureRequest
): Promise<TimedCaptureResult> {
  return invoke<TimedCaptureResult>('start_timed_capture', { request });
}

export async function getPreviousCaptureRegion(): Promise<LastCaptureRegion | null> {
  if (!isTauriRuntime()) return null;
  return invoke<LastCaptureRegion | null>('get_previous_capture_region');
}

export async function capturePreviousRegion(autoCopy = true): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('capture_previous_region', { autoCopy });
}

// ============================================================================
// Item 8: Automatic Wheel-Driven Scrolling & Horizontal Wide-Table Stitching
// ============================================================================

export type ScrollSpeedPresetId = 'slow' | 'normal' | 'fast';
export type ScrollCaptureDirection = 'vertical' | 'horizontal';

export interface ScrollDriverStatus {
  active: boolean;
  speedPreset: ScrollSpeedPresetId;
  direction: ScrollCaptureDirection;
  autoCompleted: boolean;
  statusMessage: string;
}

export async function startAutoScrollDriver(
  speedPreset: ScrollSpeedPresetId = 'normal',
  direction?: ScrollCaptureDirection
): Promise<ScrollDriverStatus> {
  return invoke<ScrollDriverStatus>('start_auto_scroll_driver', {
    speedPreset,
    direction: direction ?? null,
  });
}

export async function stopAutoScrollDriver(): Promise<ScrollDriverStatus> {
  return invoke<ScrollDriverStatus>('stop_auto_scroll_driver');
}

export async function setScrollCaptureDirection(
  direction: ScrollCaptureDirection,
  speedPreset?: ScrollSpeedPresetId
): Promise<ScrollStitchProgress> {
  return invoke<ScrollStitchProgress>('set_scroll_capture_direction', {
    direction,
    speedPreset: speedPreset ?? null,
  });
}

// ============================================================================
// Item 9: Isolated Transparent Alpha Window Shadow & Native File Drag-Out
// ============================================================================

export interface IsolatedWindowCaptureRequest {
  windowId?: number | null;
  frameId?: string | null;
  cropRect?: RectArea | null;
  action: 'copy' | 'save' | 'pin' | 'annotate' | 'dock';
  isolatedShadow?: boolean;
  cornerRadiusPx?: number;
  targetPath?: string | null;
}

export async function captureIsolatedWindow(
  request: IsolatedWindowCaptureRequest
): Promise<CaptureActionResponse> {
  return invoke<CaptureActionResponse>('capture_isolated_window', { request });
}

export async function dragOutExistingFile(
  filePath: string,
  historyId?: string | null
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('drag_out_existing_file', {
    filePath,
    historyId: historyId ?? null,
  });
}

export async function dragOutCaptureFile(params: {
  itemId?: string | null;
  frameId?: string | null;
  filePath?: string | null;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('drag_out_capture_file', {
    itemId: params.itemId ?? null,
    frameId: params.frameId ?? null,
    filePath: params.filePath ?? null,
  });
}

// ============================================================================
// Item 10: Synchronized Camera PiP Sidecar & Post-Production Studio Track
// ============================================================================

export type CameraPipCorner = 'bottom_left' | 'bottom_right' | 'top_left' | 'top_right';
export type CameraPipVisualShape = 'circle' | 'superellipse' | 'portrait';
export type CameraBokehMode = 'off' | 'bokeh' | 'studio_dark' | 'studio_aurora';

export interface CameraPipRecordingSyncPayload {
  active: boolean;
  paused: boolean;
  canceled: boolean;
  videoPath: string;
  startedAt: number;
}

export interface CameraPipHiddenRange {
  id: string;
  startMs: number;
  endMs: number;
}

export interface CameraPipTrackInfo {
  version: number;
  videoPath: string;
  pipVideoPath: string;
  pipMediaId: string;
  enabled: boolean;
  corner: CameraPipCorner;
  scale: number;
  shape: CameraPipVisualShape;
  mirrored: boolean;
  bokehMode: CameraBokehMode | string;
  beautyEnabled: boolean;
  hiddenSegmentIds: string[];
  hiddenRanges: CameraPipHiddenRange[];
  durationMs: number;
  updatedAt: number;
}

export interface SaveCameraPipSidecarRequest {
  videoPath?: string | null;
  webmBase64?: string | null;
  localPipVideoPath?: string | null;
  corner?: CameraPipCorner | null;
  scale?: number | null;
  shape?: CameraPipVisualShape | null;
  mirrored?: boolean | null;
  bokehMode?: string | null;
  beautyEnabled?: boolean | null;
  durationMs?: number | null;
}

export interface UpdateCameraPipTrackRequest {
  videoPath?: string | null;
  enabled?: boolean | null;
  corner?: CameraPipCorner | null;
  scale?: number | null;
  shape?: CameraPipVisualShape | null;
  mirrored?: boolean | null;
  hiddenSegmentIds?: string[] | null;
  hiddenRanges?: CameraPipHiddenRange[] | null;
}

export async function saveCameraPipSidecar(
  request: SaveCameraPipSidecarRequest
): Promise<CameraPipTrackInfo> {
  return invoke<CameraPipTrackInfo>('save_camera_pip_sidecar', { request });
}

export async function loadCameraPipSidecar(
  videoPath?: string | null
): Promise<CameraPipTrackInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<CameraPipTrackInfo | null>('load_camera_pip_sidecar', {
    videoPath: videoPath ?? null,
  });
}

export async function updateCameraPipTrack(
  request: UpdateCameraPipTrackRequest
): Promise<CameraPipTrackInfo> {
  return invoke<CameraPipTrackInfo>('update_camera_pip_track', { request });
}
