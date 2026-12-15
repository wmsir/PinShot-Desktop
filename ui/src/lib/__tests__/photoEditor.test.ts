import { describe, expect, it } from 'vitest';
import {
  CROP_ASPECT_OPTIONS,
  PHOTO_FILTER_PRESETS,
  PhotoHistoryStack,
  applyPixelColorGrading,
  buildCanvasFilterString,
  clampCropRect,
  computeCroppedOutputDims,
  computeTransformedBaseDims,
  createDefaultAdjustments,
  createDefaultPhotoEditState,
  fitCropRectToAspect,
  needsPixelGradingPass,
} from '../photoEditor';

describe('photoEditor non-destructive photo editing engine', () => {
  it('computes rotated base dimensions, aspect-locked crops, and resized output accurately', () => {
    expect(computeTransformedBaseDims(4000, 3000, 0)).toEqual({ width: 4000, height: 3000 });
    expect(computeTransformedBaseDims(4000, 3000, 90)).toEqual({ width: 3000, height: 4000 });
    expect(computeTransformedBaseDims(4000, 3000, 180)).toEqual({ width: 4000, height: 3000 });
    expect(computeTransformedBaseDims(4000, 3000, 270)).toEqual({ width: 3000, height: 4000 });

    const square = fitCropRectToAspect(4000, 2000, '1:1');
    expect(square.w).toBeCloseTo(0.5, 4);
    expect(square.h).toBeCloseTo(1, 4);
    expect(square.x).toBeCloseTo(0.25, 4);

    const vertical = fitCropRectToAspect(1000, 2000, '16:9');
    expect(vertical.w).toBeCloseTo(1, 4);
    expect(vertical.h).toBeLessThan(0.5);

    const state = createDefaultPhotoEditState(4000, 3000);
    state.transform.rotate90 = 90;
    state.transform.crop = clampCropRect({ x: 0.1, y: 0.1, w: 0.5, h: 0.5 });
    expect(computeCroppedOutputDims(4000, 3000, state.transform)).toEqual({
      width: 1500,
      height: 2000,
      cropW: 1500,
      cropH: 2000,
    });

    state.transform.resizeEnabled = true;
    state.transform.resizeWidth = 1080;
    state.transform.resizeHeight = 1440;
    expect(computeCroppedOutputDims(4000, 3000, state.transform).width).toBe(1080);
    expect(CROP_ASPECT_OPTIONS.length).toBeGreaterThanOrEqual(9);
    expect(PHOTO_FILTER_PRESETS.length).toBe(12);
  });

  it('builds GPU filter strings and applies pixel-level temperature, shadows, vignette, and sharpen', () => {
    const def = createDefaultAdjustments();
    expect(buildCanvasFilterString(def, 'none', 100)).toBe('none');
    expect(needsPixelGradingPass(def, 'none', 100)).toBe(false);

    const warmFilter = buildCanvasFilterString({ ...def, contrast: 20, blur: 2 }, 'mono', 100);
    expect(warmFilter).toContain('contrast(');
    expect(warmFilter).toContain('grayscale(1.000)');
    expect(warmFilter).toContain('blur(2.0px)');

    // 4x4 mid-gray RGBA buffer -> warming should increase R and decrease B
    const rgba = new Uint8ClampedArray(4 * 4 * 4);
    for (let i = 0; i < rgba.length; i += 4) {
      rgba[i] = 128;
      rgba[i + 1] = 128;
      rgba[i + 2] = 128;
      rgba[i + 3] = 255;
    }
    const warmAdj = { ...def, temperature: 60, shadows: 30, vignette: 40, sharpen: 30 };
    expect(needsPixelGradingPass(warmAdj, 'none', 100)).toBe(true);
    applyPixelColorGrading(rgba, 4, 4, warmAdj, 'none', 100);
    // Center pixel (2, 2)
    const centerOff = (2 * 4 + 2) * 4;
    expect(rgba[centerOff]).toBeGreaterThan(rgba[centerOff + 2]);
    // Corner pixel (0, 0) darker than center due to vignette
    expect(rgba[0]).toBeLessThan(rgba[centerOff]);
  });

  it('maintains bounded Undo / Redo snapshots cleanly without mutation aliasing', () => {
    const stack = new PhotoHistoryStack(3);
    const s0 = createDefaultPhotoEditState(800, 600);
    const s1 = createDefaultPhotoEditState(800, 600);
    s1.adjustments.exposure = 25;
    const s2 = createDefaultPhotoEditState(800, 600);
    s2.adjustments.exposure = 50;

    expect(stack.canUndo()).toBe(false);
    stack.push(s0);
    stack.push(s1);
    expect(stack.canUndo()).toBe(true);

    const undone1 = stack.undo(s2);
    expect(undone1?.adjustments.exposure).toBe(25);
    expect(stack.canRedo()).toBe(true);

    const undone2 = stack.undo(undone1!);
    expect(undone2?.adjustments.exposure).toBe(0);

    const redone = stack.redo(undone2!);
    expect(redone?.adjustments.exposure).toBe(25);
  });
});
