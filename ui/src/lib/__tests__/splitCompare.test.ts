import { describe, expect, it } from 'vitest';
import {
  clampCompareZoom,
  clampCurtainPercent,
  computeCompareFitScale,
  computeRgbaPixelDiff,
} from '../splitCompare';

describe('splitCompare utilities', () => {
  it('clamps curtain percentages and zoom safely', () => {
    expect(clampCurtainPercent(-12)).toBe(0);
    expect(clampCurtainPercent(145)).toBe(100);
    expect(clampCurtainPercent(37.456)).toBe(37.46);
    expect(clampCurtainPercent(Number.NaN)).toBe(50);

    expect(clampCompareZoom(0.01)).toBe(0.25);
    expect(clampCompareZoom(20)).toBe(8);
    expect(clampCompareZoom(1.5)).toBe(1.5);
  });

  it('computes fit scale without upscaling small screenshots above 100%', () => {
    expect(computeCompareFitScale(400, 300, 1200, 800)).toBe(1);
    expect(computeCompareFitScale(2000, 1000, 1032, 600, 32)).toBe(0.5);
  });

  it('highlights pixel mismatches while honoring anti-aliasing tolerance', () => {
    // 2x1 RGBA buffers: pixel 0 differs by 4 (within tol=12), pixel 1 differs by 180 (mismatch!)
    const a = new Uint8ClampedArray([
      100, 100, 100, 255,
      20, 20, 20, 255,
    ]);
    const b = new Uint8ClampedArray([
      104, 100, 98, 255,
      200, 20, 20, 255,
    ]);

    const res = computeRgbaPixelDiff(a, b, 2, 1, 12);
    expect(res.totalPixels).toBe(2);
    expect(res.diffPixels).toBe(1);
    expect(res.diffRatioPercent).toBe(50);
    // Pixel 0 dimmed grayscale (R === G === B)
    expect(res.output[0]).toBe(res.output[1]);
    expect(res.output[1]).toBe(res.output[2]);
    // Pixel 1 highlighted vivid crimson (R >> G)
    expect(res.output[4]).toBeGreaterThan(200);
    expect(res.output[5]).toBeLessThan(80);

    // Identical buffers produce 0% diff
    const zero = computeRgbaPixelDiff(a, a, 2, 1, 0);
    expect(zero.diffPixels).toBe(0);
    expect(zero.diffRatioPercent).toBe(0);
  });
});
