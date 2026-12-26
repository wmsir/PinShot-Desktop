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

export const ICO_SIZE_PRESETS = [16, 32, 48, 64, 128, 256] as const;
export type IcoSizePreset = (typeof ICO_SIZE_PRESETS)[number];

export const EXTENDED_ARCHIVE_EXTENSIONS_V18 = [
  'zip',
  'cbz',
  '7z',
  'rar',
  'cbr',
  'epub',
  'tar',
  'tgz',
  'gz',
  'zst',
  'tzst',
] as const;

export type LongPageAspectPreset = '3:4' | '9:16' | '1:1' | 'A4' | 'custom';

export const LONG_PAGE_ASPECT_PRESETS: ReadonlyArray<{
  id: LongPageAspectPreset;
  label: string;
  desc: string;
}> = [
  { id: '3:4', label: '3:4 笔记长图', desc: '适配图文社区竖版卡片比例' },
  { id: '9:16', label: '9:16 手机全屏', desc: '适配移动端竖屏动态与快拍' },
  { id: '1:1', label: '1:1 方形图组', desc: '适配社交九宫格与方形轮播' },
  { id: 'A4', label: 'A4 纸张打印', desc: '按 1:1.414 标准 A4 纵横比自动分页' },
];

export const LOSSLESS_METADATA_FORMATS_V18 = [
  'jpg',
  'jpeg',
  'jpe',
  'jfif',
  'png',
  'webp',
  'tif',
  'tiff',
  'heic',
  'heif',
  'hif',
  'avif',
] as const;

export function isExtendedArchivePathV18(filePath: string | null | undefined): boolean {
  if (!filePath) return false;
  const lower = filePath.trim().toLowerCase();
  if (lower.endsWith('.tar.gz') || lower.endsWith('.tar.zst')) return true;
  const dot = lower.lastIndexOf('.');
  if (dot < 0) return false;
  const ext = lower.slice(dot + 1);
  return (
    ext === 'zip' ||
    ext === 'cbz' ||
    ext === '7z' ||
    ext === 'rar' ||
    ext === 'cbr' ||
    ext === 'epub' ||
    ext === 'tar' ||
    ext === 'tgz' ||
    ext === 'tzst'
  );
}

export function isLosslessMetadataFormatV18(formatOrExt: string | null | undefined): boolean {
  if (!formatOrExt) return false;
  const clean = formatOrExt.trim().replace(/^\./, '').toLowerCase();
  return (LOSSLESS_METADATA_FORMATS_V18 as readonly string[]).includes(clean);
}

export function normalizeIcoSizesV18(sizes: readonly number[]): number[] {
  const unique = new Set<number>();
  for (const s of sizes) {
    if (Number.isFinite(s)) {
      const n = Math.round(s);
      if (n >= 1 && n <= 256) unique.add(n);
    }
  }
  if (unique.size === 0) return [...ICO_SIZE_PRESETS];
  return [...unique].sort((a, b) => a - b);
}

export function clampCustomGridDimsV18(
  rows: number,
  cols: number
): { rows: number; cols: number } {
  const safeRows = Number.isFinite(rows) ? Math.min(12, Math.max(1, Math.round(rows))) : 3;
  const safeCols = Number.isFinite(cols) ? Math.min(12, Math.max(1, Math.round(cols))) : 3;
  return { rows: safeRows, cols: safeCols };
}

export function computeSmartLongPageIdealHeight(
  width: number,
  preset: LongPageAspectPreset,
  customHeight?: number
): number {
  const safeW = Math.max(16, Math.round(width));
  switch (preset) {
    case '9:16':
      return Math.max(64, Math.round((safeW * 16) / 9));
    case '1:1':
      return Math.max(64, safeW);
    case 'A4':
      return Math.max(64, Math.round(safeW * Math.SQRT2));
    case 'custom':
      return Math.max(64, Math.round(customHeight ?? (safeW * 4) / 3));
    case '3:4':
    default:
      return Math.max(64, Math.round((safeW * 4) / 3));
  }
}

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
  layouts?: string[];
  entityLayouts?: string[];
  textLayouts?: string[];
  hatchLayouts?: string[];
}

export function filterCadSceneByLayoutAndLayers(
  scene: CadVectorSceneV17,
  activeLayout: string,
  layerVisibility: Record<string, boolean>
): {
  entities: CadEntityV17[];
  texts: CadTextItemV17[];
  hatches: CadHatchRegionV17[];
} {
  const targetLay = activeLayout.trim().toLowerCase();
  const matchAll = !targetLay || targetLay === 'all';
  const matchLayout = (arr: string[] | undefined, idx: number): boolean => {
    if (matchAll) return true;
    const actual = (arr?.[idx] ?? 'Model').trim().toLowerCase();
    return actual === targetLay;
  };
  return {
    entities: scene.entities.filter(
      (e, idx) => layerVisibility[e.layer] !== false && matchLayout(scene.entityLayouts, idx)
    ),
    texts: scene.texts.filter(
      (t, idx) => layerVisibility[t.layer] !== false && matchLayout(scene.textLayouts, idx)
    ),
    hatches: (scene.hatches ?? []).filter(
      (h, idx) => layerVisibility[h.layer] !== false && matchLayout(scene.hatchLayouts, idx)
    ),
  };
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
  label?: string;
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

// ============================================================================
// v1.18.0 Deep Format & CAD / Grid Studio Parity IPC Wrappers
// ============================================================================

export interface ExportMultiSizeIcoRequest {
  sourcePath?: string | null;
  frameId?: string | null;
  sizes: number[];
  targetPath: string;
}

export interface ExportMultiSizeIcoResult {
  savedPath: string;
  sizes: number[];
  layerCount: number;
  fileSizeBytes: number;
}

export interface SliceCustomGridV18Request {
  sourcePath?: string | null;
  frameId?: string | null;
  rows: number;
  cols: number;
  squareCells?: boolean;
  cornerRadiusPx?: number;
  outerPaddingPx?: number;
  gapPx?: number;
  backgroundHex?: string;
  outputFormat?: 'png' | 'jpg';
  quality?: number;
  filePrefix?: string | null;
  targetDir: string;
}

export interface SliceLongImagePagesRequest {
  sourcePath?: string | null;
  frameId?: string | null;
  aspectPreset: LongPageAspectPreset;
  customPageHeight?: number | null;
  searchBandPct?: number;
  cornerRadiusPx?: number;
  outerPaddingPx?: number;
  backgroundHex?: string;
  outputFormat?: 'png' | 'jpg';
  quality?: number;
  filePrefix?: string | null;
  targetDir: string;
}

export interface SliceLongImagePagesResult {
  targetDir: string;
  aspectPreset: string;
  pageCount: number;
  cutYs: number[];
  savedPaths: string[];
  previewTiles: string[];
}

export interface ExportCadVectorRequest {
  filePath: string;
  outputFormat: 'svg' | 'pdf';
  activeLayout?: string | null;
  visibleLayers?: string[] | null;
  lightPaper?: boolean;
  targetPath: string;
}

export interface ExportCadVectorResult {
  savedPath: string;
  format: 'SVG' | 'PDF';
  bytesWritten: number;
}

export async function exportPhotoMultiSizeIco(
  request: ExportMultiSizeIcoRequest
): Promise<ExportMultiSizeIcoResult> {
  return invoke<ExportMultiSizeIcoResult>('export_photo_multi_size_ico', {
    request: {
      ...request,
      sizes: normalizeIcoSizesV18(request.sizes),
    },
  });
}

export async function photoSliceCustomGridV18(
  request: SliceCustomGridV18Request
): Promise<{
  targetDir: string;
  rows: number;
  cols: number;
  cellWidth: number;
  cellHeight: number;
  savedPaths: string[];
  previewTiles: string[];
}> {
  const { rows, cols } = clampCustomGridDimsV18(request.rows, request.cols);
  return invoke('photo_slice_social_grid', {
    request: {
      ...request,
      rows,
      cols,
    },
  });
}

export async function photoSliceLongImageSmartPages(
  request: SliceLongImagePagesRequest
): Promise<SliceLongImagePagesResult> {
  return invoke<SliceLongImagePagesResult>('photo_slice_long_image_smart_pages', { request });
}

export async function exportPhotoCadVector(
  request: ExportCadVectorRequest
): Promise<ExportCadVectorResult> {
  return invoke<ExportCadVectorResult>('export_photo_cad_vector', { request });
}

export async function pickIcoSavePathV18(defaultPath: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await saveFileDialog({
    defaultPath,
    filters: [{ name: '多尺寸 ICO 图标文件', extensions: ['ico'] }],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}

export async function pickCadVectorSavePathV18(
  format: 'svg' | 'pdf',
  defaultPath: string
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const filter =
    format === 'pdf'
      ? { name: '无损矢量 PDF 图纸', extensions: ['pdf'] }
      : { name: '无损矢量 SVG 图纸', extensions: ['svg'] };
  const picked = await saveFileDialog({
    defaultPath,
    filters: [filter],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}

export async function pickExtendedArchivePathV18(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({
    multiple: false,
    title: '选择漫画包、电子书或归档图包直接看图',
    filters: [
      {
        name: '图包 / 漫画 / 电子书归档',
        extensions: [...EXTENDED_ARCHIVE_EXTENSIONS_V18],
      },
    ],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}
