/**
 * 瞬贴 PinShot Desktop — Non-Destructive Photo Editor Engine
 *
 * Pure TypeScript geometry, color-grading, filter presets, crop aspect solver,
 * WYSIWYG Canvas2D renderer (combining transform + lighting + filters + annotations +
 * beautify frame + watermark), and bounded Undo/Redo snapshot history.
 */

import {
  renderAnnotationsToContext,
  renderWatermarkToContext,
  type AnnotationItem,
} from './annotationEngine';
import type { WatermarkConfig } from './types';

export type CropAspectPresetId =
  | 'free'
  | 'original'
  | '1:1'
  | '4:3'
  | '3:2'
  | '16:9'
  | '9:16'
  | '3:4'
  | '2:3';

export interface CropAspectOption {
  id: CropAspectPresetId;
  label: string;
  ratio: number | null; // null = free, 0 = original
}

export const CROP_ASPECT_OPTIONS: readonly CropAspectOption[] = [
  { id: 'free', label: '自由裁剪', ratio: null },
  { id: 'original', label: '原图比例', ratio: 0 },
  { id: '1:1', label: '1:1 头像', ratio: 1 },
  { id: '4:3', label: '4:3 常规', ratio: 4 / 3 },
  { id: '3:2', label: '3:2 相机', ratio: 3 / 2 },
  { id: '16:9', label: '16:9 宽屏', ratio: 16 / 9 },
  { id: '9:16', label: '9:16 竖屏', ratio: 9 / 16 },
  { id: '3:4', label: '3:4 笔记', ratio: 3 / 4 },
  { id: '2:3', label: '2:3 证件', ratio: 2 / 3 },
];

export interface NormalizedCropRect {
  x: number; // 0..1
  y: number; // 0..1
  w: number; // 0.02..1
  h: number; // 0.02..1
}

export interface PhotoAdjustments {
  exposure: number; // -100..100
  brightness: number; // -100..100
  contrast: number; // -100..100
  saturation: number; // -100..100
  temperature: number; // -100..100 (warm/cool)
  tint: number; // -100..100 (magenta/green)
  highlights: number; // -100..100
  shadows: number; // -100..100
  sharpen: number; // 0..100
  vignette: number; // 0..100
  blur: number; // 0..20 px
}

export interface PhotoFilterPreset {
  id: string;
  name: string;
  swatch: string;
  adjustments: Partial<PhotoAdjustments>;
  grayscale?: number; // 0..1
  sepia?: number; // 0..1
  hueRotateDeg?: number;
}

export const PHOTO_FILTER_PRESETS: readonly PhotoFilterPreset[] = [
  { id: 'none', name: '原图', swatch: 'linear-gradient(135deg,#e2e8f0,#94a3b8)', adjustments: {} },
  {
    id: 'vivid',
    name: '通透增强',
    swatch: 'linear-gradient(135deg,#38bdf8,#2563eb)',
    adjustments: { exposure: 8, contrast: 14, saturation: 22, sharpen: 18, shadows: 10 },
  },
  {
    id: 'fresh',
    name: '日系清新',
    swatch: 'linear-gradient(135deg,#bae6fd,#e0f2fe)',
    adjustments: { exposure: 12, brightness: 6, contrast: -8, saturation: -10, temperature: -16, shadows: 18 },
  },
  {
    id: 'fuji',
    name: '胶片经典',
    swatch: 'linear-gradient(135deg,#34d399,#0f766e)',
    adjustments: { contrast: 12, saturation: 8, temperature: -8, tint: -12, shadows: 12, vignette: 18 },
  },
  {
    id: 'sunset',
    name: '温暖夕阳',
    swatch: 'linear-gradient(135deg,#fb923c,#ec4899)',
    adjustments: { exposure: 6, contrast: 10, saturation: 18, temperature: 34, tint: 8, vignette: 20 },
  },
  {
    id: 'teal_orange',
    name: '青橙电影',
    swatch: 'linear-gradient(135deg,#06b6d4,#f97316)',
    adjustments: { contrast: 20, saturation: 14, temperature: 14, tint: -14, shadows: -10, vignette: 26 },
  },
  {
    id: 'mono',
    name: '极简黑白',
    swatch: 'linear-gradient(135deg,#f8fafc,#475569)',
    adjustments: { contrast: 16, sharpen: 12 },
    grayscale: 1,
  },
  {
    id: 'noir',
    name: '高反差黑白',
    swatch: 'linear-gradient(135deg,#64748b,#020617)',
    adjustments: { exposure: -6, contrast: 42, shadows: -18, sharpen: 20, vignette: 35 },
    grayscale: 1,
  },
  {
    id: 'vintage',
    name: '复古怀旧',
    swatch: 'linear-gradient(135deg,#d97706,#78350f)',
    adjustments: { contrast: -6, saturation: -18, temperature: 22, vignette: 30 },
    sepia: 0.42,
  },
  {
    id: 'cool_tech',
    name: '冷调科技',
    swatch: 'linear-gradient(135deg,#818cf8,#0f172a)',
    adjustments: { contrast: 18, saturation: 6, temperature: -28, tint: 6, sharpen: 14 },
  },
  {
    id: 'soft_portrait',
    name: '柔和人像',
    swatch: 'linear-gradient(135deg,#fbcfe8,#fde68a)',
    adjustments: { exposure: 10, contrast: -10, saturation: 4, temperature: 10, shadows: 22, highlights: -12 },
  },
  {
    id: 'night_lift',
    name: '夜景提亮',
    swatch: 'linear-gradient(135deg,#1e3a8a,#38bdf8)',
    adjustments: { exposure: 22, contrast: 12, shadows: 42, highlights: -16, sharpen: 16 },
  },
  {
    id: 'doc_scan',
    name: '文档增白',
    swatch: 'linear-gradient(135deg,#ffffff,#cbd5e1)',
    adjustments: { exposure: 26, brightness: 18, contrast: 38, saturation: -80, shadows: 30, sharpen: 36 },
  },
  {
    id: 'hdr_punch',
    name: 'HDR 立体',
    swatch: 'linear-gradient(135deg,#0ea5e9,#f59e0b)',
    adjustments: { exposure: 4, contrast: 24, saturation: 20, highlights: -24, shadows: 32, sharpen: 26 },
  },
];

export type CutoutBackdropMode = 'transparent' | 'white' | 'id_blue' | 'id_red' | 'id_grad_blue' | 'custom';

export interface PhotoCutoutStyle {
  enabled: boolean;
  tolerance: number; // 8..140
  feather: number; // 0..60
  backdropMode: CutoutBackdropMode;
  customColor: string;
}

export interface IdPhotoSizePreset {
  id: string;
  label: string;
  widthPx: number;
  heightPx: number;
  desc: string;
}

export const ID_PHOTO_SIZE_PRESETS: readonly IdPhotoSizePreset[] = [
  { id: '1inch', label: '标准 1 寸', widthPx: 295, heightPx: 413, desc: '25×35mm · 简历/驾照' },
  { id: 'small_1inch', label: '小 1 寸', widthPx: 260, heightPx: 378, desc: '22×32mm · 驾驶证/资格证' },
  { id: '2inch', label: '标准 2 寸', widthPx: 413, heightPx: 579, desc: '35×49mm · 学历/报名' },
  { id: 'small_2inch', label: '小 2 寸', widthPx: 413, heightPx: 531, desc: '35×45mm · 护照/签证' },
  { id: 'visa_us', label: '美签 51×51', widthPx: 600, heightPx: 600, desc: '51×51mm · 正方形签证' },
];

export function createDefaultCutoutStyle(): PhotoCutoutStyle {
  return {
    enabled: false,
    tolerance: 42,
    feather: 18,
    backdropMode: 'transparent',
    customColor: '#438EDB',
  };
}

export interface PhotoFramePreset {
  id: string;
  name: string;
  start: string;
  end: string;
  angleDeg: number;
}

export const PHOTO_FRAME_PRESETS: readonly PhotoFramePreset[] = [
  { id: 'ocean', name: '海天蔚蓝', start: '#2563eb', end: '#06b6d4', angleDeg: 135 },
  { id: 'aurora', name: '极光紫青', start: '#6366f1', end: '#22d3ee', angleDeg: 135 },
  { id: 'sunset', name: '落日绯橙', start: '#f97316', end: '#ec4899', angleDeg: 135 },
  { id: 'mint', name: '青提微风', start: '#10b981', end: '#3b82f6', angleDeg: 135 },
  { id: 'obsidian', name: '暗夜石板', start: '#1e293b', end: '#0f172a', angleDeg: 135 },
  { id: 'paper', name: '极简留白', start: '#ffffff', end: '#f1f5f9', angleDeg: 180 },
  { id: 'sand', name: '暖杏画廊', start: '#fef3c7', end: '#fde68a', angleDeg: 145 },
  { id: 'ink', name: '纯粹深黑', start: '#09090b', end: '#18181b', angleDeg: 180 },
];

export interface PhotoTransform {
  rotate90: 0 | 90 | 180 | 270;
  straightenDeg: number; // -45..45
  flipH: boolean;
  flipV: boolean;
  crop: NormalizedCropRect;
  aspectPreset: CropAspectPresetId;
  resizeEnabled: boolean;
  resizeWidth: number;
  resizeHeight: number;
  lockAspect: boolean;
}

export interface PhotoFrameStyle {
  enabled: boolean;
  presetId: string;
  paddingPx: number; // 0..160
  borderRadiusPx: number; // 0..64
  shadowStrength: number; // 0..100
  watermark: WatermarkConfig;
}

export interface PhotoEditState {
  adjustments: PhotoAdjustments;
  filterId: string;
  filterStrength: number; // 0..100
  transform: PhotoTransform;
  frame: PhotoFrameStyle;
  cutout?: PhotoCutoutStyle;
  annotations: AnnotationItem[];
}

export function createDefaultAdjustments(): PhotoAdjustments {
  return {
    exposure: 0,
    brightness: 0,
    contrast: 0,
    saturation: 0,
    temperature: 0,
    tint: 0,
    highlights: 0,
    shadows: 0,
    sharpen: 0,
    vignette: 0,
    blur: 0,
  };
}

export function createDefaultPhotoEditState(width: number = 1920, height: number = 1080): PhotoEditState {
  return {
    adjustments: createDefaultAdjustments(),
    filterId: 'none',
    filterStrength: 100,
    transform: {
      rotate90: 0,
      straightenDeg: 0,
      flipH: false,
      flipV: false,
      crop: { x: 0, y: 0, w: 1, h: 1 },
      aspectPreset: 'free',
      resizeEnabled: false,
      resizeWidth: Math.max(1, Math.round(width)),
      resizeHeight: Math.max(1, Math.round(height)),
      lockAspect: true,
    },
    frame: {
      enabled: false,
      presetId: 'ocean',
      paddingPx: 48,
      borderRadiusPx: 18,
      shadowStrength: 45,
      watermark: {
        enabled: false,
        text: '瞬贴 PinShot',
        opacity: 0.36,
        position: 'bottom_right',
        fontSizePx: 18,
      },
    },
    cutout: createDefaultCutoutStyle(),
    annotations: [],
  };
}

export function clonePhotoEditState(state: PhotoEditState): PhotoEditState {
  return {
    adjustments: { ...state.adjustments },
    filterId: state.filterId,
    filterStrength: state.filterStrength,
    transform: {
      ...state.transform,
      crop: { ...state.transform.crop },
    },
    frame: {
      ...state.frame,
      watermark: { ...state.frame.watermark },
    },
    cutout: state.cutout ? { ...state.cutout } : createDefaultCutoutStyle(),
    annotations: state.annotations.map((a) => ({
      ...a,
      points: a.points.map((p) => ({ x: p.x, y: p.y })),
    })),
  };
}

/** Bounded Undo / Redo snapshot stack for non-destructive photo edits. */
export class PhotoHistoryStack {
  private past: PhotoEditState[] = [];
  private future: PhotoEditState[] = [];
  private readonly maxDepth: number;

  constructor(maxDepth: number = 40) {
    this.maxDepth = Math.max(5, maxDepth);
  }

  push(snapshot: PhotoEditState): void {
    this.past.push(clonePhotoEditState(snapshot));
    if (this.past.length > this.maxDepth) {
      this.past.shift();
    }
    this.future = [];
  }

  canUndo(): boolean {
    return this.past.length > 0;
  }

  canRedo(): boolean {
    return this.future.length > 0;
  }

  undo(current: PhotoEditState): PhotoEditState | null {
    const prev = this.past.pop();
    if (!prev) return null;
    this.future.push(clonePhotoEditState(current));
    return clonePhotoEditState(prev);
  }

  redo(current: PhotoEditState): PhotoEditState | null {
    const next = this.future.pop();
    if (!next) return null;
    this.past.push(clonePhotoEditState(current));
    return clonePhotoEditState(next);
  }

  clear(): void {
    this.past = [];
    this.future = [];
  }
}

export function computeTransformedBaseDims(
  srcW: number,
  srcH: number,
  rotate90: 0 | 90 | 180 | 270
): { width: number; height: number } {
  const w = Math.max(1, Math.round(srcW));
  const h = Math.max(1, Math.round(srcH));
  return rotate90 === 90 || rotate90 === 270 ? { width: h, height: w } : { width: w, height: h };
}

export function clampCropRect(crop: NormalizedCropRect): NormalizedCropRect {
  const minSpan = 0.02;
  const w = Math.min(1, Math.max(minSpan, Number.isFinite(crop.w) ? crop.w : 1));
  const h = Math.min(1, Math.max(minSpan, Number.isFinite(crop.h) ? crop.h : 1));
  const x = Math.min(1 - w, Math.max(0, Number.isFinite(crop.x) ? crop.x : 0));
  const y = Math.min(1 - h, Math.max(0, Number.isFinite(crop.y) ? crop.y : 0));
  return { x, y, w, h };
}

/** Computes a centered crop rectangle inside `[0, 1]^2` matching a target visual aspect ratio. */
export function fitCropRectToAspect(
  baseW: number,
  baseH: number,
  preset: CropAspectPresetId
): NormalizedCropRect {
  if (preset === 'free' || preset === 'original') {
    return { x: 0, y: 0, w: 1, h: 1 };
  }
  const opt = CROP_ASPECT_OPTIONS.find((o) => o.id === preset);
  if (!opt || !opt.ratio || baseW <= 0 || baseH <= 0) {
    return { x: 0, y: 0, w: 1, h: 1 };
  }
  const targetRatio = opt.ratio;
  const curRatio = baseW / baseH;
  if (curRatio > targetRatio) {
    // Wider than target -> reduce width
    const w = Math.max(0.05, Math.min(1, targetRatio / curRatio));
    return { x: (1 - w) / 2, y: 0, w, h: 1 };
  }
  // Taller than target -> reduce height
  const h = Math.max(0.05, Math.min(1, curRatio / targetRatio));
  return { x: 0, y: (1 - h) / 2, w: 1, h };
}

export function computeCroppedOutputDims(
  srcW: number,
  srcH: number,
  transform: PhotoTransform
): { width: number; height: number; cropW: number; cropH: number } {
  const base = computeTransformedBaseDims(srcW, srcH, transform.rotate90);
  const crop = clampCropRect(transform.crop);
  const cropW = Math.max(1, Math.round(base.width * crop.w));
  const cropH = Math.max(1, Math.round(base.height * crop.h));
  if (transform.resizeEnabled && transform.resizeWidth >= 1 && transform.resizeHeight >= 1) {
    return {
      width: Math.min(8192, Math.max(1, Math.round(transform.resizeWidth))),
      height: Math.min(8192, Math.max(1, Math.round(transform.resizeHeight))),
      cropW,
      cropH,
    };
  }
  return { width: cropW, height: cropH, cropW, cropH };
}

/** Merges user adjustments with the selected filter preset weighted by `filterStrength` (`0..100`). */
export function resolveEffectiveAdjustments(
  adj: PhotoAdjustments,
  filterId: string,
  filterStrength: number
): {
  merged: PhotoAdjustments;
  grayscale: number;
  sepia: number;
  hueRotateDeg: number;
} {
  const preset = PHOTO_FILTER_PRESETS.find((p) => p.id === filterId) ?? PHOTO_FILTER_PRESETS[0];
  const w = Math.min(1, Math.max(0, filterStrength / 100));
  const add = (base: number, delta: number | undefined, min: number, max: number): number =>
    Math.min(max, Math.max(min, base + (delta ?? 0) * w));

  return {
    merged: {
      exposure: add(adj.exposure, preset.adjustments.exposure, -100, 100),
      brightness: add(adj.brightness, preset.adjustments.brightness, -100, 100),
      contrast: add(adj.contrast, preset.adjustments.contrast, -100, 100),
      saturation: add(adj.saturation, preset.adjustments.saturation, -100, 100),
      temperature: add(adj.temperature, preset.adjustments.temperature, -100, 100),
      tint: add(adj.tint, preset.adjustments.tint, -100, 100),
      highlights: add(adj.highlights, preset.adjustments.highlights, -100, 100),
      shadows: add(adj.shadows, preset.adjustments.shadows, -100, 100),
      sharpen: add(adj.sharpen, preset.adjustments.sharpen, 0, 100),
      vignette: add(adj.vignette, preset.adjustments.vignette, 0, 100),
      blur: add(adj.blur, preset.adjustments.blur, 0, 20),
    },
    grayscale: (preset.grayscale ?? 0) * w,
    sepia: (preset.sepia ?? 0) * w,
    hueRotateDeg: (preset.hueRotateDeg ?? 0) * w,
  };
}

/** Builds a GPU-accelerated Canvas2D `ctx.filter` string for exposure/brightness/contrast/saturation/blur. */
export function buildCanvasFilterString(
  adj: PhotoAdjustments,
  filterId: string,
  filterStrength: number
): string {
  const { merged, grayscale, sepia, hueRotateDeg } = resolveEffectiveAdjustments(
    adj,
    filterId,
    filterStrength
  );
  const parts: string[] = [];
  const brightFactor = Math.max(0.1, (1 + merged.exposure * 0.0065) * (1 + merged.brightness * 0.006));
  if (Math.abs(brightFactor - 1) > 0.005) {
    parts.push(`brightness(${brightFactor.toFixed(3)})`);
  }
  const contrastFactor = Math.max(0.1, 1 + merged.contrast * 0.009);
  if (Math.abs(contrastFactor - 1) > 0.005) {
    parts.push(`contrast(${contrastFactor.toFixed(3)})`);
  }
  const satFactor = Math.max(0, 1 + merged.saturation * 0.01);
  if (Math.abs(satFactor - 1) > 0.005) {
    parts.push(`saturate(${satFactor.toFixed(3)})`);
  }
  if (grayscale > 0.005) {
    parts.push(`grayscale(${grayscale.toFixed(3)})`);
  }
  if (sepia > 0.005) {
    parts.push(`sepia(${sepia.toFixed(3)})`);
  }
  if (Math.abs(hueRotateDeg) > 0.2) {
    parts.push(`hue-rotate(${hueRotateDeg.toFixed(1)}deg)`);
  }
  if (merged.blur > 0.05) {
    parts.push(`blur(${merged.blur.toFixed(1)}px)`);
  }
  return parts.length > 0 ? parts.join(' ') : 'none';
}

export function needsPixelGradingPass(
  adj: PhotoAdjustments,
  filterId: string,
  filterStrength: number
): boolean {
  const { merged } = resolveEffectiveAdjustments(adj, filterId, filterStrength);
  return (
    Math.abs(merged.temperature) > 0.5 ||
    Math.abs(merged.tint) > 0.5 ||
    Math.abs(merged.highlights) > 0.5 ||
    Math.abs(merged.shadows) > 0.5 ||
    merged.sharpen > 0.5 ||
    merged.vignette > 0.5
  );
}

/**
 * Pixel-accurate color grading pass for temperature, tint, highlights, shadows,
 * radial vignette, and unsharp-mask sharpening. Runs in-place on `Uint8ClampedArray`.
 */
export function applyPixelColorGrading(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  adj: PhotoAdjustments,
  filterId: string,
  filterStrength: number
): void {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) return;
  const { merged } = resolveEffectiveAdjustments(adj, filterId, filterStrength);
  const temp = merged.temperature / 100;
  const tint = merged.tint / 100;
  const hi = merged.highlights / 100;
  const sh = merged.shadows / 100;
  const vig = merged.vignette / 100;
  const sharp = merged.sharpen / 100;

  const hasColorPass =
    Math.abs(temp) > 0.005 ||
    Math.abs(tint) > 0.005 ||
    Math.abs(hi) > 0.005 ||
    Math.abs(sh) > 0.005 ||
    vig > 0.005;

  if (hasColorPass) {
    const cx = width * 0.5;
    const cy = height * 0.5;
    const invRx = 1 / Math.max(1, cx);
    const invRy = 1 / Math.max(1, cy);

    for (let y = 0; y < height; y++) {
      const dy = (y - cy) * invRy;
      const dy2 = dy * dy;
      const rowOff = y * width * 4;
      for (let x = 0; x < width; x++) {
        const off = rowOff + x * 4;
        const a = rgba[off + 3];
        if (a === 0) continue;

        let r = rgba[off];
        let g = rgba[off + 1];
        let b = rgba[off + 2];

        // Temperature (warm R+/B-, cool R-/B+) & Tint (magenta R+/B+/G-, green G+)
        if (Math.abs(temp) > 0.005) {
          r += temp * 26;
          g += temp * 4;
          b -= temp * 26;
        }
        if (Math.abs(tint) > 0.005) {
          r += tint * 14;
          g -= tint * 18;
          b += tint * 14;
        }

        // Highlights & Shadows selective tonal lift/recovery
        if (Math.abs(hi) > 0.005 || Math.abs(sh) > 0.005) {
          const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
          if (Math.abs(sh) > 0.005) {
            const shadowWeight = (1 - lum) * (1 - lum);
            const delta = sh * 58 * shadowWeight;
            r += delta;
            g += delta;
            b += delta;
          }
          if (Math.abs(hi) > 0.005) {
            const hiWeight = lum * lum;
            const delta = hi * 48 * hiWeight;
            r += delta;
            g += delta;
            b += delta;
          }
        }

        // Smooth radial vignette darkening corners
        if (vig > 0.005) {
          const dx = (x - cx) * invRx;
          const dist2 = dx * dx + dy2;
          const edge = Math.max(0, dist2 - 0.35);
          const factor = Math.max(0.18, 1 - edge * vig * 0.62);
          r *= factor;
          g *= factor;
          b *= factor;
        }

        rgba[off] = r < 0 ? 0 : r > 255 ? 255 : Math.round(r);
        rgba[off + 1] = g < 0 ? 0 : g > 255 ? 255 : Math.round(g);
        rgba[off + 2] = b < 0 ? 0 : b > 255 ? 255 : Math.round(b);
      }
    }
  }

  // Fast 3x3 cross unsharp-mask sharpen pass
  if (sharp > 0.01 && width >= 3 && height >= 3) {
    const copy = new Uint8ClampedArray(rgba);
    const amount = sharp * 0.85;
    const stride = width * 4;
    for (let y = 1; y < height - 1; y++) {
      const row = y * stride;
      for (let x = 1; x < width - 1; x++) {
        const off = row + x * 4;
        if (copy[off + 3] === 0) continue;
        for (let c = 0; c < 3; c++) {
          const center = copy[off + c];
          const avg =
            (copy[off - 4 + c] +
              copy[off + 4 + c] +
              copy[off - stride + c] +
              copy[off + stride + c]) *
            0.25;
          const v = center + (center - avg) * amount;
          rgba[off + c] = v < 0 ? 0 : v > 255 ? 255 : Math.round(v);
        }
      }
    }
  }
}

export interface PhotoRenderMetrics {
  outputWidth: number;
  outputHeight: number;
  photoX: number;
  photoY: number;
  photoW: number;
  photoH: number;
}

let pooledWorkCanvas: HTMLCanvasElement | null = null;
let cachedGradedBaseCanvas: HTMLCanvasElement | null = null;
let cachedGradedBaseKey = '';
let cachedGradedBaseSource: CanvasImageSource | null = null;

/** Releases the reusable scratch canvases when PhotoEditorView unmounts. */
export function disposePhotoWorkCanvas(): void {
  if (pooledWorkCanvas) {
    pooledWorkCanvas.width = 0;
    pooledWorkCanvas.height = 0;
    pooledWorkCanvas = null;
  }
  if (cachedGradedBaseCanvas) {
    cachedGradedBaseCanvas.width = 0;
    cachedGradedBaseCanvas.height = 0;
    cachedGradedBaseCanvas = null;
  }
  cachedGradedBaseKey = '';
  cachedGradedBaseSource = null;
}

function acquireWorkCanvas(width: number, height: number): HTMLCanvasElement {
  if (typeof document === 'undefined') {
    throw new Error('Canvas unavailable outside browser environment');
  }
  if (!pooledWorkCanvas) {
    pooledWorkCanvas = document.createElement('canvas');
  }
  if (pooledWorkCanvas.width !== width || pooledWorkCanvas.height !== height) {
    pooledWorkCanvas.width = width;
    pooledWorkCanvas.height = height;
  }
  return pooledWorkCanvas;
}

function parseHexRgbTuple(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '');
  if (/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
    ];
  }
  return [67, 142, 219];
}

/**
 * Interactive offline Smart Cutout & ID Photo Backdrop Replacement (border-seeded BFS flood fill
 * with color-distance soft alpha feathering so interior subject regions stay intact).
 */
export function applySmartCutoutToRgba(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
  cutout: PhotoCutoutStyle
): void {
  if (!cutout.enabled || width < 2 || height < 2) return;
  const total = width * height;
  if (rgba.length < total * 4) return;

  // Estimate dominant outer border background RGB
  let sumR = 0;
  let sumG = 0;
  let sumB = 0;
  let samples = 0;
  const stepX = Math.max(1, Math.floor(width / 24));
  const stepY = Math.max(1, Math.floor(height / 24));
  for (let x = 0; x < width; x += stepX) {
    const oTop = x * 4;
    const oBot = ((height - 1) * width + x) * 4;
    sumR += rgba[oTop] + rgba[oBot];
    sumG += rgba[oTop + 1] + rgba[oBot + 1];
    sumB += rgba[oTop + 2] + rgba[oBot + 2];
    samples += 2;
  }
  for (let y = 0; y < height; y += stepY) {
    const oL = y * width * 4;
    const oR = (y * width + (width - 1)) * 4;
    sumR += rgba[oL] + rgba[oR];
    sumG += rgba[oL + 1] + rgba[oR + 1];
    sumB += rgba[oL + 2] + rgba[oR + 2];
    samples += 2;
  }
  const bgR = sumR / Math.max(1, samples);
  const bgG = sumG / Math.max(1, samples);
  const bgB = sumB / Math.max(1, samples);

  const tol = Math.max(5, Math.min(160, cutout.tolerance));
  const feather = Math.max(0, Math.min(80, cutout.feather));
  const hardCut = tol + feather;
  const hardCutSq = hardCut * hardCut;

  const visited = new Uint8Array(total);
  const keepAlpha = new Float32Array(total);
  keepAlpha.fill(1.0);
  const queue = new Int32Array(total);
  let qHead = 0;
  let qTail = 0;

  const distSqAt = (idx: number): number => {
    const o = idx * 4;
    const dr = rgba[o] - bgR;
    const dg = rgba[o + 1] - bgG;
    const db = rgba[o + 2] - bgB;
    return dr * dr + dg * dg + db * db;
  };

  const enqueue = (idx: number): void => {
    if (visited[idx] === 0 && distSqAt(idx) <= hardCutSq) {
      visited[idx] = 1;
      queue[qTail++] = idx;
    }
  };

  for (let x = 0; x < width; x++) {
    enqueue(x);
    enqueue((height - 1) * width + x);
  }
  for (let y = 1; y < height - 1; y++) {
    enqueue(y * width);
    enqueue(y * width + (width - 1));
  }

  const expandSq = (tol + feather * 0.65) * (tol + feather * 0.65);
  while (qHead < qTail) {
    const idx = queue[qHead++];
    const dSq = distSqAt(idx);
    const d = Math.sqrt(dSq);
    if (d <= tol) {
      keepAlpha[idx] = 0;
    } else if (feather > 0.5 && d < hardCut) {
      keepAlpha[idx] = Math.max(0, Math.min(1, (d - tol) / feather));
    }
    if (dSq <= expandSq) {
      const x = idx % width;
      const y = (idx - x) / width;
      if (x > 0) enqueue(idx - 1);
      if (x + 1 < width) enqueue(idx + 1);
      if (y > 0) enqueue(idx - width);
      if (y + 1 < height) enqueue(idx + width);
    }
  }

  let solidBg: [number, number, number] | null = null;
  const isGradBlue = cutout.backdropMode === 'id_grad_blue';
  if (cutout.backdropMode === 'white') solidBg = [255, 255, 255];
  else if (cutout.backdropMode === 'id_blue') solidBg = [67, 142, 219];
  else if (cutout.backdropMode === 'id_red') solidBg = [217, 45, 32];
  else if (cutout.backdropMode === 'custom') solidBg = parseHexRgbTuple(cutout.customColor);

  for (let idx = 0; idx < total; idx++) {
    const o = idx * 4;
    const origA = rgba[o + 3] / 255;
    const finalA = origA * keepAlpha[idx];
    if (isGradBlue) {
      const yNorm = Math.floor(idx / width) / Math.max(1, height - 1);
      const br = 38 + yNorm * 46;
      const bg = 114 + yNorm * 68;
      const bb = 204 + yNorm * 38;
      const inv = 1 - finalA;
      rgba[o] = Math.round(rgba[o] * finalA + br * inv);
      rgba[o + 1] = Math.round(rgba[o + 1] * finalA + bg * inv);
      rgba[o + 2] = Math.round(rgba[o + 2] * finalA + bb * inv);
      rgba[o + 3] = 255;
    } else if (solidBg) {
      const inv = 1 - finalA;
      rgba[o] = Math.round(rgba[o] * finalA + solidBg[0] * inv);
      rgba[o + 1] = Math.round(rgba[o + 1] * finalA + solidBg[1] * inv);
      rgba[o + 2] = Math.round(rgba[o + 2] * finalA + solidBg[2] * inv);
      rgba[o + 3] = 255;
    } else {
      rgba[o + 3] = Math.round(finalA * 255);
    }
  }
}

function buildGradedBaseCacheKey(
  srcW: number,
  srcH: number,
  photoW: number,
  photoH: number,
  state: PhotoEditState,
  showOriginal: boolean,
  skipCrop: boolean
): string {
  const t = state.transform;
  const a = state.adjustments;
  const cu = state.cutout;
  const cuKey = cu?.enabled
    ? `1:${cu.tolerance}:${cu.feather}:${cu.backdropMode}:${cu.customColor}`
    : '0';
  const c = skipCrop ? 'full' : `${t.crop.x.toFixed(4)},${t.crop.y.toFixed(4)},${t.crop.w.toFixed(4)},${t.crop.h.toFixed(4)}`;
  return `${srcW}x${srcH}|${photoW}x${photoH}|${showOriginal ? 1 : 0}|${t.rotate90}|${t.flipH ? 1 : 0}|${t.flipV ? 1 : 0}|${t.straightenDeg.toFixed(2)}|${c}|${state.filterId}|${state.filterStrength}|${a.exposure}|${a.contrast}|${a.highlights}|${a.shadows}|${a.saturation}|${a.temperature}|${a.tint}|${a.sharpen}|${a.vignette}|cu=${cuKey}`;
}

/**
 * Full WYSIWYG Photo Editor Canvas2D Renderer:
 * 1. Rotate90 + FlipH/V + Straighten (with auto-zoom so rotated corners never show empty wedges)
 * 2. Crop + Resize
 * 3. GPU Filter + Pixel Color Grading (Temperature / Tint / Highlights / Shadows / Sharpen / Vignette)
 * 4. Annotations (all 14 tools including FREE Mosaic & Blur via `renderAnnotationsToContext`)
 * 5. Optional Beautify Frame (gradient card, rounded corners, soft shadow) + Watermark
 */
export function renderPhotoToCanvas(
  targetCanvas: HTMLCanvasElement,
  sourceImg: CanvasImageSource,
  srcW: number,
  srcH: number,
  state: PhotoEditState,
  options: {
    previewMaxEdge?: number;
    showOriginal?: boolean;
    skipCrop?: boolean;
    selectedAnnotationId?: string | null;
    showSelectionChrome?: boolean;
    isolatedExport?: boolean;
  } = {}
): PhotoRenderMetrics {
  const safeSrcW = Math.max(1, Math.round(srcW));
  const safeSrcH = Math.max(1, Math.round(srcH));
  const base = computeTransformedBaseDims(safeSrcW, safeSrcH, state.transform.rotate90);

  const effectiveTransform: PhotoTransform = options.skipCrop
    ? { ...state.transform, crop: { x: 0, y: 0, w: 1, h: 1 }, resizeEnabled: false }
    : state.transform;

  const fullDims = computeCroppedOutputDims(safeSrcW, safeSrcH, effectiveTransform);
  const fullPhotoW = fullDims.width;
  const fullPhotoH = fullDims.height;

  const frameOn = !options.showOriginal && !options.skipCrop && state.frame.enabled;
  const padFull = frameOn ? Math.max(0, Math.min(200, Math.round(state.frame.paddingPx))) : 0;
  const totalFullW = fullPhotoW + padFull * 2;
  const totalFullH = fullPhotoH + padFull * 2;

  let renderScale = 1;
  if (options.previewMaxEdge && options.previewMaxEdge > 0) {
    const longest = Math.max(totalFullW, totalFullH);
    if (longest > options.previewMaxEdge) {
      renderScale = options.previewMaxEdge / longest;
    }
  }

  const outW = Math.max(1, Math.round(totalFullW * renderScale));
  const outH = Math.max(1, Math.round(totalFullH * renderScale));
  const photoW = Math.max(1, Math.round(fullPhotoW * renderScale));
  const photoH = Math.max(1, Math.round(fullPhotoH * renderScale));
  const pad = Math.round(padFull * renderScale);

  if (targetCanvas.width !== outW || targetCanvas.height !== outH) {
    targetCanvas.width = outW;
    targetCanvas.height = outH;
  }
  const ctx = targetCanvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) {
    return { outputWidth: outW, outputHeight: outH, photoX: pad, photoY: pad, photoW, photoH };
  }
  ctx.clearRect(0, 0, outW, outH);

  // Step 1: Render transformed + cropped photo onto a pooled preview work canvas
  // (or an isolated temporary canvas for full-res export so pooled preview RAM never spikes to 48 MB+).
  const isExport = Boolean(options.isolatedExport);
  const work = isExport
    ? (() => {
        const tmp = document.createElement('canvas');
        tmp.width = photoW;
        tmp.height = photoH;
        return tmp;
      })()
    : acquireWorkCanvas(photoW, photoH);

  try {
    const wctx = work.getContext('2d', { willReadFrequently: true });
    if (wctx) {
      wctx.clearRect(0, 0, photoW, photoH);
      const cacheKey = !isExport
        ? buildGradedBaseCacheKey(
            safeSrcW,
            safeSrcH,
            photoW,
            photoH,
            state,
            Boolean(options.showOriginal),
            Boolean(options.skipCrop)
          )
        : '';
      const hitGradedCache =
        !isExport &&
        cachedGradedBaseCanvas !== null &&
        cachedGradedBaseSource === sourceImg &&
        cachedGradedBaseKey === cacheKey &&
        cachedGradedBaseCanvas.width === photoW &&
        cachedGradedBaseCanvas.height === photoH;

      if (hitGradedCache && cachedGradedBaseCanvas) {
        wctx.drawImage(cachedGradedBaseCanvas, 0, 0);
      } else {
        wctx.imageSmoothingEnabled = true;
        wctx.imageSmoothingQuality = 'high';
        if (!options.showOriginal) {
          wctx.filter = buildCanvasFilterString(
            state.adjustments,
            state.filterId,
            state.filterStrength
          );
        }

        const crop = clampCropRect(effectiveTransform.crop);
        // Map normalized crop viewport to work canvas coordinates
        const scaleToWorkX = photoW / (base.width * crop.w);
        const scaleToWorkY = photoH / (base.height * crop.h);

        wctx.save();
        wctx.translate(-crop.x * base.width * scaleToWorkX, -crop.y * base.height * scaleToWorkY);
        wctx.scale(scaleToWorkX, scaleToWorkY);
        wctx.translate(base.width / 2, base.height / 2);

        // Auto-zoom slightly during fine straighten so corners never expose transparent triangles
        const rad = (effectiveTransform.straightenDeg * Math.PI) / 180;
        if (Math.abs(effectiveTransform.straightenDeg) > 0.05) {
          const absSin = Math.abs(Math.sin(rad));
          const absCos = Math.abs(Math.cos(rad));
          const s = Math.max(
            absCos + (base.height / Math.max(1, base.width)) * absSin,
            absCos + (base.width / Math.max(1, base.height)) * absSin
          );
          wctx.scale(s, s);
          wctx.rotate(rad);
        }
        if (effectiveTransform.flipH || effectiveTransform.flipV) {
          wctx.scale(effectiveTransform.flipH ? -1 : 1, effectiveTransform.flipV ? -1 : 1);
        }
        if (effectiveTransform.rotate90 !== 0) {
          wctx.rotate((effectiveTransform.rotate90 * Math.PI) / 180);
        }
        wctx.drawImage(sourceImg, -safeSrcW / 2, -safeSrcH / 2, safeSrcW, safeSrcH);
        wctx.restore();
        wctx.filter = 'none';

        // Step 2: Pixel-level color grading + optional Smart Cutout & ID backdrop replacement
        const needGrade =
          !options.showOriginal &&
          needsPixelGradingPass(state.adjustments, state.filterId, state.filterStrength);
        const needCutout = !options.showOriginal && Boolean(state.cutout?.enabled);
        if (needGrade || needCutout) {
          try {
            const imgData = wctx.getImageData(0, 0, photoW, photoH);
            if (needGrade) {
              applyPixelColorGrading(
                imgData.data,
                photoW,
                photoH,
                state.adjustments,
                state.filterId,
                state.filterStrength
              );
            }
            if (needCutout && state.cutout) {
              applySmartCutoutToRgba(imgData.data, photoW, photoH, state.cutout);
            }
            wctx.putImageData(imgData, 0, 0);
          } catch {
            // Ignore tainted canvas in headless environments
          }
        }

        // Cache color-graded preview base so annotation drawing / dragging skips CPU pixel re-grading
        if (!isExport && typeof document !== 'undefined') {
          if (!cachedGradedBaseCanvas) {
            cachedGradedBaseCanvas = document.createElement('canvas');
          }
          if (cachedGradedBaseCanvas.width !== photoW || cachedGradedBaseCanvas.height !== photoH) {
            cachedGradedBaseCanvas.width = photoW;
            cachedGradedBaseCanvas.height = photoH;
          }
          const cacheCtx = cachedGradedBaseCanvas.getContext('2d');
          if (cacheCtx) {
            cacheCtx.clearRect(0, 0, photoW, photoH);
            cacheCtx.drawImage(work, 0, 0);
            cachedGradedBaseKey = cacheKey;
            cachedGradedBaseSource = sourceImg;
          }
        }
      }

      // Step 3: Render all 14 annotation tools (coordinates are in full-resolution photo pixel space)
      if (!options.showOriginal && !options.skipCrop && state.annotations.length > 0) {
        const dprX = photoW / Math.max(1, fullPhotoW);
        const dprY = photoH / Math.max(1, fullPhotoH);
        renderAnnotationsToContext(
          wctx,
          state.annotations,
          fullPhotoW,
          fullPhotoH,
          dprX,
          options.selectedAnnotationId ?? null,
          Boolean(options.showSelectionChrome),
          dprY
        );
      }
    }

    // Step 4: Composite work canvas onto targetCanvas (with optional beautify gradient card + shadow)
    if (frameOn) {
      const preset =
        PHOTO_FRAME_PRESETS.find((p) => p.id === state.frame.presetId) ?? PHOTO_FRAME_PRESETS[0];
      const angleRad = ((preset.angleDeg - 90) * Math.PI) / 180;
      const gx = Math.cos(angleRad) * outW * 0.5;
      const gy = Math.sin(angleRad) * outH * 0.5;
      const grad = ctx.createLinearGradient(
        outW / 2 - gx,
        outH / 2 - gy,
        outW / 2 + gx,
        outH / 2 + gy
      );
      grad.addColorStop(0, preset.start);
      grad.addColorStop(1, preset.end);
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, outW, outH);

      const radius = Math.min(photoW / 2, photoH / 2, Math.max(0, state.frame.borderRadiusPx * renderScale));
      const shadowAlpha = Math.min(0.65, Math.max(0, (state.frame.shadowStrength / 100) * 0.55));

      if (shadowAlpha > 0.01) {
        ctx.save();
        ctx.shadowColor = `rgba(15, 23, 42, ${shadowAlpha.toFixed(2)})`;
        ctx.shadowBlur = Math.max(6, Math.round(36 * renderScale * (state.frame.shadowStrength / 60)));
        ctx.shadowOffsetY = Math.max(2, Math.round(14 * renderScale));
        ctx.fillStyle = '#000000';
        drawRoundedRectPath(ctx, pad, pad, photoW, photoH, radius);
        ctx.fill();
        ctx.restore();
      }

      ctx.save();
      drawRoundedRectPath(ctx, pad, pad, photoW, photoH, radius);
      ctx.clip();
      ctx.drawImage(work, pad, pad, photoW, photoH);
      ctx.restore();
    } else {
      ctx.drawImage(work, 0, 0, photoW, photoH);
    }
  } finally {
    if (isExport) {
      work.width = 0;
      work.height = 0;
    }
  }

  // Step 5: Optional watermark overlay
  if (!options.showOriginal && !options.skipCrop && state.frame.watermark.enabled) {
    renderWatermarkToContext(ctx, totalFullW, totalFullH, state.frame.watermark, renderScale);
  }

  return {
    outputWidth: outW,
    outputHeight: outH,
    photoX: pad,
    photoY: pad,
    photoW,
    photoH,
  };
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}
