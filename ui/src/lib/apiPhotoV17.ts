/**
 * 瞬贴 PinShot 桌面版 — v1.17.0 专业图像、CAD 扩展矢量、加密压缩包内存解锁、
 * 完整 28 混合模式 PSD 分层树、专业相机原始格式与 GIF/APNG/动态 WebP 逐帧控制封装。
 */

import { invoke } from '@tauri-apps/api/core';
import { save as saveFileDialog } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from './api';
import type {
  ArchiveEntryDecodeResponse,
  ArchiveInspectResult,
  GifPlaybackMode,
  PsdLayerItem,
} from './apiPhotoUltimate';

export const ARCHIVE_PASSWORD_REQUIRED_PREFIX = 'ARCHIVE_PASSWORD_REQUIRED:';
export const ARCHIVE_PASSWORD_INVALID_PREFIX = 'ARCHIVE_PASSWORD_INVALID:';

export const ANIM_SPEED_PRESETS = [0.25, 0.5, 1, 1.5, 2, 3] as const;
export type AnimPlaybackSpeed = (typeof ANIM_SPEED_PRESETS)[number];

export type AnimatedExportFormatV17 = 'gif' | 'apng' | 'webp';

// ============================================================================
// 1. CAD Expanded Vector Scene v1.17 Types
// ============================================================================

export interface CadLayerInfoV17 {
  name: string;
  colorHex: string;
  visible: boolean;
  entityCount: number;
}

export type CadEntityV17 =
  | {
      kind: 'line';
      layer: string;
      colorHex: string;
      x1: number;
      y1: number;
      x2: number;
      y2: number;
    }
  | {
      kind: 'polyline';
      layer: string;
      colorHex: string;
      points: [number, number][];
      closed: boolean;
    }
  | {
      kind: 'circle';
      layer: string;
      colorHex: string;
      cx: number;
      cy: number;
      r: number;
    }
  | {
      kind: 'arc';
      layer: string;
      colorHex: string;
      cx: number;
      cy: number;
      r: number;
      startDeg: number;
      endDeg: number;
    };

export interface CadTextItemV17 {
  layer: string;
  colorHex: string;
  text: string;
  x: number;
  y: number;
  height: number;
  rotationDeg: number;
}

export interface CadHatchRegionV17 {
  layer: string;
  colorHex: string;
  patternName: string;
  solidFill: boolean;
  loops: [number, number][][];
}

export interface CadVectorSceneV17 {
  formatVersion: string;
  layers: CadLayerInfoV17[];
  entities: CadEntityV17[];
  texts: CadTextItemV17[];
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  hasVectorEntities: boolean;
  backdropPngDataUrl: string | null;
  backdropWidth: number;
  backdropHeight: number;
  hatches: CadHatchRegionV17[];
  decompressionMode: string;
  decompressedSections: string[];
  blocksDefined: number;
  insertsExpanded: number;
  splinesSampled: number;
  ellipsesSampled: number;
  dimensionsParsed: number;
}

// ============================================================================
// 2. Encrypted Archive Probe & Unlock Types
// ============================================================================

export interface ArchiveEncryptionProbe {
  isEncrypted: boolean;
  scheme: string;
  format: string;
  headerEncrypted: boolean;
}

export function isArchivePasswordRequiredError(err: unknown): boolean {
  const msg = err instanceof Error ? err.message : String(err ?? '');
  return msg.includes(ARCHIVE_PASSWORD_REQUIRED_PREFIX);
}

export function isArchivePasswordInvalidError(err: unknown): boolean {
  const msg = err instanceof Error ? err.message : String(err ?? '');
  return msg.includes(ARCHIVE_PASSWORD_INVALID_PREFIX);
}

export function stripArchivePasswordErrorPrefix(err: unknown): string {
  const msg = err instanceof Error ? err.message : String(err ?? '');
  return msg
    .replace(ARCHIVE_PASSWORD_REQUIRED_PREFIX, '')
    .replace(ARCHIVE_PASSWORD_INVALID_PREFIX, '')
    .trim();
}

// ============================================================================
// 3. Full PSD Compositor v1.17 Types (28 Blend Modes, Groups, Masks, TySh)
// ============================================================================

export type PsdNodeKind = 'pixel' | 'group' | 'text' | 'adjustment';

export interface PsdLayerNodeV17 {
  index: number;
  name: string;
  kind: PsdNodeKind;
  parentIndex: number | null;
  depth: number;
  childrenCount: number;
  expandedDefault: boolean;
  width: number;
  height: number;
  opacity: number;
  effectiveOpacity: number;
  visible: boolean;
  effectiveVisible: boolean;
  blendMode: string;
  blendModeLabel: string;
  hasMask: boolean;
  maskEnabled: boolean;
  textContent: string | null;
}

export interface PsdCompositeV17Response {
  frameId: string;
  pngDataUrl: string;
  width: number;
  height: number;
  docWidth: number;
  docHeight: number;
  colorMode: number;
  depth: number;
  layers: PsdLayerItem[];
  nodes: PsdLayerNodeV17[];
}

export function collectPsdDescendantIndices(
  nodes: PsdLayerNodeV17[],
  groupIndex: number
): number[] {
  const out: number[] = [];
  const queue: number[] = [groupIndex];
  const visited = new Set<number>([groupIndex]);
  while (queue.length > 0) {
    const cur = queue.shift()!;
    for (const node of nodes) {
      if (node.parentIndex === cur && !visited.has(node.index)) {
        visited.add(node.index);
        out.push(node.index);
        queue.push(node.index);
      }
    }
  }
  return out;
}

export function isPsdNodeHiddenByCollapsedAncestor(
  node: PsdLayerNodeV17,
  nodeMap: Map<number, PsdLayerNodeV17>,
  collapsedGroups: Set<number>
): boolean {
  let parent = node.parentIndex;
  let guard = 0;
  while (parent !== null && guard < 32) {
    if (collapsedGroups.has(parent)) return true;
    parent = nodeMap.get(parent)?.parentIndex ?? null;
    guard += 1;
  }
  return false;
}

export function psdColorModeLabel(colorMode: number, depth: number): string {
  const space =
    colorMode === 4
      ? 'CMYK'
      : colorMode === 1
        ? '灰度'
        : colorMode === 3
          ? 'RGB'
          : `模式 ${colorMode}`;
  return `${space} ${depth}-bit`;
}

// ============================================================================
// 4. Camera RAW (.cr3 / .raf / X-Trans) & EXR / Container Inspect Types
// ============================================================================

export interface CameraRawInspectV17 {
  formatLabel: string;
  sensorWidth: number;
  sensorHeight: number;
  previewWidth: number;
  previewHeight: number;
  cameraModel: string;
  codecDetail: string;
  cfaType: string;
  cmtBoxes: string[];
  hasEmbeddedPreview: boolean;
}

// ============================================================================
// 5. Animated GIF / APNG / WebP Timeline & 24-bit Transparent Maker Types
// ============================================================================

export interface AnimationTimelineFrameDto {
  index: number;
  delayMs: number;
  pngDataUrl: string;
}

export interface AnimationTimelineResponse {
  formatLabel: string;
  width: number;
  height: number;
  frameCount: number;
  totalDurationMs: number;
  loopCount: number;
  frames: AnimationTimelineFrameDto[];
}

export interface ExtractAnimFramesV17Result {
  targetDir: string;
  formatLabel: string;
  exportedCount: number;
}

export interface ComposeAnimatedApngWebpRequest {
  sourcePaths: string[];
  outputFormat: 'apng' | 'webp';
  fps: number;
  maxEdge: number;
  playbackMode?: GifPlaybackMode;
  fitMode?: 'contain' | 'cover';
  transparentBg?: boolean;
  backgroundHex?: string;
  loopCount?: number;
  targetPath: string;
}

export interface ComposeAnimatedApngWebpResult {
  savedPath: string;
  formatLabel: string;
  width: number;
  height: number;
  frameCount: number;
  fps: number;
  fileSizeBytes: number;
  previewDataUrl: string;
}

export function computeScaledFrameDelayMs(rawDelayMs: number, speed: number): number {
  const safeSpeed = Number.isFinite(speed) && speed > 0 ? Math.min(3, Math.max(0.25, speed)) : 1;
  const safeRaw = Number.isFinite(rawDelayMs) && rawDelayMs > 0 ? rawDelayMs : 100;
  return Math.max(16, Math.round(safeRaw / safeSpeed));
}

export function formatAnimTimelineMs(ms: number): string {
  const safe = Math.max(0, Math.round(ms));
  if (safe < 1000) return `${safe} ms`;
  return `${(safe / 1000).toFixed(2)} s`;
}

// ============================================================================
// IPC Wrappers (1:1 parity with src-tauri/src/commands/photo_pro.rs)
// ============================================================================

export async function photoParseCadSceneV17(filePath: string): Promise<CadVectorSceneV17> {
  return invoke<CadVectorSceneV17>('photo_parse_cad_scene_v17', { filePath });
}

export async function photoProbeArchiveEncryption(
  archivePath: string
): Promise<ArchiveEncryptionProbe> {
  return invoke<ArchiveEncryptionProbe>('photo_probe_archive_encryption', { archivePath });
}

export async function photoInspectArchiveWithPassword(
  archivePath: string,
  password?: string | null
): Promise<ArchiveInspectResult> {
  return invoke<ArchiveInspectResult>('photo_inspect_archive_with_password', {
    archivePath,
    password: password ?? null,
  });
}

export async function photoDecodeArchiveEntryWithPassword(
  archivePath: string,
  entryPath: string,
  maxEdge = 2560,
  password?: string | null
): Promise<ArchiveEntryDecodeResponse> {
  return invoke<ArchiveEntryDecodeResponse>('photo_decode_archive_entry_with_password', {
    archivePath,
    entryPath,
    maxEdge,
    password: password ?? null,
  });
}

export async function photoRenderPsdLayersV17(
  filePath: string,
  visibleIndices?: number[] | null,
  maxEdge = 2560
): Promise<PsdCompositeV17Response> {
  return invoke<PsdCompositeV17Response>('photo_render_psd_layers_v17', {
    filePath,
    visibleIndices: visibleIndices ?? null,
    maxEdge,
  });
}

export async function photoInspectCameraRawV17(filePath: string): Promise<CameraRawInspectV17> {
  return invoke<CameraRawInspectV17>('photo_inspect_camera_raw_v17', { filePath });
}

export async function photoDecodeAnimationTimeline(
  filePath: string,
  maxEdge = 1440
): Promise<AnimationTimelineResponse> {
  return invoke<AnimationTimelineResponse>('photo_decode_animation_timeline', {
    filePath,
    maxEdge,
  });
}

export async function photoExtractAnimationFramesV17(
  filePath: string,
  targetDir: string
): Promise<ExtractAnimFramesV17Result> {
  return invoke<ExtractAnimFramesV17Result>('photo_extract_animation_frames_v17', {
    filePath,
    targetDir,
  });
}

export async function photoComposeAnimatedApngWebp(
  request: ComposeAnimatedApngWebpRequest
): Promise<ComposeAnimatedApngWebpResult> {
  return invoke<ComposeAnimatedApngWebpResult>('photo_compose_animated_apng_webp', { request });
}

export async function pickAnimatedSavePathV17(
  format: 'apng' | 'webp',
  defaultPath: string
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const filter =
    format === 'webp'
      ? { name: '透明动态 WebP 动图', extensions: ['webp'] }
      : { name: '24 位透明 APNG 动图', extensions: ['png', 'apng'] };
  const picked = await saveFileDialog({
    defaultPath,
    filters: [filter],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}
