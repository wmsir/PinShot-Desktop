/**
 * 瞬贴 PinShot Desktop — Pure Canvas Geometry & Bitmap Operations
 *
 * Provides pure coordinate transforms and offscreen canvas extend/crop helpers
 * for the Standalone Resizable Annotator Studio.
 */

import { moveAnnotation, type AnnotationItem, type BoundsRect } from './annotationEngine';

export interface CanvasExtendSpec {
  top: number;
  right: number;
  bottom: number;
  left: number;
  fillColor: string;
}

export interface ExtendedCanvasLayout {
  width: number;
  height: number;
  offsetX: number;
  offsetY: number;
  sourceWidth: number;
  sourceHeight: number;
  fillColor: string;
}

function sanitizePad(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.round(value));
}

/**
 * Computes destination canvas size and source blit offset when extending canvas margins.
 */
export function computeExtendedCanvasLayout(
  width: number,
  height: number,
  spec: CanvasExtendSpec
): ExtendedCanvasLayout {
  const sourceWidth = Math.max(1, Math.round(Number.isFinite(width) ? width : 1));
  const sourceHeight = Math.max(1, Math.round(Number.isFinite(height) ? height : 1));
  const top = sanitizePad(spec.top);
  const right = sanitizePad(spec.right);
  const bottom = sanitizePad(spec.bottom);
  const left = sanitizePad(spec.left);
  const rawFill = typeof spec.fillColor === 'string' ? spec.fillColor.trim() : '';

  return {
    width: sourceWidth + left + right,
    height: sourceHeight + top + bottom,
    offsetX: left,
    offsetY: top,
    sourceWidth,
    sourceHeight,
    fillColor: rawFill || 'transparent',
  };
}

/**
 * Translates all annotations into the extended canvas coordinate space.
 */
export function translateAnnotationsForExtend(
  items: readonly AnnotationItem[],
  left: number,
  top: number
): AnnotationItem[] {
  const dx = sanitizePad(left);
  const dy = sanitizePad(top);
  return items.map((item) => moveAnnotation(item, dx, dy));
}

/**
 * Translates all annotations into the cropped canvas coordinate space.
 */
export function translateAnnotationsForCrop(
  items: readonly AnnotationItem[],
  cropX: number,
  cropY: number
): AnnotationItem[] {
  const dx = Number.isFinite(cropX) ? -Math.round(cropX) : 0;
  const dy = Number.isFinite(cropY) ? -Math.round(cropY) : 0;
  return items.map((item) => moveAnnotation(item, dx, dy));
}

/**
 * Clamps a crop rectangle strictly inside `[0, canvasWidth] × [0, canvasHeight]`.
 */
export function clampCropBounds(
  crop: BoundsRect,
  canvasWidth: number,
  canvasHeight: number
): BoundsRect {
  const maxW = Math.max(1, Math.round(Number.isFinite(canvasWidth) ? canvasWidth : 1));
  const maxH = Math.max(1, Math.round(Number.isFinite(canvasHeight) ? canvasHeight : 1));

  const rawX = Number.isFinite(crop.x) ? Math.round(crop.x) : 0;
  const rawY = Number.isFinite(crop.y) ? Math.round(crop.y) : 0;
  const rawW = Number.isFinite(crop.width) ? Math.round(crop.width) : maxW;
  const rawH = Number.isFinite(crop.height) ? Math.round(crop.height) : maxH;

  const x = Math.max(0, Math.min(maxW - 1, rawX));
  const y = Math.max(0, Math.min(maxH - 1, rawY));
  const width = Math.max(1, Math.min(maxW - x, rawW));
  const height = Math.max(1, Math.min(maxH - y, rawH));

  return { x, y, width, height };
}

/**
 * Creates a new extended HTMLCanvasElement with optional margin fill and copies `source` centered at `(left, top)`.
 */
export function createExtendedCanvas(
  source: HTMLCanvasElement,
  spec: CanvasExtendSpec
): HTMLCanvasElement {
  const layout = computeExtendedCanvasLayout(source.width, source.height, spec);
  const out = document.createElement('canvas');
  out.width = layout.width;
  out.height = layout.height;
  const ctx = out.getContext('2d');
  if (!ctx) {
    throw new Error('无法创建扩展画布绘图上下文');
  }
  if (layout.fillColor && layout.fillColor.toLowerCase() !== 'transparent') {
    ctx.fillStyle = layout.fillColor;
    ctx.fillRect(0, 0, layout.width, layout.height);
  }
  ctx.drawImage(source, layout.offsetX, layout.offsetY);
  return out;
}

/**
 * Creates a new cropped HTMLCanvasElement copied from the clamped `crop` sub-region of `source`.
 */
export function createCroppedCanvas(
  source: HTMLCanvasElement,
  crop: BoundsRect
): HTMLCanvasElement {
  const safe = clampCropBounds(crop, source.width, source.height);
  const out = document.createElement('canvas');
  out.width = safe.width;
  out.height = safe.height;
  const ctx = out.getContext('2d');
  if (!ctx) {
    throw new Error('无法创建裁剪画布绘图上下文');
  }
  ctx.drawImage(
    source,
    safe.x,
    safe.y,
    safe.width,
    safe.height,
    0,
    0,
    safe.width,
    safe.height
  );
  return out;
}
