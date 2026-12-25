/**
 * 瞬贴 PinShot Desktop — 120fps High-DPI Canvas2D Annotation Engine
 *
 * Supports all 13 tools:
 *   select, rect, ellipse, arrow, line, pen, highlight, stepNumber,
 *   text (with contrast pill backdrop), FREE mosaic & blur (true pixel redaction),
 *   spotlight (4-rect non-overlapping dim-outside), and ruler (pixel dimension line).
 *
 * Pure geometric, pixel-processing, hit-testing, and Undo/Redo logic is fully
 * decoupled from DOM globals so Vitest can test every tool headlessly.
 */

import type { WatermarkConfig } from './types';

export type AnnotationToolId =
  | 'select'
  | 'rect'
  | 'ellipse'
  | 'arrow'
  | 'curvedArrow'
  | 'line'
  | 'pen'
  | 'highlight'
  | 'stepNumber'
  | 'text'
  | 'callout'
  | 'sticker'
  | 'imageOverlay'
  | 'mosaic'
  | 'blur'
  | 'redact'
  | 'spotlight'
  | 'ruler'
  | 'loupe'
  | 'eraser';

export interface Vec2 {
  x: number;
  y: number;
}

export interface BoundsRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AnnotationItem {
  id: string;
  tool: Exclude<AnnotationToolId, 'select'>;
  color: string;
  strokeWidth: number;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
  points: Vec2[];
  controlX?: number;
  controlY?: number;
  text?: string;
  imageDataUrl?: string;
  stepNumber?: number;
  fontSize?: number;
  backgroundColor?: string;
  filled?: boolean;
  shadow?: boolean;
  mosaicBlockSize?: number;
  blurRadius?: number;
}

export interface OverlayCanvasMetrics {
  canvasWidth: number;
  canvasHeight: number;
  scaleX: number;
  scaleY: number;
  dstX: number;
  dstY: number;
  dstW: number;
  dstH: number;
  exactOneToOneBlit: boolean;
}

/**
 * Computes razor-sharp HiDPI backing canvas dimensions & blit rectangle.
 * - In fullscreen capture mode, ALWAYS locks the backing canvas to exact native physical pixels
 *   (`baseWidth × baseHeight`) so fractional Windows DPI (125%/150%/175%) or OS/WebView2 scale
 *   mismatches NEVER trigger bilinear downscale/upscale blur.
 * - In centered stage modes (`re_annotate` / `window_pick`), snaps 100%-scale views to exact
 *   1:1 pixel blitting and uses high-quality resampling only when genuinely shrinking large images.
 */
export function computeOverlayCanvasMetrics(params: {
  baseWidth: number;
  baseHeight: number;
  viewportWidth: number;
  viewportHeight: number;
  devicePixelRatio: number;
  stageRect: BoundsRect;
  isFullscreenCapture: boolean;
}): OverlayCanvasMetrics {
  const vw = Math.max(1, params.viewportWidth);
  const vh = Math.max(1, params.viewportHeight);
  const bw = Math.max(1, Math.round(params.baseWidth));
  const bh = Math.max(1, Math.round(params.baseHeight));
  const safeDpr =
    Number.isFinite(params.devicePixelRatio) && params.devicePixelRatio > 0
      ? params.devicePixelRatio
      : 1;

  if (params.isFullscreenCapture) {
    return {
      canvasWidth: bw,
      canvasHeight: bh,
      scaleX: bw / vw,
      scaleY: bh / vh,
      dstX: 0,
      dstY: 0,
      dstW: bw,
      dstH: bh,
      exactOneToOneBlit: true,
    };
  }

  const canvasWidth = Math.max(1, Math.round(vw * safeDpr));
  const canvasHeight = Math.max(1, Math.round(vh * safeDpr));
  const scaleX = canvasWidth / vw;
  const scaleY = canvasHeight / vh;
  const rawW = Math.max(1, Math.round(params.stageRect.width * scaleX));
  const rawH = Math.max(1, Math.round(params.stageRect.height * scaleY));
  const isNearNative =
    Math.abs(rawW - bw) <= 2 &&
    Math.abs(rawH - bh) <= 2 &&
    bw <= canvasWidth &&
    bh <= canvasHeight;

  if (isNearNative) {
    return {
      canvasWidth,
      canvasHeight,
      scaleX,
      scaleY,
      dstX: Math.max(0, Math.round((canvasWidth - bw) / 2)),
      dstY: Math.max(0, Math.round((canvasHeight - bh) / 2)),
      dstW: bw,
      dstH: bh,
      exactOneToOneBlit: true,
    };
  }

  return {
    canvasWidth,
    canvasHeight,
    scaleX,
    scaleY,
    dstX: Math.round(params.stageRect.x * scaleX),
    dstY: Math.round(params.stageRect.y * scaleY),
    dstW: rawW,
    dstH: rawH,
    exactOneToOneBlit: rawW === bw && rawH === bh,
  };
}

export type HandleKind = 'nw' | 'ne' | 'sw' | 'se' | 'start' | 'end' | 'control';

/**
 * Resolves the quadratic Bézier control point for a curved arrow.
 * Uses the user-dragged `(controlX, controlY)` when present, otherwise derives a clean
 * perpendicular arc offset proportional to the chord length.
 */
export function getCurvedArrowControlPoint(item: AnnotationItem): Vec2 {
  if (
    typeof item.controlX === 'number' &&
    typeof item.controlY === 'number' &&
    Number.isFinite(item.controlX) &&
    Number.isFinite(item.controlY)
  ) {
    return { x: item.controlX, y: item.controlY };
  }
  const dx = item.endX - item.startX;
  const dy = item.endY - item.startY;
  const dist = Math.hypot(dx, dy);
  const midX = (item.startX + item.endX) / 2;
  const midY = (item.startY + item.endY) / 2;
  if (dist < 1) {
    return { x: midX, y: midY - 24 };
  }
  const bend = Math.min(72, Math.max(18, dist * 0.24));
  // Perpendicular vector preferring an upward/natural arc
  let nx = -dy / dist;
  let ny = dx / dist;
  if (ny > 0) {
    nx = -nx;
    ny = -ny;
  }
  return {
    x: midX + nx * bend,
    y: midY + ny * bend,
  };
}

/**
 * Resolves the pointer tail tip for a `'callout'` speech-bubble annotation.
 * Uses the user-dragged `(controlX, controlY)` when present, otherwise anchors a clean
 * downward-left tail just outside the bubble box.
 */
export function getCalloutTailPoint(item: AnnotationItem): Vec2 {
  if (
    typeof item.controlX === 'number' &&
    typeof item.controlY === 'number' &&
    Number.isFinite(item.controlX) &&
    Number.isFinite(item.controlY)
  ) {
    return { x: item.controlX, y: item.controlY };
  }
  const minX = Math.min(item.startX, item.endX);
  const maxX = Math.max(item.startX, item.endX);
  const minY = Math.min(item.startY, item.endY);
  const maxY = Math.max(item.startY, item.endY);
  const width = Math.max(2, maxX - minX);
  const height = Math.max(2, maxY - minY);
  return {
    x: minX + Math.min(28, width * 0.28),
    y: minY + height + 24,
  };
}

export const STICKER_PRESETS: readonly string[] = [
  '✅',
  '❌',
  '⚠️',
  '💡',
  '🔥',
  '⭐',
  '👍',
  '👉',
  '🎯',
  '📌',
  '🔒',
  '💬',
];

export interface AnnotationHandle {
  kind: HandleKind;
  x: number;
  y: number;
}

export interface HitTestResult {
  itemId: string;
  handle: HandleKind | null;
}

export interface RulerMetrics {
  dx: number;
  dy: number;
  distancePx: number;
  angleRad: number;
  midX: number;
  midY: number;
  label: string;
}

export const ANNOTATION_COLORS: readonly string[] = [
  '#EF4444',
  '#F97316',
  '#F59E0B',
  '#10B981',
  '#0EA5E9',
  '#2563EB',
  '#8B5CF6',
  '#111827',
  '#FFFFFF',
];

export const STROKE_WIDTH_PRESETS: readonly number[] = [2, 4, 6, 10];

export interface TextBgPreset {
  id: string;
  label: string;
  value: string;
}

export const TEXT_BG_PRESETS: readonly TextBgPreset[] = [
  { id: 'transparent', label: '透明背景（默认）', value: 'transparent' },
  { id: 'white', label: '白色背景', value: '#FFFFFF' },
  { id: 'dark', label: '深色背景', value: '#0F172A' },
  { id: 'amber', label: '浅黄高亮底', value: '#FEF3C7' },
  { id: 'rose', label: '浅红提示底', value: '#FEE2E2' },
  { id: 'sky', label: '浅蓝标注底', value: '#DBEAFE' },
];

export function normalizeTextBackgroundColor(raw?: string | null): string {
  if (typeof raw !== 'string') return 'transparent';
  const trimmed = raw.trim();
  if (!trimmed || trimmed.toLowerCase() === 'transparent' || trimmed.toLowerCase() === 'none') {
    return 'transparent';
  }
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) {
    return trimmed.toUpperCase();
  }
  return 'transparent';
}

export function computeTextFontSize(strokeWidth: number): number {
  return Math.max(15, strokeWidth * 3 + 10);
}

export function clampTextEditorPosition(
  x: number,
  y: number,
  viewportW: number,
  viewportH: number,
  editorW: number = 240,
  editorH: number = 96
): { left: number; top: number } {
  const maxLeft = Math.max(8, viewportW - editorW - 8);
  const maxTop = Math.max(8, viewportH - editorH - 8);
  return {
    left: Math.round(Math.max(8, Math.min(maxLeft, x))),
    top: Math.round(Math.max(8, Math.min(maxTop, y))),
  };
}

/**
 * Applies Shift-key geometric constraints during interactive drag creation:
 * - `rect` / `ellipse` / `mosaic` / `blur` / `spotlight`: locks exact Square / Circle (1:1).
 * - `arrow` / `line` / `ruler`: snaps direction to the nearest 45-degree increment (0/45/90/135/180 deg).
 * - All other tools or `shiftKey === false`: returns `end` untouched.
 */
export function constrainPointWithShift(
  tool: AnnotationToolId,
  start: Vec2,
  end: Vec2,
  shiftKey: boolean
): Vec2 {
  if (!shiftKey) {
    return { x: end.x, y: end.y };
  }

  const dx = end.x - start.x;
  const dy = end.y - start.y;

  if (
    tool === 'rect' ||
    tool === 'ellipse' ||
    tool === 'sticker' ||
    tool === 'imageOverlay' ||
    tool === 'mosaic' ||
    tool === 'blur' ||
    tool === 'redact' ||
    tool === 'spotlight' ||
    tool === 'loupe' ||
    tool === 'eraser'
  ) {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    const sx = dx >= 0 ? 1 : -1;
    const sy = dy >= 0 ? 1 : -1;
    return {
      x: start.x + sx * side,
      y: start.y + sy * side,
    };
  }

  if (tool === 'arrow' || tool === 'curvedArrow' || tool === 'line' || tool === 'ruler') {
    const dist = Math.hypot(dx, dy);
    if (dist < 0.001) {
      return { x: end.x, y: end.y };
    }
    const step = Math.PI / 4; // 45 degrees
    const snappedAngle = Math.round(Math.atan2(dy, dx) / step) * step;
    return {
      x: start.x + Math.cos(snappedAngle) * dist,
      y: start.y + Math.sin(snappedAngle) * dist,
    };
  }

  return { x: end.x, y: end.y };
}

export function cloneAnnotation(item: AnnotationItem): AnnotationItem {
  return {
    id: item.id,
    tool: item.tool,
    color: item.color,
    strokeWidth: item.strokeWidth,
    startX: item.startX,
    startY: item.startY,
    endX: item.endX,
    endY: item.endY,
    points: item.points.map((pt) => ({ x: pt.x, y: pt.y })),
    controlX: item.controlX,
    controlY: item.controlY,
    text: item.text,
    imageDataUrl: item.imageDataUrl,
    stepNumber: item.stepNumber,
    fontSize: item.fontSize,
    backgroundColor: item.backgroundColor,
    filled: item.filled,
    shadow: item.shadow,
    mosaicBlockSize: item.mosaicBlockSize,
    blurRadius: item.blurRadius,
  };
}

export function cloneAnnotationList(list: readonly AnnotationItem[]): AnnotationItem[] {
  return list.map(cloneAnnotation);
}

let duplicateSeq = 0;

/**
 * Creates a deep duplicate of an annotation shifted by `(offsetPx, offsetPx)` with a fresh ID.
 */
export function duplicateAnnotation(item: AnnotationItem, offsetPx: number = 18): AnnotationItem {
  duplicateSeq += 1;
  const shifted = moveAnnotation(item, offsetPx, offsetPx);
  shifted.id = `${item.id}_dup_${duplicateSeq}_${Date.now().toString(36)}`;
  return shifted;
}

/**
 * Moves the matching annotation to the topmost layer (end of array) without mutating the source list.
 */
export function bringAnnotationToFront(
  items: readonly AnnotationItem[],
  id: string
): AnnotationItem[] {
  const idx = items.findIndex((it) => it.id === id);
  if (idx < 0 || idx === items.length - 1) {
    return cloneAnnotationList(items);
  }
  const out = cloneAnnotationList(items);
  const [target] = out.splice(idx, 1);
  out.push(target);
  return out;
}

/**
 * Moves the matching annotation to the bottommost layer (index 0) without mutating the source list.
 */
export function sendAnnotationToBack(
  items: readonly AnnotationItem[],
  id: string
): AnnotationItem[] {
  const idx = items.findIndex((it) => it.id === id);
  if (idx <= 0) {
    return cloneAnnotationList(items);
  }
  const out = cloneAnnotationList(items);
  const [target] = out.splice(idx, 1);
  out.unshift(target);
  return out;
}

export type AnnotationAlignMode = 'left' | 'centerX' | 'right' | 'top' | 'centerY' | 'bottom';

/**
 * Aligns a multi-selected group of annotations relative to their combined bounding envelope.
 */
export function alignAnnotations(
  items: readonly AnnotationItem[],
  ids: readonly string[],
  mode: AnnotationAlignMode
): AnnotationItem[] {
  const idSet = new Set(ids);
  if (idSet.size < 2) {
    return cloneAnnotationList(items);
  }
  const targets = items.filter((it) => idSet.has(it.id));
  if (targets.length < 2) {
    return cloneAnnotationList(items);
  }

  let groupLeft = Infinity;
  let groupTop = Infinity;
  let groupRight = -Infinity;
  let groupBottom = -Infinity;

  const boundsById = new Map<string, BoundsRect>();
  for (const it of targets) {
    const b = getAnnotationBounds(it);
    boundsById.set(it.id, b);
    if (b.x < groupLeft) groupLeft = b.x;
    if (b.y < groupTop) groupTop = b.y;
    if (b.x + b.width > groupRight) groupRight = b.x + b.width;
    if (b.y + b.height > groupBottom) groupBottom = b.y + b.height;
  }

  const groupCenterX = (groupLeft + groupRight) / 2;
  const groupCenterY = (groupTop + groupBottom) / 2;

  return items.map((it) => {
    const b = boundsById.get(it.id);
    if (!b) {
      return cloneAnnotation(it);
    }
    let dx = 0;
    let dy = 0;
    if (mode === 'left') {
      dx = groupLeft - b.x;
    } else if (mode === 'right') {
      dx = groupRight - (b.x + b.width);
    } else if (mode === 'centerX') {
      dx = groupCenterX - (b.x + b.width / 2);
    } else if (mode === 'top') {
      dy = groupTop - b.y;
    } else if (mode === 'bottom') {
      dy = groupBottom - (b.y + b.height);
    } else if (mode === 'centerY') {
      dy = groupCenterY - (b.y + b.height / 2);
    }
    return moveAnnotation(it, dx, dy);
  });
}

/**
 * Translates every annotation whose `id` is in `ids` by `(dx, dy)` while leaving others intact.
 */
export function moveAnnotationsByIds(
  items: readonly AnnotationItem[],
  ids: readonly string[],
  dx: number,
  dy: number
): AnnotationItem[] {
  const idSet = new Set(ids);
  if (idSet.size === 0 || (dx === 0 && dy === 0)) {
    return cloneAnnotationList(items);
  }
  return items.map((it) => (idSet.has(it.id) ? moveAnnotation(it, dx, dy) : cloneAnnotation(it)));
}

/**
 * Pure Undo/Redo history stack storing immutable snapshots of AnnotationItem[].
 */
export class AnnotationHistory {
  private undoStack: AnnotationItem[][] = [];
  private redoStack: AnnotationItem[][] = [];
  private current: AnnotationItem[] = [];
  private readonly maxDepth: number;

  constructor(maxDepth: number = 80) {
    this.maxDepth = Math.max(5, maxDepth);
  }

  get items(): AnnotationItem[] {
    return cloneAnnotationList(this.current);
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  reset(initial: readonly AnnotationItem[] = []): void {
    this.undoStack = [];
    this.redoStack = [];
    this.current = cloneAnnotationList(initial);
  }

  commit(nextItems: readonly AnnotationItem[]): AnnotationItem[] {
    this.undoStack.push(cloneAnnotationList(this.current));
    if (this.undoStack.length > this.maxDepth) {
      this.undoStack.shift();
    }
    this.redoStack = [];
    this.current = cloneAnnotationList(nextItems);
    return this.items;
  }

  undo(): AnnotationItem[] | null {
    const prev = this.undoStack.pop();
    if (!prev) {
      return null;
    }
    this.redoStack.push(cloneAnnotationList(this.current));
    this.current = prev;
    return this.items;
  }

  redo(): AnnotationItem[] | null {
    const next = this.redoStack.pop();
    if (!next) {
      return null;
    }
    this.undoStack.push(cloneAnnotationList(this.current));
    this.current = next;
    return this.items;
  }
}

export function getNextStepNumber(items: readonly AnnotationItem[]): number {
  let maxStep = 0;
  for (const item of items) {
    if (item.tool === 'stepNumber' && typeof item.stepNumber === 'number') {
      if (item.stepNumber > maxStep) {
        maxStep = item.stepNumber;
      }
    }
  }
  return maxStep + 1;
}

export function computeRulerMetrics(
  startX: number,
  startY: number,
  endX: number,
  endY: number,
  dpr: number = 1
): RulerMetrics {
  const dx = endX - startX;
  const dy = endY - startY;
  const distCss = Math.hypot(dx, dy);
  const scale = dpr > 0 ? dpr : 1;
  const distancePx = Math.round(distCss * scale);
  const absDxPx = Math.round(Math.abs(dx) * scale);
  const absDyPx = Math.round(Math.abs(dy) * scale);
  const isAxisAligned = absDxPx <= 2 || absDyPx <= 2;
  const label = isAxisAligned
    ? `${distancePx} px`
    : `${distancePx} px (${absDxPx}×${absDyPx})`;

  return {
    dx,
    dy,
    distancePx,
    angleRad: Math.atan2(dy, dx),
    midX: (startX + endX) / 2,
    midY: (startY + endY) / 2,
    label,
  };
}

/**
 * Partitions a canvas of size (canvasWidth x canvasHeight) into up to 4 exact
 * non-overlapping rectangles around a highlighted spotlight region.
 * Exact area conservation: sum(maskRects) + clampedSpotlightArea === canvasWidth * canvasHeight.
 */
export function computeSpotlightMaskRects(
  canvasWidth: number,
  canvasHeight: number,
  spotlight: BoundsRect
): BoundsRect[] {
  const cw = Math.max(0, Math.round(canvasWidth));
  const ch = Math.max(0, Math.round(canvasHeight));
  if (cw === 0 || ch === 0) {
    return [];
  }

  const sx1 = Math.max(0, Math.min(cw, Math.round(spotlight.x)));
  const sy1 = Math.max(0, Math.min(ch, Math.round(spotlight.y)));
  const sx2 = Math.max(sx1, Math.min(cw, Math.round(spotlight.x + spotlight.width)));
  const sy2 = Math.max(sy1, Math.min(ch, Math.round(spotlight.y + spotlight.height)));
  const sw = sx2 - sx1;
  const sh = sy2 - sy1;

  if (sw === 0 || sh === 0) {
    return [{ x: 0, y: 0, width: cw, height: ch }];
  }

  const rects: BoundsRect[] = [];
  // Top strip
  if (sy1 > 0) {
    rects.push({ x: 0, y: 0, width: cw, height: sy1 });
  }
  // Bottom strip
  if (sy2 < ch) {
    rects.push({ x: 0, y: sy2, width: cw, height: ch - sy2 });
  }
  // Left strip between sy1..sy2
  if (sx1 > 0) {
    rects.push({ x: 0, y: sy1, width: sx1, height: sh });
  }
  // Right strip between sy1..sy2
  if (sx2 < cw) {
    rects.push({ x: sx2, y: sy1, width: cw - sx2, height: sh });
  }
  return rects;
}

/**
 * True pixel-level NxN block averaging mosaic redaction in place on an RGBA buffer.
 */
export function applyMosaicToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  region: BoundsRect,
  blockSize: number = 12
): void {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) {
    return;
  }
  const bs = Math.max(2, Math.min(64, Math.round(blockSize)));
  const x0 = Math.max(0, Math.min(width, Math.floor(region.x)));
  const y0 = Math.max(0, Math.min(height, Math.floor(region.y)));
  const x1 = Math.max(x0, Math.min(width, Math.ceil(region.x + region.width)));
  const y1 = Math.max(y0, Math.min(height, Math.ceil(region.y + region.height)));

  if (x1 <= x0 || y1 <= y0) {
    return;
  }

  for (let by = y0; by < y1; by += bs) {
    const byEnd = Math.min(y1, by + bs);
    for (let bx = x0; bx < x1; bx += bs) {
      const bxEnd = Math.min(x1, bx + bs);
      let sumR = 0;
      let sumG = 0;
      let sumB = 0;
      let sumA = 0;
      let count = 0;

      for (let py = by; py < byEnd; py++) {
        let rowOff = (py * width + bx) * 4;
        for (let px = bx; px < bxEnd; px++) {
          sumR += rgba[rowOff];
          sumG += rgba[rowOff + 1];
          sumB += rgba[rowOff + 2];
          sumA += rgba[rowOff + 3];
          rowOff += 4;
          count++;
        }
      }

      if (count === 0) {
        continue;
      }

      const avgR = Math.round(sumR / count);
      const avgG = Math.round(sumG / count);
      const avgB = Math.round(sumB / count);
      const avgA = Math.round(sumA / count);

      for (let py = by; py < byEnd; py++) {
        let rowOff = (py * width + bx) * 4;
        for (let px = bx; px < bxEnd; px++) {
          rgba[rowOff] = avgR;
          rgba[rowOff + 1] = avgG;
          rgba[rowOff + 2] = avgB;
          rgba[rowOff + 3] = avgA;
          rowOff += 4;
        }
      }
    }
  }
}

/**
 * True pixel-level 3-pass separable box blur redaction (Gaussian approximation)
 * in place on an RGBA buffer within the specified region.
 */
export function applyBoxBlurToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  region: BoundsRect,
  radius: number = 8,
  passes: number = 3
): void {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) {
    return;
  }
  const x0 = Math.max(0, Math.min(width, Math.floor(region.x)));
  const y0 = Math.max(0, Math.min(height, Math.floor(region.y)));
  const x1 = Math.max(x0, Math.min(width, Math.ceil(region.x + region.width)));
  const y1 = Math.max(y0, Math.min(height, Math.ceil(region.y + region.height)));
  const rw = x1 - x0;
  const rh = y1 - y0;
  if (rw <= 1 || rh <= 1) {
    return;
  }

  const r = Math.max(1, Math.min(32, Math.round(radius)));
  const numPasses = Math.max(1, Math.min(4, Math.round(passes)));

  // Extract region copy into compact buffer for cache-friendly O(rw*rh) sliding sums.
  const src = new Uint8ClampedArray(rw * rh * 4);
  const tmp = new Uint8ClampedArray(rw * rh * 4);

  for (let row = 0; row < rh; row++) {
    const srcStart = ((y0 + row) * width + x0) * 4;
    src.set(rgba.subarray(srcStart, srcStart + rw * 4), row * rw * 4);
  }

  const windowSize = r * 2 + 1;

  for (let pass = 0; pass < numPasses; pass++) {
    // Horizontal pass: src -> tmp
    for (let y = 0; y < rh; y++) {
      const rowBase = y * rw * 4;
      let sumR = 0;
      let sumG = 0;
      let sumB = 0;
      let sumA = 0;

      for (let k = -r; k <= r; k++) {
        const cx = Math.max(0, Math.min(rw - 1, k));
        const off = rowBase + cx * 4;
        sumR += src[off];
        sumG += src[off + 1];
        sumB += src[off + 2];
        sumA += src[off + 3];
      }

      for (let x = 0; x < rw; x++) {
        const outOff = rowBase + x * 4;
        tmp[outOff] = Math.round(sumR / windowSize);
        tmp[outOff + 1] = Math.round(sumG / windowSize);
        tmp[outOff + 2] = Math.round(sumB / windowSize);
        tmp[outOff + 3] = Math.round(sumA / windowSize);

        const removeX = Math.max(0, Math.min(rw - 1, x - r));
        const addX = Math.max(0, Math.min(rw - 1, x + r + 1));
        const remOff = rowBase + removeX * 4;
        const addOff = rowBase + addX * 4;

        sumR += src[addOff] - src[remOff];
        sumG += src[addOff + 1] - src[remOff + 1];
        sumB += src[addOff + 2] - src[remOff + 2];
        sumA += src[addOff + 3] - src[remOff + 3];
      }
    }

    // Vertical pass: tmp -> src
    for (let x = 0; x < rw; x++) {
      let sumR = 0;
      let sumG = 0;
      let sumB = 0;
      let sumA = 0;

      for (let k = -r; k <= r; k++) {
        const cy = Math.max(0, Math.min(rh - 1, k));
        const off = (cy * rw + x) * 4;
        sumR += tmp[off];
        sumG += tmp[off + 1];
        sumB += tmp[off + 2];
        sumA += tmp[off + 3];
      }

      for (let y = 0; y < rh; y++) {
        const outOff = (y * rw + x) * 4;
        src[outOff] = Math.round(sumR / windowSize);
        src[outOff + 1] = Math.round(sumG / windowSize);
        src[outOff + 2] = Math.round(sumB / windowSize);
        src[outOff + 3] = Math.round(sumA / windowSize);

        const removeY = Math.max(0, Math.min(rh - 1, y - r));
        const addY = Math.max(0, Math.min(rh - 1, y + r + 1));
        const remOff = (removeY * rw + x) * 4;
        const addOff = (addY * rw + x) * 4;

        sumR += tmp[addOff] - tmp[remOff];
        sumG += tmp[addOff + 1] - tmp[remOff + 1];
        sumB += tmp[addOff + 2] - tmp[remOff + 2];
        sumA += tmp[addOff + 3] - tmp[remOff + 3];
      }
    }
  }

  // Write blurred region back to rgba
  for (let row = 0; row < rh; row++) {
    const dstStart = ((y0 + row) * width + x0) * 4;
    rgba.set(src.subarray(row * rw * 4, (row + 1) * rw * 4), dstStart);
  }
}

/**
 * Smart perimeter-color background wipe for in-place text erasure:
 * samples the outer ring pixels of `region`, picks the median RGB (resistant to stray glyph strokes),
 * and fills the interior cleanly so the user can type replacement text right over it.
 */
export function applySmartEraseToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  region: BoundsRect
): [number, number, number] {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) {
    return [255, 255, 255];
  }
  const x0 = Math.max(0, Math.min(width, Math.floor(region.x)));
  const y0 = Math.max(0, Math.min(height, Math.floor(region.y)));
  const x1 = Math.max(x0, Math.min(width, Math.ceil(region.x + region.width)));
  const y1 = Math.max(y0, Math.min(height, Math.ceil(region.y + region.height)));
  if (x1 <= x0 || y1 <= y0) {
    return [255, 255, 255];
  }

  const rs: number[] = [];
  const gs: number[] = [];
  const bs: number[] = [];
  const pushPx = (px: number, py: number): void => {
    const cx = Math.max(0, Math.min(width - 1, px));
    const cy = Math.max(0, Math.min(height - 1, py));
    const off = (cy * width + cx) * 4;
    rs.push(rgba[off]);
    gs.push(rgba[off + 1]);
    bs.push(rgba[off + 2]);
  };

  const stepX = Math.max(1, Math.floor((x1 - x0) / 32));
  const stepY = Math.max(1, Math.floor((y1 - y0) / 32));
  const topY = y0 > 0 ? y0 - 1 : y0;
  const botY = y1 < height ? y1 : y1 - 1;
  const leftX = x0 > 0 ? x0 - 1 : x0;
  const rightX = x1 < width ? x1 : x1 - 1;

  for (let x = x0; x < x1; x += stepX) {
    pushPx(x, topY);
    pushPx(x, botY);
  }
  for (let y = y0; y < y1; y += stepY) {
    pushPx(leftX, y);
    pushPx(rightX, y);
  }

  rs.sort((a, b) => a - b);
  gs.sort((a, b) => a - b);
  bs.sort((a, b) => a - b);
  const mid = Math.floor(rs.length / 2);
  const fillR = rs.length > 0 ? rs[mid] : 255;
  const fillG = gs.length > 0 ? gs[mid] : 255;
  const fillB = bs.length > 0 ? bs[mid] : 255;

  // Directional boundary-interpolated + harmonic diffusion inpainting (Magic Eraser / Watermark Remover):
  // Smoothly reconstructs sky/wall/gradient/textured backdrops from all 4 outer perimeter borders.
  const rw = x1 - x0;
  const rh = y1 - y0;
  const hasTop = y0 > 0;
  const hasBot = y1 < height;
  const hasLeft = x0 > 0;
  const hasRight = x1 < width;

  if (rw <= 2 && rh <= 2) {
    for (let y = y0; y < y1; y++) {
      let off = (y * width + x0) * 4;
      for (let x = x0; x < x1; x++) {
        rgba[off] = fillR;
        rgba[off + 1] = fillG;
        rgba[off + 2] = fillB;
        rgba[off + 3] = 255;
        off += 4;
      }
    }
    return [fillR, fillG, fillB];
  }

  // Pass 1: Distance-weighted 4-edge boundary interpolation (exact on solid backgrounds too!)
  const buf = new Float32Array(rw * rh * 3);
  for (let ly = 0; ly < rh; ly++) {
    const py = y0 + ly;
    const dTop = ly + 1;
    const dBot = rh - ly;
    const wTop = hasTop ? 1 / (dTop * dTop) : 0;
    const wBot = hasBot ? 1 / (dBot * dBot) : 0;
    const leftOff = (py * width + leftX) * 4;
    const rightOff = (py * width + rightX) * 4;

    for (let lx = 0; lx < rw; lx++) {
      const px = x0 + lx;
      const dLeft = lx + 1;
      const dRight = rw - lx;
      const wLeft = hasLeft ? 1 / (dLeft * dLeft) : 0;
      const wRight = hasRight ? 1 / (dRight * dRight) : 0;
      const wSum = wTop + wBot + wLeft + wRight;
      const bIdx = (ly * rw + lx) * 3;
      if (wSum <= 0) {
        buf[bIdx] = fillR;
        buf[bIdx + 1] = fillG;
        buf[bIdx + 2] = fillB;
      } else {
        const topOff = (topY * width + px) * 4;
        const botOff = (botY * width + px) * 4;
        buf[bIdx] =
          (rgba[topOff] * wTop +
            rgba[botOff] * wBot +
            rgba[leftOff] * wLeft +
            rgba[rightOff] * wRight) /
          wSum;
        buf[bIdx + 1] =
          (rgba[topOff + 1] * wTop +
            rgba[botOff + 1] * wBot +
            rgba[leftOff + 1] * wLeft +
            rgba[rightOff + 1] * wRight) /
          wSum;
        buf[bIdx + 2] =
          (rgba[topOff + 2] * wTop +
            rgba[botOff + 2] * wBot +
            rgba[leftOff + 2] * wLeft +
            rgba[rightOff + 2] * wRight) /
          wSum;
      }
    }
  }

  // Pass 2: 4-iteration harmonic Jacobi smoothing for seamless interior blending
  if (rw >= 3 && rh >= 3 && rw * rh <= 260_000) {
    const tmp = new Float32Array(buf.length);
    for (let iter = 0; iter < 4; iter++) {
      tmp.set(buf);
      for (let ly = 1; ly < rh - 1; ly++) {
        for (let lx = 1; lx < rw - 1; lx++) {
          const i = (ly * rw + lx) * 3;
          const up = ((ly - 1) * rw + lx) * 3;
          const dn = ((ly + 1) * rw + lx) * 3;
          const lt = (ly * rw + lx - 1) * 3;
          const rt = (ly * rw + lx + 1) * 3;
          buf[i] = (tmp[up] + tmp[dn] + tmp[lt] + tmp[rt]) * 0.25;
          buf[i + 1] = (tmp[up + 1] + tmp[dn + 1] + tmp[lt + 1] + tmp[rt + 1]) * 0.25;
          buf[i + 2] = (tmp[up + 2] + tmp[dn + 2] + tmp[lt + 2] + tmp[rt + 2]) * 0.25;
        }
      }
    }
  }

  for (let ly = 0; ly < rh; ly++) {
    let off = ((y0 + ly) * width + x0) * 4;
    for (let lx = 0; lx < rw; lx++) {
      const bIdx = (ly * rw + lx) * 3;
      rgba[off] = Math.max(0, Math.min(255, Math.round(buf[bIdx])));
      rgba[off + 1] = Math.max(0, Math.min(255, Math.round(buf[bIdx + 1])));
      rgba[off + 2] = Math.max(0, Math.min(255, Math.round(buf[bIdx + 2])));
      rgba[off + 3] = 255;
      off += 4;
    }
  }
  return [fillR, fillG, fillB];
}

/**
 * Renders a circular zoom-in magnifier lens in place on an RGBA patch (default 2.0x magnification).
 */
export function applyMagnifierLoupeToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  zoomFactor: number = 2.0
): void {
  if (width <= 2 || height <= 2 || rgba.length < width * height * 4) {
    return;
  }
  const zoom = Math.max(1.25, Math.min(4.0, zoomFactor));
  const src = new Uint8ClampedArray(rgba);
  const cx = width * 0.5;
  const cy = height * 0.5;
  const rx = Math.max(1, width * 0.5);
  const ry = Math.max(1, height * 0.5);

  for (let y = 0; y < height; y++) {
    const dy = (y + 0.5 - cy) / ry;
    for (let x = 0; x < width; x++) {
      const dx = (x + 0.5 - cx) / rx;
      if (dx * dx + dy * dy > 1.0) continue;

      const sx = cx + (x + 0.5 - cx) / zoom - 0.5;
      const sy = cy + (y + 0.5 - cy) / zoom - 0.5;
      const x0 = Math.max(0, Math.min(width - 1, Math.floor(sx)));
      const y0 = Math.max(0, Math.min(height - 1, Math.floor(sy)));
      const x1 = Math.min(width - 1, x0 + 1);
      const y1 = Math.min(height - 1, y0 + 1);
      const fx = Math.max(0, Math.min(1, sx - x0));
      const fy = Math.max(0, Math.min(1, sy - y0));

      const i00 = (y0 * width + x0) * 4;
      const i10 = (y0 * width + x1) * 4;
      const i01 = (y1 * width + x0) * 4;
      const i11 = (y1 * width + x1) * 4;
      const out = (y * width + x) * 4;

      for (let c = 0; c < 4; c++) {
        const top = src[i00 + c] * (1 - fx) + src[i10 + c] * fx;
        const bot = src[i01 + c] * (1 - fx) + src[i11 + c] * fx;
        rgba[out + c] = Math.round(top * (1 - fy) + bot * fy);
      }
    }
  }
}

export function getAnnotationBounds(item: AnnotationItem): BoundsRect {
  if (item.tool === 'pen' || item.tool === 'highlight') {
    if (item.points.length === 0) {
      return { x: item.startX, y: item.startY, width: 1, height: 1 };
    }
    let minX = item.points[0].x;
    let minY = item.points[0].y;
    let maxX = minX;
    let maxY = minY;
    for (let i = 1; i < item.points.length; i++) {
      const p = item.points[i];
      if (p.x < minX) minX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.x > maxX) maxX = p.x;
      if (p.y > maxY) maxY = p.y;
    }
    const pad = item.tool === 'highlight' ? Math.max(8, item.strokeWidth * 2) : Math.max(4, item.strokeWidth);
    return {
      x: minX - pad,
      y: minY - pad,
      width: Math.max(8, maxX - minX + pad * 2),
      height: Math.max(8, maxY - minY + pad * 2),
    };
  }

  if (item.tool === 'stepNumber') {
    const r = Math.max(13, item.strokeWidth * 2.4 + 10);
    return { x: item.startX - r, y: item.startY - r, width: r * 2, height: r * 2 };
  }

  if (item.tool === 'text') {
    const fontSize = item.fontSize ?? computeTextFontSize(item.strokeWidth);
    const content = item.text ?? '';
    const lines = content.length > 0 ? content.split('\n') : [' '];
    let maxChars = 1;
    for (const ln of lines) {
      // CJK characters are roughly 1.0em wide, ASCII ~0.6em
      let est = 0;
      for (const ch of ln) {
        est += ch.charCodeAt(0) > 127 ? 1.0 : 0.62;
      }
      if (est > maxChars) maxChars = est;
    }
    const padX = 10;
    const padY = 6;
    const w = Math.max(40, Math.ceil(maxChars * fontSize) + padX * 2);
    const h = Math.max(fontSize + padY * 2, Math.ceil(lines.length * fontSize * 1.35) + padY * 2);
    return { x: item.startX - padX, y: item.startY - padY, width: w, height: h };
  }

  if (item.tool === 'curvedArrow') {
    const cp = getCurvedArrowControlPoint(item);
    let minX = Math.min(item.startX, item.endX);
    let minY = Math.min(item.startY, item.endY);
    let maxX = Math.max(item.startX, item.endX);
    let maxY = Math.max(item.startY, item.endY);
    const steps = 12;
    for (let i = 1; i < steps; i++) {
      const t = i / steps;
      const mt = 1 - t;
      const qx = mt * mt * item.startX + 2 * mt * t * cp.x + t * t * item.endX;
      const qy = mt * mt * item.startY + 2 * mt * t * cp.y + t * t * item.endY;
      if (qx < minX) minX = qx;
      if (qy < minY) minY = qy;
      if (qx > maxX) maxX = qx;
      if (qy > maxY) maxY = qy;
    }
    const pad = Math.max(6, item.strokeWidth * 1.5);
    return {
      x: minX - pad,
      y: minY - pad,
      width: Math.max(8, maxX - minX + pad * 2),
      height: Math.max(8, maxY - minY + pad * 2),
    };
  }

  const minX = Math.min(item.startX, item.endX);
  const minY = Math.min(item.startY, item.endY);
  const maxX = Math.max(item.startX, item.endX);
  const maxY = Math.max(item.startY, item.endY);
  return {
    x: minX,
    y: minY,
    width: Math.max(2, maxX - minX),
    height: Math.max(2, maxY - minY),
  };
}

export function getAnnotationHandles(item: AnnotationItem): AnnotationHandle[] {
  if (item.tool === 'curvedArrow') {
    const cp = getCurvedArrowControlPoint(item);
    return [
      { kind: 'start', x: item.startX, y: item.startY },
      { kind: 'control', x: cp.x, y: cp.y },
      { kind: 'end', x: item.endX, y: item.endY },
    ];
  }

  if (item.tool === 'callout') {
    const b = getAnnotationBounds(item);
    const tail = getCalloutTailPoint(item);
    return [
      { kind: 'nw', x: b.x, y: b.y },
      { kind: 'ne', x: b.x + b.width, y: b.y },
      { kind: 'sw', x: b.x, y: b.y + b.height },
      { kind: 'se', x: b.x + b.width, y: b.y + b.height },
      { kind: 'control', x: tail.x, y: tail.y },
    ];
  }

  if (item.tool === 'arrow' || item.tool === 'line' || item.tool === 'ruler') {
    return [
      { kind: 'start', x: item.startX, y: item.startY },
      { kind: 'end', x: item.endX, y: item.endY },
    ];
  }

  if (
    item.tool === 'rect' ||
    item.tool === 'ellipse' ||
    item.tool === 'sticker' ||
    item.tool === 'imageOverlay' ||
    item.tool === 'mosaic' ||
    item.tool === 'blur' ||
    item.tool === 'redact' ||
    item.tool === 'spotlight' ||
    item.tool === 'loupe' ||
    item.tool === 'eraser'
  ) {
    const b = getAnnotationBounds(item);
    return [
      { kind: 'nw', x: b.x, y: b.y },
      { kind: 'ne', x: b.x + b.width, y: b.y },
      { kind: 'sw', x: b.x, y: b.y + b.height },
      { kind: 'se', x: b.x + b.width, y: b.y + b.height },
    ];
  }

  return [];
}

function distToSegment(px: number, py: number, x1: number, y1: number, x2: number, y2: number): number {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= 0.0001) {
    return Math.hypot(px - x1, py - y1);
  }
  const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / lenSq));
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

export function hitTestAnnotation(
  items: readonly AnnotationItem[],
  px: number,
  py: number,
  selectedId: string | null = null,
  tolerance: number = 8
): HitTestResult | null {
  // Check resize handles of the currently selected annotation first
  if (selectedId) {
    const selected = items.find((i) => i.id === selectedId);
    if (selected) {
      for (const h of getAnnotationHandles(selected)) {
        if (Math.hypot(px - h.x, py - h.y) <= tolerance + 2) {
          return { itemId: selected.id, handle: h.kind };
        }
      }
    }
  }

  // Hit test topmost to bottommost
  for (let i = items.length - 1; i >= 0; i--) {
    const item = items[i];
    const tol = Math.max(tolerance, item.strokeWidth + 4);

    if (item.tool === 'curvedArrow') {
      const cp = getCurvedArrowControlPoint(item);
      const segs = 16;
      let prevX = item.startX;
      let prevY = item.startY;
      for (let s = 1; s <= segs; s++) {
        const t = s / segs;
        const mt = 1 - t;
        const nx = mt * mt * item.startX + 2 * mt * t * cp.x + t * t * item.endX;
        const ny = mt * mt * item.startY + 2 * mt * t * cp.y + t * t * item.endY;
        if (distToSegment(px, py, prevX, prevY, nx, ny) <= tol) {
          return { itemId: item.id, handle: null };
        }
        prevX = nx;
        prevY = ny;
      }
      continue;
    }

    if (item.tool === 'arrow' || item.tool === 'line' || item.tool === 'ruler') {
      if (distToSegment(px, py, item.startX, item.startY, item.endX, item.endY) <= tol) {
        return { itemId: item.id, handle: null };
      }
      continue;
    }

    if (item.tool === 'pen' || item.tool === 'highlight') {
      const pts = item.points;
      const strokeTol = item.tool === 'highlight' ? Math.max(tol, item.strokeWidth * 2.2) : tol;
      if (pts.length === 1) {
        if (Math.hypot(px - pts[0].x, py - pts[0].y) <= strokeTol) {
          return { itemId: item.id, handle: null };
        }
      }
      for (let k = 0; k < pts.length - 1; k++) {
        if (distToSegment(px, py, pts[k].x, pts[k].y, pts[k + 1].x, pts[k + 1].y) <= strokeTol) {
          return { itemId: item.id, handle: null };
        }
      }
      continue;
    }

    if (item.tool === 'stepNumber') {
      const r = Math.max(13, item.strokeWidth * 2.4 + 10);
      if (Math.hypot(px - item.startX, py - item.startY) <= r + 4) {
        return { itemId: item.id, handle: null };
      }
      continue;
    }

    const b = getAnnotationBounds(item);
    if (item.tool === 'rect') {
      const insideOuter =
        px >= b.x - tol && px <= b.x + b.width + tol && py >= b.y - tol && py <= b.y + b.height + tol;
      if (item.filled && insideOuter) {
        return { itemId: item.id, handle: null };
      }
      const insideInner =
        b.width > tol * 2 &&
        b.height > tol * 2 &&
        px > b.x + tol &&
        px < b.x + b.width - tol &&
        py > b.y + tol &&
        py < b.y + b.height - tol;
      if (insideOuter && !insideInner) {
        return { itemId: item.id, handle: null };
      }
      continue;
    }

    if (item.tool === 'ellipse') {
      const rx = Math.max(1, b.width / 2);
      const ry = Math.max(1, b.height / 2);
      const cx = b.x + rx;
      const cy = b.y + ry;
      const norm = Math.hypot((px - cx) / rx, (py - cy) / ry);
      const edgeBand = tol / Math.min(rx, ry);
      if (item.filled ? norm <= 1 + Math.max(0.18, edgeBand) : Math.abs(norm - 1) <= Math.max(0.18, edgeBand)) {
        return { itemId: item.id, handle: null };
      }
      continue;
    }

    if (item.tool === 'callout') {
      if (px >= b.x - 4 && px <= b.x + b.width + 4 && py >= b.y - 4 && py <= b.y + b.height + 4) {
        return { itemId: item.id, handle: null };
      }
      const tail = getCalloutTailPoint(item);
      const cx = b.x + b.width / 2;
      const cy = b.y + b.height / 2;
      if (distToSegment(px, py, cx, cy, tail.x, tail.y) <= tol + 4) {
        return { itemId: item.id, handle: null };
      }
      continue;
    }

    // Filled areas: text, sticker, imageOverlay, mosaic, blur, redact, loupe, eraser, spotlight
    if (px >= b.x - 4 && px <= b.x + b.width + 4 && py >= b.y - 4 && py <= b.y + b.height + 4) {
      return { itemId: item.id, handle: null };
    }
  }

  return null;
}

export function moveAnnotation(item: AnnotationItem, dx: number, dy: number): AnnotationItem {
  const next = cloneAnnotation(item);
  next.startX += dx;
  next.startY += dy;
  next.endX += dx;
  next.endY += dy;
  if (typeof next.controlX === 'number' && Number.isFinite(next.controlX)) {
    next.controlX += dx;
  }
  if (typeof next.controlY === 'number' && Number.isFinite(next.controlY)) {
    next.controlY += dy;
  }
  for (const pt of next.points) {
    pt.x += dx;
    pt.y += dy;
  }
  return next;
}

export function resizeAnnotationHandle(
  item: AnnotationItem,
  handle: HandleKind,
  newX: number,
  newY: number
): AnnotationItem {
  const next = cloneAnnotation(item);
  if (handle === 'start') {
    next.startX = newX;
    next.startY = newY;
    return next;
  }
  if (handle === 'end') {
    next.endX = newX;
    next.endY = newY;
    return next;
  }
  if (handle === 'control') {
    next.controlX = newX;
    next.controlY = newY;
    return next;
  }

  const b = getAnnotationBounds(next);
  let left = b.x;
  let top = b.y;
  let right = b.x + b.width;
  let bottom = b.y + b.height;

  if (handle === 'nw') {
    left = newX;
    top = newY;
  } else if (handle === 'ne') {
    right = newX;
    top = newY;
  } else if (handle === 'sw') {
    left = newX;
    bottom = newY;
  } else if (handle === 'se') {
    right = newX;
    bottom = newY;
  }

  next.startX = Math.min(left, right);
  next.startY = Math.min(top, bottom);
  next.endX = Math.max(left, right);
  next.endY = Math.max(top, bottom);
  return next;
}

export function isLightHexColor(hex: string): boolean {
  const clean = hex.replace('#', '');
  if (clean.length !== 6) return false;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return lum > 0.62;
}

function hexToRgba(hex: string, alpha: number): string {
  const clean = hex.replace('#', '');
  if (clean.length !== 6) return `rgba(255, 255, 255, ${alpha})`;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const radius = Math.max(0, Math.min(r, Math.min(w, h) / 2));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
  ctx.lineTo(x + radius, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
  ctx.lineTo(x, y + radius);
  ctx.quadraticCurveTo(x, y, x + radius, y);
  ctx.closePath();
}

function drawCalloutBubblePath(
  ctx: CanvasRenderingContext2D,
  b: BoundsRect,
  tail: Vec2
): void {
  const { x, y, width: w, height: h } = b;
  const r = Math.max(2, Math.min(12, Math.min(w, h) / 4));
  const tailInside =
    tail.x >= x + 2 && tail.x <= x + w - 2 && tail.y >= y + 2 && tail.y <= y + h - 2;
  if (tailInside) {
    drawRoundedRectPath(ctx, x, y, w, h, r);
    return;
  }

  const cx = x + w / 2;
  const cy = y + h / 2;
  const dx = tail.x - cx;
  const dy = tail.y - cy;
  const normX = Math.abs(dx) / Math.max(1, w / 2);
  const normY = Math.abs(dy) / Math.max(1, h / 2);
  const side: 'top' | 'right' | 'bottom' | 'left' =
    normY >= normX ? (dy >= 0 ? 'bottom' : 'top') : dx >= 0 ? 'right' : 'left';

  const halfBase = Math.max(4, Math.min(11, Math.min(w, h) * 0.2));
  const minSpanX = x + r + halfBase;
  const maxSpanX = x + w - r - halfBase;
  const minSpanY = y + r + halfBase;
  const maxSpanY = y + h - r - halfBase;

  ctx.beginPath();
  ctx.moveTo(x + r, y);

  // Top edge (left -> right)
  if (side === 'top' && maxSpanX >= minSpanX) {
    const ax = Math.max(minSpanX, Math.min(maxSpanX, tail.x));
    ctx.lineTo(ax - halfBase, y);
    ctx.lineTo(tail.x, tail.y);
    ctx.lineTo(ax + halfBase, y);
  }
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);

  // Right edge (top -> bottom)
  if (side === 'right' && maxSpanY >= minSpanY) {
    const ay = Math.max(minSpanY, Math.min(maxSpanY, tail.y));
    ctx.lineTo(x + w, ay - halfBase);
    ctx.lineTo(tail.x, tail.y);
    ctx.lineTo(x + w, ay + halfBase);
  }
  ctx.lineTo(x + w, y + h - r);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);

  // Bottom edge (right -> left)
  if (side === 'bottom' && maxSpanX >= minSpanX) {
    const ax = Math.max(minSpanX, Math.min(maxSpanX, tail.x));
    ctx.lineTo(ax + halfBase, y + h);
    ctx.lineTo(tail.x, tail.y);
    ctx.lineTo(ax - halfBase, y + h);
  }
  ctx.lineTo(x + r, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r);

  // Left edge (bottom -> top)
  if (side === 'left' && maxSpanY >= minSpanY) {
    const ay = Math.max(minSpanY, Math.min(maxSpanY, tail.y));
    ctx.lineTo(x, ay + halfBase);
    ctx.lineTo(tail.x, tail.y);
    ctx.lineTo(x, ay - halfBase);
  }
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function wrapCalloutLines(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number
): string[] {
  const rawLines = text.split('\n');
  if (maxWidth <= 20 || typeof ctx.measureText !== 'function') {
    return rawLines;
  }
  const wrapped: string[] = [];
  for (const raw of rawLines) {
    if (!raw) {
      wrapped.push('');
      continue;
    }
    let current = '';
    for (const ch of raw) {
      const candidate = current + ch;
      if (current.length > 0 && ctx.measureText(candidate).width > maxWidth) {
        wrapped.push(current);
        current = ch;
      } else {
        current = candidate;
      }
    }
    if (current.length > 0) {
      wrapped.push(current);
    }
  }
  return wrapped;
}

const overlayImageCache = new Map<string, HTMLImageElement>();

/**
 * Retrieves or starts loading a cached HTMLImageElement for an `'imageOverlay'` annotation.
 * Returns `null` in headless test environments where `Image` is unavailable.
 */
export function getCachedOverlayImage(
  dataUrl: string | undefined,
  onReady?: () => void
): HTMLImageElement | null {
  if (!dataUrl || typeof Image === 'undefined') {
    return null;
  }
  const existing = overlayImageCache.get(dataUrl);
  if (existing) {
    return existing;
  }
  if (overlayImageCache.size >= 32) {
    const oldestKey = overlayImageCache.keys().next().value;
    if (oldestKey !== undefined) {
      overlayImageCache.delete(oldestKey);
    }
  }
  const img = new Image();
  if (onReady) {
    img.onload = () => onReady();
  }
  img.src = dataUrl;
  overlayImageCache.set(dataUrl, img);
  return img;
}

/**
 * Renders all annotations onto a 2D canvas context (either live overlay canvas or
 * offscreen export canvas). Pixel-level mosaic & blur are computed directly on
 * the underlying bitmap pixels first so vector shapes remain razor sharp on top!
 */
export function renderAnnotationsToContext(
  ctx: CanvasRenderingContext2D,
  items: readonly AnnotationItem[],
  canvasCssWidth: number,
  canvasCssHeight: number,
  dpr: number = 1,
  selectedId: string | null = null,
  showSelectionChrome: boolean = false,
  dprY?: number,
  pixelPatchCache?: Map<string, ImageData>,
  selectedIds?: readonly string[]
): void {
  const scaleX = dpr > 0 ? dpr : 1;
  const scaleY = dprY && dprY > 0 ? dprY : scaleX;
  const scale = (scaleX + scaleY) / 2;
  const pixelW = Math.max(1, Math.round(canvasCssWidth * scaleX));
  const pixelH = Math.max(1, Math.round(canvasCssHeight * scaleY));

  // Pass 1: Pixel-level tools (Smart Eraser, Mosaic, Blur, and 2x Circular Loupe) operate strictly
  // on each item's clamped local bounding box (avoids 33 MB full-screen 4K getImageData GPU stalls!)
  // When `pixelPatchCache` is supplied, committed pixel patches are reused across redraws so dragging
  // unrelated shapes/selection never triggers repeated GPU readbacks or 3-pass blur reallocations.
  const pixelItems = items.filter(
    (it) =>
      it.tool === 'eraser' || it.tool === 'mosaic' || it.tool === 'blur' || it.tool === 'loupe'
  );
  if (pixelItems.length > 0) {
    try {
      let prevChainSig = `${pixelW}x${pixelH}`;
      for (const item of pixelItems) {
        const b = getAnnotationBounds(item);
        const padPx = item.tool === 'eraser' ? Math.max(2, Math.round(2 * scale)) : 0;
        const x0 = Math.max(0, Math.min(pixelW, Math.floor(b.x * scaleX) - padPx));
        const y0 = Math.max(0, Math.min(pixelH, Math.floor(b.y * scaleY) - padPx));
        const x1 = Math.max(x0, Math.min(pixelW, Math.ceil((b.x + b.width) * scaleX) + padPx));
        const y1 = Math.max(y0, Math.min(pixelH, Math.ceil((b.y + b.height) * scaleY) + padPx));
        const rw = x1 - x0;
        const rh = y1 - y0;
        if (rw <= 1 || rh <= 1) {
          continue;
        }
        const paramSig =
          item.tool === 'mosaic'
            ? Math.round((item.mosaicBlockSize ?? Math.max(8, item.strokeWidth * 2.5)) * scale)
            : item.tool === 'blur'
              ? Math.round((item.blurRadius ?? Math.max(6, item.strokeWidth * 2)) * scale)
              : 0;
        const itemSig = `${item.id}:${item.tool}:${x0},${y0},${rw},${rh}:${paramSig}`;
        const cacheKey = `${prevChainSig}|${itemSig}`;
        prevChainSig = cacheKey;

        const cachedPatch = pixelPatchCache?.get(cacheKey);
        if (cachedPatch && cachedPatch.width === rw && cachedPatch.height === rh) {
          ctx.putImageData(cachedPatch, x0, y0);
          continue;
        }

        const patch = ctx.getImageData(x0, y0, rw, rh);
        if (item.tool === 'eraser') {
          const innerX = Math.max(0, Math.floor(b.x * scaleX) - x0);
          const innerY = Math.max(0, Math.floor(b.y * scaleY) - y0);
          const innerW = Math.max(1, Math.min(rw - innerX, Math.ceil(b.width * scaleX)));
          const innerH = Math.max(1, Math.min(rh - innerY, Math.ceil(b.height * scaleY)));
          applySmartEraseToRgba(patch.data, rw, rh, {
            x: innerX,
            y: innerY,
            width: innerW,
            height: innerH,
          });
        } else if (item.tool === 'mosaic') {
          applyMosaicToRgba(patch.data, rw, rh, { x: 0, y: 0, width: rw, height: rh }, paramSig);
        } else if (item.tool === 'blur') {
          applyBoxBlurToRgba(patch.data, rw, rh, { x: 0, y: 0, width: rw, height: rh }, paramSig, 3);
        } else if (item.tool === 'loupe') {
          applyMagnifierLoupeToRgba(patch.data, rw, rh, 2.0);
        }
        if (pixelPatchCache) {
          if (pixelPatchCache.size >= 48) {
            const oldestKey = pixelPatchCache.keys().next().value;
            if (oldestKey !== undefined) pixelPatchCache.delete(oldestKey);
          }
          pixelPatchCache.set(cacheKey, patch);
        }
        ctx.putImageData(patch, x0, y0);
      }
    } catch {
      // Fallback if canvas is tainted in synthetic environments
    }
  }

  ctx.save();
  ctx.scale(scaleX, scaleY);

  // Pass 2: Spotlight masks (dim outside highlighted region)
  const spotlights = items.filter((it) => it.tool === 'spotlight');
  for (const sp of spotlights) {
    const b = getAnnotationBounds(sp);
    const masks = computeSpotlightMaskRects(canvasCssWidth, canvasCssHeight, b);
    ctx.fillStyle = 'rgba(0, 0, 0, 0.58)';
    for (const m of masks) {
      ctx.fillRect(m.x, m.y, m.width, m.height);
    }
    ctx.strokeStyle = sp.color || '#FFFFFF';
    ctx.lineWidth = Math.max(1.5, sp.strokeWidth * 0.6);
    ctx.strokeRect(b.x, b.y, b.width, b.height);
  }

  // Pass 3: Vector, Highlighter, Step Badges, Text, Loupe Ring & Pixel Ruler
  for (const item of items) {
    if (
      item.tool === 'mosaic' ||
      item.tool === 'blur' ||
      item.tool === 'spotlight' ||
      item.tool === 'eraser'
    ) {
      continue;
    }

    ctx.save();
    ctx.strokeStyle = item.color;
    ctx.fillStyle = item.color;
    ctx.lineWidth = item.strokeWidth;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    const applyVectorShadow =
      Boolean(item.shadow) &&
      (item.tool === 'rect' ||
        item.tool === 'ellipse' ||
        item.tool === 'arrow' ||
        item.tool === 'curvedArrow' ||
        item.tool === 'line' ||
        item.tool === 'pen');
    if (applyVectorShadow) {
      ctx.shadowColor = 'rgba(15, 23, 42, 0.42)';
      ctx.shadowBlur = 7;
      ctx.shadowOffsetX = 0;
      ctx.shadowOffsetY = 2;
    }

    if (item.tool === 'redact') {
      const b = getAnnotationBounds(item);
      ctx.fillStyle = item.color || '#111827';
      drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, 2);
      ctx.fill();
    } else if (item.tool === 'loupe') {
      const b = getAnnotationBounds(item);
      const cx = b.x + b.width / 2;
      const cy = b.y + b.height / 2;
      const rx = Math.max(2, b.width / 2);
      const ry = Math.max(2, b.height / 2);
      ctx.shadowColor = 'rgba(15, 23, 42, 0.45)';
      ctx.shadowBlur = 10;
      ctx.shadowOffsetY = 3;
      ctx.strokeStyle = '#FFFFFF';
      ctx.lineWidth = Math.max(3, item.strokeWidth * 0.9);
      ctx.beginPath();
      ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      ctx.stroke();

      ctx.shadowColor = 'transparent';
      ctx.strokeStyle = item.color || '#0EA5E9';
      ctx.lineWidth = Math.max(1.5, item.strokeWidth * 0.45);
      ctx.beginPath();
      ctx.ellipse(cx, cy, Math.max(1, rx - 1.5), Math.max(1, ry - 1.5), 0, 0, Math.PI * 2);
      ctx.stroke();

      // Subtle 2x badge at bottom-right rim of the magnifier lens
      if (b.width >= 48 && b.height >= 48) {
        const badgeX = b.x + b.width - 28;
        const badgeY = b.y + b.height - 18;
        ctx.fillStyle = 'rgba(15, 23, 42, 0.84)';
        drawRoundedRectPath(ctx, badgeX, badgeY, 26, 16, 5);
        ctx.fill();
        ctx.fillStyle = '#F8FAFC';
        ctx.font = '700 10px "Cascadia Mono", Consolas, monospace';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText('2×', badgeX + 13, badgeY + 8.5);
      }
    } else if (item.tool === 'rect') {
      const b = getAnnotationBounds(item);
      drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, Math.min(6, item.strokeWidth));
      if (item.filled) {
        ctx.fillStyle = hexToRgba(item.color, 0.28);
        ctx.fill();
      }
      ctx.stroke();
    } else if (item.tool === 'ellipse') {
      const b = getAnnotationBounds(item);
      ctx.beginPath();
      ctx.ellipse(
        b.x + b.width / 2,
        b.y + b.height / 2,
        Math.max(1, b.width / 2),
        Math.max(1, b.height / 2),
        0,
        0,
        Math.PI * 2
      );
      if (item.filled) {
        ctx.fillStyle = hexToRgba(item.color, 0.28);
        ctx.fill();
      }
      ctx.stroke();
    } else if (item.tool === 'line') {
      ctx.beginPath();
      ctx.moveTo(item.startX, item.startY);
      ctx.lineTo(item.endX, item.endY);
      ctx.stroke();
    } else if (item.tool === 'arrow') {
      const dx = item.endX - item.startX;
      const dy = item.endY - item.startY;
      const dist = Math.hypot(dx, dy);
      if (dist > 1) {
        const angle = Math.atan2(dy, dx);
        const headLen = Math.max(12, item.strokeWidth * 4.2);
        const headWidth = Math.max(8, item.strokeWidth * 2.8);
        const shaftEndX = item.endX - Math.cos(angle) * (headLen * 0.72);
        const shaftEndY = item.endY - Math.sin(angle) * (headLen * 0.72);

        ctx.beginPath();
        ctx.moveTo(item.startX, item.startY);
        ctx.lineTo(shaftEndX, shaftEndY);
        ctx.stroke();

        const leftX = item.endX - headLen * Math.cos(angle) + (headWidth / 2) * Math.sin(angle);
        const leftY = item.endY - headLen * Math.sin(angle) - (headWidth / 2) * Math.cos(angle);
        const rightX = item.endX - headLen * Math.cos(angle) - (headWidth / 2) * Math.sin(angle);
        const rightY = item.endY - headLen * Math.sin(angle) + (headWidth / 2) * Math.cos(angle);

        ctx.beginPath();
        ctx.moveTo(item.endX, item.endY);
        ctx.lineTo(leftX, leftY);
        ctx.lineTo(shaftEndX, shaftEndY);
        ctx.lineTo(rightX, rightY);
        ctx.closePath();
        ctx.fill();
      }
    } else if (item.tool === 'curvedArrow') {
      const cp = getCurvedArrowControlPoint(item);
      const chordDist = Math.hypot(item.endX - item.startX, item.endY - item.startY);
      if (chordDist > 1) {
        let tx = item.endX - cp.x;
        let ty = item.endY - cp.y;
        if (Math.hypot(tx, ty) < 0.5) {
          tx = item.endX - item.startX;
          ty = item.endY - item.startY;
        }
        const angle = Math.atan2(ty, tx);
        const headLen = Math.max(12, item.strokeWidth * 4.2);
        const headWidth = Math.max(8, item.strokeWidth * 2.8);
        const shaftEndX = item.endX - Math.cos(angle) * (headLen * 0.68);
        const shaftEndY = item.endY - Math.sin(angle) * (headLen * 0.68);

        ctx.beginPath();
        ctx.moveTo(item.startX, item.startY);
        ctx.quadraticCurveTo(cp.x, cp.y, shaftEndX, shaftEndY);
        ctx.stroke();

        const leftX = item.endX - headLen * Math.cos(angle) + (headWidth / 2) * Math.sin(angle);
        const leftY = item.endY - headLen * Math.sin(angle) - (headWidth / 2) * Math.cos(angle);
        const rightX = item.endX - headLen * Math.cos(angle) - (headWidth / 2) * Math.sin(angle);
        const rightY = item.endY - headLen * Math.sin(angle) + (headWidth / 2) * Math.cos(angle);

        ctx.beginPath();
        ctx.moveTo(item.endX, item.endY);
        ctx.lineTo(leftX, leftY);
        ctx.lineTo(shaftEndX, shaftEndY);
        ctx.lineTo(rightX, rightY);
        ctx.closePath();
        ctx.fill();
      }
    } else if (item.tool === 'pen' || item.tool === 'highlight') {
      const pts = item.points;
      if (pts.length > 0) {
        if (item.tool === 'highlight') {
          ctx.globalAlpha = 0.36;
          ctx.lineWidth = Math.max(14, item.strokeWidth * 4);
        }
        ctx.beginPath();
        ctx.moveTo(pts[0].x, pts[0].y);
        if (pts.length === 1) {
          ctx.lineTo(pts[0].x + 0.5, pts[0].y + 0.5);
        } else {
          for (let k = 1; k < pts.length - 1; k++) {
            const mx = (pts[k].x + pts[k + 1].x) / 2;
            const my = (pts[k].y + pts[k + 1].y) / 2;
            ctx.quadraticCurveTo(pts[k].x, pts[k].y, mx, my);
          }
          const last = pts[pts.length - 1];
          ctx.lineTo(last.x, last.y);
        }
        ctx.stroke();
      }
    } else if (item.tool === 'stepNumber') {
      const r = Math.max(13, item.strokeWidth * 2.2 + 10);
      ctx.shadowColor = 'rgba(0, 0, 0, 0.32)';
      ctx.shadowBlur = 6;
      ctx.shadowOffsetY = 2;
      ctx.beginPath();
      ctx.arc(item.startX, item.startY, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.shadowColor = 'transparent';

      ctx.strokeStyle = '#FFFFFF';
      ctx.lineWidth = 2;
      ctx.stroke();

      ctx.fillStyle = isLightHexColor(item.color) ? '#0F172A' : '#FFFFFF';
      ctx.font = `700 ${Math.round(r * 1.05)}px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(item.stepNumber ?? 1), item.startX, item.startY + 0.5);
    } else if (item.tool === 'text') {
      const content = item.text ?? '';
      if (content.length > 0) {
        const fontSize = item.fontSize ?? computeTextFontSize(item.strokeWidth);
        ctx.font = `600 ${fontSize}px "Segoe UI Variable", "PingFang SC", "Microsoft YaHei UI", sans-serif`;
        const lines = content.split('\n');
        let maxW = 0;
        for (const ln of lines) {
          const w = ctx.measureText(ln).width;
          if (w > maxW) maxW = w;
        }
        const padX = 9;
        const padY = 5;
        const lineHeight = fontSize * 1.35;
        const boxW = Math.ceil(maxW) + padX * 2;
        const boxH = Math.ceil(lines.length * lineHeight) + padY * 2;
        const bg = normalizeTextBackgroundColor(item.backgroundColor);

        if (bg !== 'transparent') {
          const lightBg = isLightHexColor(bg);
          ctx.fillStyle = hexToRgba(bg, 0.92);
          drawRoundedRectPath(ctx, item.startX - padX, item.startY - padY, boxW, boxH, 7);
          ctx.fill();
          ctx.strokeStyle = lightBg ? 'rgba(15, 23, 42, 0.16)' : 'rgba(255, 255, 255, 0.22)';
          ctx.lineWidth = 1;
          ctx.stroke();
        } else {
          ctx.shadowColor = isLightHexColor(item.color)
            ? 'rgba(0, 0, 0, 0.55)'
            : 'rgba(255, 255, 255, 0.45)';
          ctx.shadowBlur = 2;
          ctx.shadowOffsetX = 0;
          ctx.shadowOffsetY = 1;
        }

        ctx.fillStyle = item.color;
        ctx.textAlign = 'left';
        ctx.textBaseline = 'top';
        for (let idx = 0; idx < lines.length; idx++) {
          ctx.fillText(lines[idx], item.startX, item.startY + idx * lineHeight);
        }

        if (bg === 'transparent') {
          ctx.shadowColor = 'transparent';
          ctx.shadowBlur = 0;
          ctx.shadowOffsetX = 0;
          ctx.shadowOffsetY = 0;
        }
      }
    } else if (item.tool === 'callout') {
      const b = getAnnotationBounds(item);
      const tail = getCalloutTailPoint(item);
      const bg = normalizeTextBackgroundColor(item.backgroundColor);
      const fillHex = bg !== 'transparent' ? bg : item.color || '#EF4444';
      const strokeColor =
        bg !== 'transparent'
          ? item.color || '#0EA5E9'
          : isLightHexColor(fillHex)
            ? 'rgba(15, 23, 42, 0.28)'
            : 'rgba(255, 255, 255, 0.88)';
      const textColor = isLightHexColor(fillHex) ? '#0F172A' : '#FFFFFF';

      if (item.shadow !== false) {
        ctx.shadowColor = 'rgba(15, 23, 42, 0.34)';
        ctx.shadowBlur = 10;
        ctx.shadowOffsetX = 0;
        ctx.shadowOffsetY = 3;
      }
      drawCalloutBubblePath(ctx, b, tail);
      ctx.fillStyle = fillHex;
      ctx.fill();
      ctx.shadowColor = 'transparent';
      ctx.shadowBlur = 0;
      ctx.shadowOffsetY = 0;
      ctx.strokeStyle = strokeColor;
      ctx.lineWidth = Math.max(1.5, Math.min(3.5, item.strokeWidth * 0.55));
      ctx.stroke();

      const content = (item.text ?? '').trim();
      if (content.length > 0 && b.width >= 20 && b.height >= 16) {
        const fontSize = Math.max(12, item.fontSize ?? computeTextFontSize(item.strokeWidth) - 2);
        const padX = 10;
        const padY = 6;
        ctx.save();
        drawRoundedRectPath(ctx, b.x + 2, b.y + 2, Math.max(1, b.width - 4), Math.max(1, b.height - 4), 8);
        ctx.clip();
        ctx.font = `600 ${fontSize}px "Segoe UI Variable", "PingFang SC", "Microsoft YaHei UI", sans-serif`;
        const lines = wrapCalloutLines(ctx, content, Math.max(24, b.width - padX * 2));
        const lineHeight = fontSize * 1.32;
        const totalTextH = lines.length * lineHeight;
        const startTextY = b.y + Math.max(padY, (b.height - totalTextH) / 2);
        ctx.fillStyle = textColor;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'top';
        const textCenterX = b.x + b.width / 2;
        for (let idx = 0; idx < lines.length; idx++) {
          ctx.fillText(lines[idx], textCenterX, startTextY + idx * lineHeight);
        }
        ctx.restore();
      }
    } else if (item.tool === 'sticker') {
      const b = getAnnotationBounds(item);
      const stamp = (item.text ?? '').trim() || STICKER_PRESETS[0];
      const stampPx = Math.max(16, Math.round(Math.min(b.width, b.height) * 0.82));
      if (item.shadow !== false) {
        ctx.shadowColor = 'rgba(15, 23, 42, 0.28)';
        ctx.shadowBlur = 6;
        ctx.shadowOffsetX = 0;
        ctx.shadowOffsetY = 2;
      }
      ctx.font = `700 ${stampPx}px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", "Segoe UI", sans-serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillStyle = item.color || '#EF4444';
      ctx.fillText(stamp, b.x + b.width / 2, b.y + b.height / 2 + stampPx * 0.04);
    } else if (item.tool === 'imageOverlay') {
      const b = getAnnotationBounds(item);
      const radius = Math.min(8, Math.min(b.width, b.height) * 0.12);
      if (item.shadow !== false) {
        ctx.shadowColor = 'rgba(15, 23, 42, 0.34)';
        ctx.shadowBlur = 12;
        ctx.shadowOffsetX = 0;
        ctx.shadowOffsetY = 4;
      }
      drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, radius);
      ctx.fillStyle = 'rgba(15, 23, 42, 0.14)';
      ctx.fill();
      ctx.shadowColor = 'transparent';
      ctx.shadowBlur = 0;
      ctx.shadowOffsetY = 0;

      const cachedImg = getCachedOverlayImage(item.imageDataUrl);
      if (cachedImg && cachedImg.complete && cachedImg.naturalWidth > 0) {
        ctx.save();
        drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, radius);
        ctx.clip();
        ctx.drawImage(cachedImg, b.x, b.y, b.width, b.height);
        ctx.restore();
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.72)';
        ctx.lineWidth = 1.25;
        drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, radius);
        ctx.stroke();
      } else {
        // Clean placeholder box in headless environments or while decoding
        ctx.fillStyle = 'rgba(30, 41, 59, 0.78)';
        drawRoundedRectPath(ctx, b.x, b.y, b.width, b.height, radius);
        ctx.fill();
        ctx.strokeStyle = 'rgba(148, 163, 184, 0.78)';
        ctx.lineWidth = 1.25;
        ctx.setLineDash([5, 4]);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.fillStyle = '#E2E8F0';
        ctx.font = '600 12px "Segoe UI Variable", "PingFang SC", sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText('叠加图片', b.x + b.width / 2, b.y + b.height / 2);
      }
    } else if (item.tool === 'ruler') {
      const m = computeRulerMetrics(item.startX, item.startY, item.endX, item.endY, scale);
      const tickHalf = 7;
      const perpX = -Math.sin(m.angleRad) * tickHalf;
      const perpY = Math.cos(m.angleRad) * tickHalf;

      ctx.strokeStyle = item.color || '#0EA5E9';
      ctx.lineWidth = Math.max(1.5, Math.min(3, item.strokeWidth * 0.7));
      ctx.beginPath();
      ctx.moveTo(item.startX, item.startY);
      ctx.lineTo(item.endX, item.endY);
      // End ticks
      ctx.moveTo(item.startX - perpX, item.startY - perpY);
      ctx.lineTo(item.startX + perpX, item.startY + perpY);
      ctx.moveTo(item.endX - perpX, item.endY - perpY);
      ctx.lineTo(item.endX + perpX, item.endY + perpY);
      ctx.stroke();

      // Dimension pill label
      ctx.font = '600 11.5px "Cascadia Mono", "SF Mono", Consolas, monospace';
      const labelW = Math.ceil(ctx.measureText(m.label).width) + 14;
      const labelH = 22;
      const pillX = m.midX - labelW / 2;
      const pillY = m.midY - labelH / 2 - 14;

      ctx.fillStyle = 'rgba(15, 23, 42, 0.9)';
      drawRoundedRectPath(ctx, pillX, pillY, labelW, labelH, 6);
      ctx.fill();
      ctx.strokeStyle = item.color || '#38BDF8';
      ctx.lineWidth = 1;
      ctx.stroke();

      ctx.fillStyle = '#F8FAFC';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(m.label, m.midX, pillY + labelH / 2 + 0.5);
    }

    ctx.restore();
  }

  // Pass 4: Selection bounding box & resize handles (only on live interactive canvas)
  if (showSelectionChrome) {
    const activeIds = new Set<string>();
    if (selectedIds) {
      for (const sid of selectedIds) {
        if (sid) activeIds.add(sid);
      }
    }
    if (selectedId) {
      activeIds.add(selectedId);
    }

    if (activeIds.size > 0) {
      const selectedList = items.filter((i) => activeIds.has(i.id));
      if (selectedList.length > 0) {
        ctx.save();
        let unionLeft = Infinity;
        let unionTop = Infinity;
        let unionRight = -Infinity;
        let unionBottom = -Infinity;

        for (const selected of selectedList) {
          const b = getAnnotationBounds(selected);
          if (b.x < unionLeft) unionLeft = b.x;
          if (b.y < unionTop) unionTop = b.y;
          if (b.x + b.width > unionRight) unionRight = b.x + b.width;
          if (b.y + b.height > unionBottom) unionBottom = b.y + b.height;

          ctx.strokeStyle = '#38BDF8';
          ctx.lineWidth = 1.25;
          ctx.setLineDash([4, 3]);
          ctx.strokeRect(b.x - 3, b.y - 3, b.width + 6, b.height + 6);
          ctx.setLineDash([]);
        }

        if (selectedList.length > 1) {
          ctx.strokeStyle = 'rgba(56, 189, 248, 0.52)';
          ctx.lineWidth = 1;
          ctx.setLineDash([6, 4]);
          ctx.strokeRect(
            unionLeft - 7,
            unionTop - 7,
            unionRight - unionLeft + 14,
            unionBottom - unionTop + 14
          );
          ctx.setLineDash([]);
        } else {
          const primary = selectedList[0];
          if (primary.tool === 'curvedArrow') {
            const cp = getCurvedArrowControlPoint(primary);
            ctx.strokeStyle = 'rgba(245, 158, 11, 0.72)';
            ctx.lineWidth = 1;
            ctx.setLineDash([3, 3]);
            ctx.beginPath();
            ctx.moveTo(primary.startX, primary.startY);
            ctx.lineTo(cp.x, cp.y);
            ctx.lineTo(primary.endX, primary.endY);
            ctx.stroke();
            ctx.setLineDash([]);
          } else if (primary.tool === 'callout') {
            const b = getAnnotationBounds(primary);
            const tail = getCalloutTailPoint(primary);
            ctx.strokeStyle = 'rgba(245, 158, 11, 0.72)';
            ctx.lineWidth = 1;
            ctx.setLineDash([3, 3]);
            ctx.beginPath();
            ctx.moveTo(b.x + b.width / 2, b.y + b.height / 2);
            ctx.lineTo(tail.x, tail.y);
            ctx.stroke();
            ctx.setLineDash([]);
          }

          for (const h of getAnnotationHandles(primary)) {
            ctx.fillStyle = h.kind === 'control' ? '#F59E0B' : '#FFFFFF';
            ctx.strokeStyle = h.kind === 'control' ? '#FFFFFF' : '#0850E0';
            ctx.lineWidth = 1.75;
            ctx.beginPath();
            ctx.arc(h.x, h.y, h.kind === 'control' ? 5.2 : 4.5, 0, Math.PI * 2);
            ctx.fill();
            ctx.stroke();
          }
        }
        ctx.restore();
      }
    }
  }

  ctx.restore();
}

export interface ExportCropMapping {
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  outW: number;
  outH: number;
  pxPerCssX: number;
  pxPerCssY: number;
}

/**
 * Computes exact source-bitmap crop coordinates for both fullscreen desktop capture
 * and centered/aspect-fitted local images (`re_annotate` / `window_pick`).
 */
export function computeExportCropMapping(
  srcWidth: number,
  srcHeight: number,
  selection: BoundsRect,
  dpr: number = 1,
  stageRect?: BoundsRect
): ExportCropMapping {
  const safeSrcW = Math.max(1, Math.round(srcWidth));
  const safeSrcH = Math.max(1, Math.round(srcHeight));
  const scale = dpr > 0 ? dpr : 1;

  const stageX = stageRect ? stageRect.x : 0;
  const stageY = stageRect ? stageRect.y : 0;
  const stageW = stageRect && stageRect.width > 0 ? stageRect.width : safeSrcW / scale;
  const stageH = stageRect && stageRect.height > 0 ? stageRect.height : safeSrcH / scale;

  const pxPerCssX = safeSrcW / stageW;
  const pxPerCssY = safeSrcH / stageH;

  const rawX = Math.round((selection.x - stageX) * pxPerCssX);
  const rawY = Math.round((selection.y - stageY) * pxPerCssY);
  const rawX2 = Math.round((selection.x + selection.width - stageX) * pxPerCssX);
  const rawY2 = Math.round((selection.y + selection.height - stageY) * pxPerCssY);

  const sx = Math.max(0, Math.min(safeSrcW - 1, rawX));
  const sy = Math.max(0, Math.min(safeSrcH - 1, rawY));
  const ex = Math.max(sx + 1, Math.min(safeSrcW, rawX2));
  const ey = Math.max(sy + 1, Math.min(safeSrcH, rawY2));
  const sw = Math.max(1, ex - sx);
  const sh = Math.max(1, ey - sy);

  return {
    sx,
    sy,
    sw,
    sh,
    outW: sw,
    outH: sh,
    pxPerCssX,
    pxPerCssY,
  };
}

export interface RgbaExportResult {
  rgba: Uint8Array;
  width: number;
  height: number;
}

/**
 * Renders real crisp CJK + Latin watermark text onto a 2D canvas context inside (width x height)
 * CSS coordinates scaled by `scale` (DPR / export pixel ratio).
 * Supports `bottom_right`, `top_right`, `bottom_left`, `top_left`, and rotated `-24deg`
 * diagonal `tile` / `center_tile` layouts.
 */
export function renderWatermarkToContext(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  watermark: WatermarkConfig | null | undefined,
  scale: number = 1
): void {
  if (!watermark || !watermark.enabled) return;
  const text = typeof watermark.text === 'string' ? watermark.text.trim() : '';
  if (!text || width <= 0 || height <= 0) return;

  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const opacity = Number.isFinite(watermark.opacity)
    ? Math.max(0.05, Math.min(1, watermark.opacity))
    : 0.38;
  const rawFont = Number.isFinite(watermark.fontSizePx) && watermark.fontSizePx > 0 ? watermark.fontSizePx : 14;
  const fontPx = Math.max(10, Math.min(64, Math.round(rawFont)));
  const pos = (watermark.position || 'bottom_right').toLowerCase();

  ctx.save();
  ctx.scale(safeScale, safeScale);
  ctx.beginPath();
  ctx.rect(0, 0, width, height);
  ctx.clip();

  ctx.font = `600 ${fontPx}px "Segoe UI", "PingFang SC", "Microsoft YaHei", "Hiragino Sans GB", sans-serif`;
  ctx.globalAlpha = opacity;
  ctx.fillStyle = '#FFFFFF';
  ctx.shadowColor = 'rgba(15, 23, 42, 0.72)';
  ctx.shadowBlur = 4;
  ctx.shadowOffsetX = 0;
  ctx.shadowOffsetY = 1;

  if (pos === 'tile' || pos === 'center_tile' || pos === 'center_tiled') {
    const measuredW = typeof ctx.measureText === 'function' ? ctx.measureText(text).width : text.length * fontPx;
    const textW = Math.max(fontPx * 2, Number.isFinite(measuredW) ? measuredW : text.length * fontPx);
    const stepX = Math.max(120, Math.ceil(textW + fontPx * 3.5));
    const stepY = Math.max(76, Math.ceil(fontPx * 4.5));
    const diag = Math.ceil(Math.hypot(width, height));

    ctx.translate(width / 2, height / 2);
    ctx.rotate((-24 * Math.PI) / 180);
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';

    let rowIdx = 0;
    for (let y = -diag; y <= diag; y += stepY) {
      const stagger = rowIdx % 2 === 1 ? stepX / 2 : 0;
      for (let x = -diag - stepX; x <= diag + stepX; x += stepX) {
        ctx.fillText(text, x + stagger, y);
      }
      rowIdx += 1;
    }
  } else {
    const padX = Math.max(12, Math.round(fontPx * 1.1));
    const padY = Math.max(10, Math.round(fontPx * 0.9));
    if (pos === 'top_right') {
      ctx.textAlign = 'right';
      ctx.textBaseline = 'top';
      ctx.fillText(text, width - padX, padY);
    } else if (pos === 'bottom_left') {
      ctx.textAlign = 'left';
      ctx.textBaseline = 'bottom';
      ctx.fillText(text, padX, height - padY);
    } else if (pos === 'top_left') {
      ctx.textAlign = 'left';
      ctx.textBaseline = 'top';
      ctx.fillText(text, padX, padY);
    } else {
      ctx.textAlign = 'right';
      ctx.textBaseline = 'bottom';
      ctx.fillText(text, width - padX, height - padY);
    }
  }

  ctx.restore();
}

function renderAnnotatedSelectionCanvas(
  sourceImage: HTMLImageElement | HTMLCanvasElement,
  selection: BoundsRect,
  items: readonly AnnotationItem[],
  dpr: number = 1,
  stageRect?: BoundsRect,
  willReadFrequently: boolean = false,
  watermark?: WatermarkConfig | null
): { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D; width: number; height: number } {
  const srcW = sourceImage instanceof HTMLImageElement ? sourceImage.naturalWidth : sourceImage.width;
  const srcH = sourceImage instanceof HTMLImageElement ? sourceImage.naturalHeight : sourceImage.height;
  const mapping = computeExportCropMapping(srcW, srcH, selection, dpr, stageRect);

  const canvas = document.createElement('canvas');
  canvas.width = mapping.outW;
  canvas.height = mapping.outH;
  const ctx = willReadFrequently
    ? canvas.getContext('2d', { willReadFrequently: true })
    : canvas.getContext('2d');
  if (!ctx) {
    throw new Error('Failed to create 2D export canvas context');
  }

  ctx.drawImage(
    sourceImage,
    mapping.sx,
    mapping.sy,
    mapping.sw,
    mapping.sh,
    0,
    0,
    mapping.outW,
    mapping.outH
  );

  // Translate annotations into cropped-region local CSS coords and render at exact source pixel density
  const stageX = stageRect ? stageRect.x : 0;
  const stageY = stageRect ? stageRect.y : 0;
  const cropOriginCssX = stageX + mapping.sx / mapping.pxPerCssX;
  const cropOriginCssY = stageY + mapping.sy / mapping.pxPerCssY;
  const cropCssW = mapping.sw / mapping.pxPerCssX;
  const cropCssH = mapping.sh / mapping.pxPerCssY;
  const renderScale = (mapping.pxPerCssX + mapping.pxPerCssY) / 2;

  const localItems = items.map((it) => moveAnnotation(it, -cropOriginCssX, -cropOriginCssY));
  renderAnnotationsToContext(
    ctx,
    localItems,
    cropCssW,
    cropCssH,
    mapping.pxPerCssX,
    null,
    false,
    mapping.pxPerCssY
  );
  if (watermark) {
    renderWatermarkToContext(ctx, cropCssW, cropCssH, watermark, renderScale);
  }

  return { canvas, ctx, width: mapping.outW, height: mapping.outH };
}

/**
 * Synchronously flattens a cropped sub-region + annotations (+ optional WYSIWYG CJK watermark)
 * into raw RGBA8 bytes (~8-15ms) for zero-PNG-encode binary IPC transfer to Rust (`pixelFormat: 'rgba'`).
 */
export function exportAnnotatedSelectionRgba(
  sourceImage: HTMLImageElement | HTMLCanvasElement,
  selection: BoundsRect,
  items: readonly AnnotationItem[],
  dpr: number = 1,
  stageRect?: BoundsRect,
  watermark?: WatermarkConfig | null
): RgbaExportResult {
  const { canvas, ctx, width, height } = renderAnnotatedSelectionCanvas(
    sourceImage,
    selection,
    items,
    dpr,
    stageRect,
    true,
    watermark
  );
  try {
    const imgData = ctx.getImageData(0, 0, width, height);
    return {
      rgba: new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength),
      width,
      height,
    };
  } finally {
    canvas.width = 0;
    canvas.height = 0;
  }
}

/**
 * Flattens a cropped sub-region of a source HTMLImageElement / HTMLCanvasElement
 * plus annotations (+ optional WYSIWYG CJK watermark) translated to selection-local coordinates
 * into a crisp PNG byte array.
 */
export async function exportAnnotatedSelectionPng(
  sourceImage: HTMLImageElement | HTMLCanvasElement,
  selection: BoundsRect,
  items: readonly AnnotationItem[],
  dpr: number = 1,
  stageRect?: BoundsRect,
  watermark?: WatermarkConfig | null
): Promise<Uint8Array> {
  const { canvas } = renderAnnotatedSelectionCanvas(
    sourceImage,
    selection,
    items,
    dpr,
    stageRect,
    false,
    watermark
  );
  try {
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
    if (!blob) {
      throw new Error('Failed to encode annotated selection to PNG');
    }
    const buf = await blob.arrayBuffer();
    return new Uint8Array(buf);
  } finally {
    canvas.width = 0;
    canvas.height = 0;
  }
}
