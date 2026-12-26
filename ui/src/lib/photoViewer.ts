/**
 * 瞬贴 PinShot Desktop — High-Speed Photo Viewer Engine
 *
 * Pure TypeScript viewport zoom/pan geometry, Eagle-Eye minimap solver,
 * directory natural sorting & filtering, live RGB/luminance histogram,
 * pixel eyedropper formatting, batch rename preview, and viewer preferences.
 */

import type { PhotoEditorSession, PhotoSiblingEntry } from './types';

export type ViewerBackdropId = 'follow_app' | 'obsidian' | 'light' | 'neutral' | 'checker';
export type ViewerWheelMode = 'zoom' | 'navigate';
export type ViewerSortField = 'name' | 'modified' | 'size' | 'format';
export type SlideshowTransitionId = 'fade' | 'zoom' | 'none';

export interface PhotoViewerPrefs {
  backdrop: ViewerBackdropId;
  wheelMode: ViewerWheelMode;
  loopNavigation: boolean;
  showFilmstrip: boolean;
  showMinimap: boolean;
  slideshowIntervalSec: number;
  slideshowTransition: SlideshowTransitionId;
  slideshowRandom: boolean;
  sortField: ViewerSortField;
  sortAsc: boolean;
}

export const DEFAULT_PHOTO_VIEWER_PREFS: PhotoViewerPrefs = {
  backdrop: 'follow_app',
  wheelMode: 'zoom',
  loopNavigation: true,
  showFilmstrip: true,
  showMinimap: true,
  slideshowIntervalSec: 3,
  slideshowTransition: 'fade',
  slideshowRandom: false,
  sortField: 'name',
  sortAsc: true,
};

const PREFS_STORAGE_KEY_V2 = 'pinshot.photoViewer.prefs.v2';
const PREFS_STORAGE_KEY_V1 = 'pinshot.photoViewer.prefs.v1';

function isValidViewerBackdrop(val: unknown): val is ViewerBackdropId {
  return (
    val === 'follow_app' ||
    val === 'obsidian' ||
    val === 'light' ||
    val === 'neutral' ||
    val === 'checker'
  );
}

export function loadPhotoViewerPrefs(): PhotoViewerPrefs {
  if (typeof localStorage === 'undefined') {
    return { ...DEFAULT_PHOTO_VIEWER_PREFS };
  }
  try {
    const rawV2 = localStorage.getItem(PREFS_STORAGE_KEY_V2);
    const rawV1 = rawV2 ? null : localStorage.getItem(PREFS_STORAGE_KEY_V1);
    const raw = rawV2 ?? rawV1;
    if (!raw) return { ...DEFAULT_PHOTO_VIEWER_PREFS };
    const parsed = JSON.parse(raw) as Partial<PhotoViewerPrefs>;
    const backdrop: ViewerBackdropId = rawV2
      ? isValidViewerBackdrop(parsed.backdrop)
        ? parsed.backdrop
        : DEFAULT_PHOTO_VIEWER_PREFS.backdrop
      : 'follow_app';
    return {
      backdrop,
      wheelMode:
        parsed.wheelMode === 'zoom' || parsed.wheelMode === 'navigate'
          ? parsed.wheelMode
          : DEFAULT_PHOTO_VIEWER_PREFS.wheelMode,
      loopNavigation:
        typeof parsed.loopNavigation === 'boolean'
          ? parsed.loopNavigation
          : DEFAULT_PHOTO_VIEWER_PREFS.loopNavigation,
      showFilmstrip:
        typeof parsed.showFilmstrip === 'boolean'
          ? parsed.showFilmstrip
          : DEFAULT_PHOTO_VIEWER_PREFS.showFilmstrip,
      showMinimap:
        typeof parsed.showMinimap === 'boolean'
          ? parsed.showMinimap
          : DEFAULT_PHOTO_VIEWER_PREFS.showMinimap,
      slideshowIntervalSec:
        typeof parsed.slideshowIntervalSec === 'number' &&
        parsed.slideshowIntervalSec >= 1 &&
        parsed.slideshowIntervalSec <= 30
          ? Math.round(parsed.slideshowIntervalSec)
          : DEFAULT_PHOTO_VIEWER_PREFS.slideshowIntervalSec,
      slideshowTransition:
        parsed.slideshowTransition === 'fade' ||
        parsed.slideshowTransition === 'zoom' ||
        parsed.slideshowTransition === 'none'
          ? parsed.slideshowTransition
          : DEFAULT_PHOTO_VIEWER_PREFS.slideshowTransition,
      slideshowRandom: Boolean(parsed.slideshowRandom),
      sortField:
        parsed.sortField === 'name' ||
        parsed.sortField === 'modified' ||
        parsed.sortField === 'size' ||
        parsed.sortField === 'format'
          ? parsed.sortField
          : DEFAULT_PHOTO_VIEWER_PREFS.sortField,
      sortAsc: typeof parsed.sortAsc === 'boolean' ? parsed.sortAsc : true,
    };
  } catch {
    return { ...DEFAULT_PHOTO_VIEWER_PREFS };
  }
}

export function savePhotoViewerPrefs(prefs: PhotoViewerPrefs): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(PREFS_STORAGE_KEY_V2, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota errors
  }
}

export const VIEWER_BACKDROP_OPTIONS: ReadonlyArray<{
  id: ViewerBackdropId;
  label: string;
  swatch: string;
}> = [
  {
    id: 'follow_app',
    label: '随主界面',
    swatch: 'linear-gradient(135deg, #faf8ff 0%, #e7e7f4 48%, #191b24 52%, #0b0e16 100%)',
  },
  { id: 'obsidian', label: '暗夜护眼', swatch: '#0e1117' },
  { id: 'neutral', label: '中性影灰', swatch: '#2b303b' },
  { id: 'light', label: '纯净亮白', swatch: '#f3f5f8' },
  {
    id: 'checker',
    label: '透明棋盘',
    swatch:
      'repeating-conic-gradient(#cbd5e1 0% 25%, #f8fafc 0% 50%) 50% / 10px 10px',
  },
];

export const SLIDESHOW_INTERVAL_OPTIONS: readonly number[] = [1, 2, 3, 5, 8, 10];

// ============================================================================
// Zoom, 2D Pan & Eagle-Eye Minimap Geometry
// ============================================================================

export const MIN_VIEWER_ZOOM = 0.05;
export const MAX_VIEWER_ZOOM = 16.0;

export function clampViewerZoom(z: number): number {
  if (!Number.isFinite(z)) return 1.0;
  return Math.min(MAX_VIEWER_ZOOM, Math.max(MIN_VIEWER_ZOOM, z));
}

/**
 * Clamps pan offsets `(panX, panY)` relative to stage center so oversized images can pan
 * smoothly edge-to-edge without flying off-screen, while smaller images stay neatly centered.
 */
export function clampPanOffset(
  panX: number,
  panY: number,
  contentW: number,
  contentH: number,
  viewportW: number,
  viewportH: number
): { panX: number; panY: number } {
  const safePanX = Number.isFinite(panX) ? panX : 0;
  const safePanY = Number.isFinite(panY) ? panY : 0;
  const maxX = Math.max(0, (contentW - viewportW) / 2 + 24);
  const maxY = Math.max(0, (contentH - viewportH) / 2 + 24);
  return {
    panX: contentW <= viewportW ? 0 : Math.min(maxX, Math.max(-maxX, safePanX)),
    panY: contentH <= viewportH ? 0 : Math.min(maxY, Math.max(-maxY, safePanY)),
  };
}

/**
 * Computes new `(panX, panY)` after zooming from `oldZoom` to `newZoom` while anchoring the
 * point `(cursorOffsetX, cursorOffsetY)` measured from the stage center.
 */
export function computeCursorAnchoredZoom(
  oldZoom: number,
  newZoom: number,
  panX: number,
  panY: number,
  cursorOffsetX: number,
  cursorOffsetY: number
): { panX: number; panY: number } {
  if (oldZoom <= 0 || !Number.isFinite(oldZoom) || !Number.isFinite(newZoom)) {
    return { panX, panY };
  }
  const ratio = newZoom / oldZoom;
  return {
    panX: cursorOffsetX - (cursorOffsetX - panX) * ratio,
    panY: cursorOffsetY - (cursorOffsetY - panY) * ratio,
  };
}

export interface MinimapViewportRect {
  visible: boolean;
  x: number; // 0..1
  y: number; // 0..1
  w: number; // 0..1
  h: number; // 0..1
}

/**
 * Returns the normalized viewport indicator rectangle inside `[0, 1]^2` for the Eagle-Eye minimap.
 */
export function computeMinimapViewportRect(
  panX: number,
  panY: number,
  contentW: number,
  contentH: number,
  viewportW: number,
  viewportH: number
): MinimapViewportRect {
  if (contentW <= 0 || contentH <= 0 || viewportW <= 0 || viewportH <= 0) {
    return { visible: false, x: 0, y: 0, w: 1, h: 1 };
  }
  const overflows = contentW > viewportW + 8 || contentH > viewportH + 8;
  if (!overflows) {
    return { visible: false, x: 0, y: 0, w: 1, h: 1 };
  }
  const imgLeft = viewportW / 2 + panX - contentW / 2;
  const imgTop = viewportH / 2 + panY - contentH / 2;
  const rawX = (0 - imgLeft) / contentW;
  const rawY = (0 - imgTop) / contentH;
  const rawW = viewportW / contentW;
  const rawH = viewportH / contentH;

  const x = Math.min(1, Math.max(0, rawX));
  const y = Math.min(1, Math.max(0, rawY));
  const x2 = Math.min(1, Math.max(x, rawX + rawW));
  const y2 = Math.min(1, Math.max(y, rawY + rawH));
  return {
    visible: true,
    x,
    y,
    w: Math.max(0.05, x2 - x),
    h: Math.max(0.05, y2 - y),
  };
}

/** Converts a normalized click/drag center `(normX, normY)` in the minimap into stage pan offsets. */
export function minimapNormToPan(
  normX: number,
  normY: number,
  contentW: number,
  contentH: number,
  viewportW: number,
  viewportH: number
): { panX: number; panY: number } {
  const clampedX = Math.min(1, Math.max(0, normX));
  const clampedY = Math.min(1, Math.max(0, normY));
  const rawPanX = (0.5 - clampedX) * contentW;
  const rawPanY = (0.5 - clampedY) * contentH;
  return clampPanOffset(rawPanX, rawPanY, contentW, contentH, viewportW, viewportH);
}

// ============================================================================
// Natural Directory Sorting & Filtering
// ============================================================================

const naturalCollator =
  typeof Intl !== 'undefined'
    ? new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })
    : null;

export function compareNaturalNames(a: string, b: string): number {
  if (naturalCollator) return naturalCollator.compare(a, b);
  return a.toLowerCase().localeCompare(b.toLowerCase());
}

export function sortAndFilterSiblings(
  siblings: readonly PhotoSiblingEntry[],
  sortField: ViewerSortField,
  sortAsc: boolean,
  query = ''
): PhotoSiblingEntry[] {
  const q = query.trim().toLowerCase();
  const filtered = q
    ? siblings.filter(
        (s) =>
          s.fileName.toLowerCase().includes(q) || s.formatLabel.toLowerCase().includes(q)
      )
    : [...siblings];

  const dir = sortAsc ? 1 : -1;
  filtered.sort((a, b) => {
    let cmp = 0;
    if (sortField === 'modified') {
      cmp = (a.modifiedAtMs || 0) - (b.modifiedAtMs || 0);
    } else if (sortField === 'size') {
      cmp = (a.fileSizeBytes || 0) - (b.fileSizeBytes || 0);
    } else if (sortField === 'format') {
      cmp = a.formatLabel.localeCompare(b.formatLabel);
    }
    if (cmp === 0) {
      cmp = compareNaturalNames(a.fileName, b.fileName);
    }
    return cmp * dir;
  });
  return filtered;
}

// ============================================================================
// Live RGB + Luminance Histogram
// ============================================================================

export interface PhotoHistogramData {
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  luma: Uint32Array;
  maxCount: number;
}

export function computeImageHistogram(
  rgba: Uint8ClampedArray,
  width: number,
  height: number
): PhotoHistogramData {
  const r = new Uint32Array(256);
  const g = new Uint32Array(256);
  const b = new Uint32Array(256);
  const luma = new Uint32Array(256);
  const totalPx = Math.max(0, Math.min(width * height, Math.floor(rgba.length / 4)));
  const stridePx = Math.max(1, Math.floor(totalPx / 65536));

  for (let px = 0; px < totalPx; px += stridePx) {
    const off = px * 4;
    if (rgba[off + 3] === 0) continue;
    const rv = rgba[off];
    const gv = rgba[off + 1];
    const bv = rgba[off + 2];
    const lv = Math.min(255, Math.round(0.299 * rv + 0.587 * gv + 0.114 * bv));
    r[rv] += 1;
    g[gv] += 1;
    b[bv] += 1;
    luma[lv] += 1;
  }

  // Exclude extreme clipping bins (0 and 255) from normalization unless they dominate completely
  let maxCount = 1;
  for (let i = 1; i < 255; i++) {
    if (r[i] > maxCount) maxCount = r[i];
    if (g[i] > maxCount) maxCount = g[i];
    if (b[i] > maxCount) maxCount = b[i];
    if (luma[i] > maxCount) maxCount = luma[i];
  }
  if (maxCount <= 1) {
    maxCount = Math.max(1, r[0], r[255], g[0], g[255], b[0], b[255], luma[0], luma[255]);
  }
  return { r, g, b, luma, maxCount };
}

// ============================================================================
// Pixel Eyedropper & EXIF Text Formatter
// ============================================================================

export function rgbToHex(r: number, g: number, b: number): string {
  const toHex = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0').toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function rgbToHslText(r: number, g: number, b: number): string {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (d > 0) {
    s = d / (1 - Math.abs(2 * l - 1));
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return `HSL(${Math.round(h)}°, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)`;
}

export function formatTimestampLocal(ms: number): string {
  if (!ms || !Number.isFinite(ms)) return '—';
  try {
    const d = new Date(ms);
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
  } catch {
    return '—';
  }
}

export function formatExifSummaryText(session: PhotoEditorSession, fileSizeLabel: string): string {
  const lines: string[] = [
    `文件名：${session.fileName}`,
    `格式：${session.formatLabel}${session.isAnimated ? `（动图 · ${session.frameCount} 帧）` : ''}`,
    `分辨率：${session.originalWidth} × ${session.originalHeight} px (${((session.originalWidth * session.originalHeight) / 1_000_000).toFixed(2)} MP)`,
    `文件大小：${fileSizeLabel}`,
  ];
  if (session.sourcePath) lines.push(`文件路径：${session.sourcePath}`);
  if (session.modifiedAtMs) lines.push(`修改时间：${formatTimestampLocal(session.modifiedAtMs)}`);

  const ex = session.exif;
  if (ex && ex.hasExif) {
    lines.push('--- 拍摄参数 (EXIF) ---');
    const cam = [ex.cameraMake, ex.cameraModel].filter(Boolean).join(' ').trim();
    if (cam) lines.push(`相机设备：${cam}`);
    if (ex.lensModel) lines.push(`镜头型号：${ex.lensModel}`);
    if (ex.dateTaken) lines.push(`拍摄时间：${ex.dateTaken}`);
    const shotParts = [
      ex.focalLength,
      ex.focalLength35mm ? `(等效 ${ex.focalLength35mm})` : '',
      ex.fNumber,
      ex.exposureTime,
      ex.iso ? `ISO ${ex.iso}` : '',
      ex.exposureBias,
    ].filter(Boolean);
    if (shotParts.length > 0) lines.push(`曝光组合：${shotParts.join(' · ')}`);
    if (ex.meteringMode) lines.push(`测光模式：${ex.meteringMode}`);
    if (ex.whiteBalance) lines.push(`白平衡：${ex.whiteBalance}`);
    if (ex.flash) lines.push(`闪光灯：${ex.flash}`);
    if (ex.colorSpace) lines.push(`色彩空间：${ex.colorSpace}`);
    if (ex.dpiX && ex.dpiY) lines.push(`打印分辨率：${ex.dpiX} × ${ex.dpiY} DPI`);
    if (ex.software) lines.push(`处理软件：${ex.software}`);
    if (ex.gpsLat !== null && ex.gpsLon !== null) {
      lines.push(`GPS 坐标：${ex.gpsLat.toFixed(6)}, ${ex.gpsLon.toFixed(6)}`);
    }
  }
  return lines.join('\n');
}

export function previewBatchRename(
  fileNames: readonly string[],
  renameEnabled: boolean,
  prefix: string,
  startIndex: number,
  padDigits: number,
  ext: string
): Array<{ before: string; after: string }> {
  const cleanPrefix = (prefix.trim() || 'Photo').replace(/[<>:"/\\|?*]+/g, '_');
  const pad = Math.min(6, Math.max(1, Math.round(padDigits || 3)));
  const start = Math.max(0, Math.round(startIndex || 1));
  return fileNames.map((name, idx) => {
    const dot = name.lastIndexOf('.');
    const stem = dot > 0 ? name.slice(0, dot) : name;
    const afterStem = renameEnabled
      ? `${cleanPrefix}_${String(start + idx).padStart(pad, '0')}`
      : stem;
    return { before: name, after: `${afterStem}.${ext}` };
  });
}

// ============================================================================
// Multi-Tab Photo Viewer State, Favorites, Collage Templates & Multi-Up Print
// ============================================================================

export interface PhotoViewerTab {
  id: string;
  path: string | null;
  frameId: string;
  title: string;
  formatLabel: string;
  thumbToken: string;
  documentKind: 'image' | 'pdf' | 'ofd';
}

export function upsertViewerTab(
  tabs: readonly PhotoViewerTab[],
  session: PhotoEditorSession,
  maxTabs = 16
): { tabs: PhotoViewerTab[]; activeTabId: string } {
  const key = session.sourcePath ? `path:${session.sourcePath}` : `sess:${session.sessionId}`;
  const docKind = session.documentKind ?? 'image';
  const entry: PhotoViewerTab = {
    id: key,
    path: session.sourcePath,
    frameId: session.frameId,
    title: session.fileName,
    formatLabel: session.formatLabel,
    thumbToken: session.rawMediaToken ?? '',
    documentKind: docKind,
  };
  const existingIdx = tabs.findIndex((t) => t.id === key);
  if (existingIdx >= 0) {
    const next = [...tabs];
    next[existingIdx] = entry;
    return { tabs: next, activeTabId: key };
  }
  const next = [...tabs, entry];
  if (next.length > maxTabs) {
    next.shift();
  }
  return { tabs: next, activeTabId: key };
}

export function removeViewerTab(
  tabs: readonly PhotoViewerTab[],
  closingId: string,
  currentActiveId: string
): { tabs: PhotoViewerTab[]; nextActiveTab: PhotoViewerTab | null } {
  const idx = tabs.findIndex((t) => t.id === closingId);
  if (idx < 0) {
    return {
      tabs: [...tabs],
      nextActiveTab: tabs.find((t) => t.id === currentActiveId) ?? null,
    };
  }
  const next = tabs.filter((t) => t.id !== closingId);
  if (closingId !== currentActiveId) {
    return {
      tabs: next,
      nextActiveTab: next.find((t) => t.id === currentActiveId) ?? null,
    };
  }
  if (next.length === 0) {
    return { tabs: [], nextActiveTab: null };
  }
  const fallbackIdx = Math.min(idx, next.length - 1);
  return { tabs: next, nextActiveTab: next[fallbackIdx] };
}

const FAVORITES_STORAGE_KEY = 'pinshot.photoViewer.favorites.v1';

export function loadPhotoFavorites(): string[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(FAVORITES_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((v): v is string => typeof v === 'string') : [];
  } catch {
    return [];
  }
}

export function savePhotoFavorites(paths: readonly string[]): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(FAVORITES_STORAGE_KEY, JSON.stringify(paths.slice(0, 1000)));
  } catch {
    // Ignore quota errors
  }
}

export function toggleFavoritePath(paths: readonly string[], targetPath: string): string[] {
  if (!targetPath) return [...paths];
  return paths.includes(targetPath)
    ? paths.filter((p) => p !== targetPath)
    : [targetPath, ...paths];
}

export interface CollageTemplateSpec {
  id: string;
  label: string;
  cells: number;
  desc: string;
}

export const COLLAGE_TEMPLATE_OPTIONS: readonly CollageTemplateSpec[] = [
  { id: 'grid_2_h', label: '2图左右', cells: 2, desc: '双图横排对照' },
  { id: 'grid_2_v', label: '2图上下', cells: 2, desc: '双图竖排海报' },
  { id: 'grid_3_cols', label: '3图三联', cells: 3, desc: '三栏全景画廊' },
  { id: 'grid_1_plus_2', label: '1大+2小', cells: 3, desc: '主图精选排版' },
  { id: 'grid_2x2', label: '4宫格', cells: 4, desc: '经典四宫格' },
  { id: 'grid_3x2', label: '6宫格', cells: 6, desc: '旅行六图拼板' },
  { id: 'grid_3x3', label: '9宫格', cells: 9, desc: '朋友圈九宫格' },
];

export type MultiUpPrintLayout = 1 | 2 | 4 | 9;

export const PRINT_LAYOUT_OPTIONS: ReadonlyArray<{
  perPage: MultiUpPrintLayout;
  label: string;
  desc: string;
}> = [
  { perPage: 1, label: '每页 1 张', desc: '整页高清大图打印' },
  { perPage: 2, label: '每页 2 张', desc: '电子发票上下双拼' },
  { perPage: 4, label: '每页 4 张', desc: '2×2 票据与照片拼版' },
  { perPage: 9, label: '每页 9 张', desc: '3×3 缩略索引与证件照' },
];
