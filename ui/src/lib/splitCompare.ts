/**
 * Pure geometry and pixel-diff utilities for 瞬贴 PinShot Dual-Image Split & Curtain Compare.
 */

export interface PixelDiffResult {
  output: Uint8ClampedArray;
  diffPixels: number;
  totalPixels: number;
  diffRatioPercent: number;
}

export function clampCurtainPercent(pct: number): number {
  if (!Number.isFinite(pct)) return 50;
  return Math.max(0, Math.min(100, Number(pct.toFixed(2))));
}

export function clampCompareZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return 1;
  return Math.max(0.25, Math.min(8, Number(zoom.toFixed(3))));
}

export function computeCompareFitScale(
  imgW: number,
  imgH: number,
  viewW: number,
  viewH: number,
  padding: number = 32
): number {
  if (imgW <= 0 || imgH <= 0 || viewW <= padding || viewH <= padding) {
    return 1;
  }
  const sx = (viewW - padding) / imgW;
  const sy = (viewH - padding) / imgH;
  return clampCompareZoom(Math.min(1, sx, sy));
}

/**
 * Computes a high-contrast pixel-diff visualization between two RGBA buffers of identical
 * dimensions `(width x height)`:
 * - Unchanged pixels (max channel delta <= `tolerance`) are dimmed to neutral grayscale.
 * - Changed pixels glow in vivid crimson (`#F43F5E`) scaled by delta magnitude.
 */
export function computeRgbaPixelDiff(
  a: Uint8ClampedArray,
  b: Uint8ClampedArray,
  width: number,
  height: number,
  tolerance: number = 12
): PixelDiffResult {
  const totalPixels = Math.max(0, Math.floor(width) * Math.floor(height));
  const byteLen = totalPixels * 4;
  const output = new Uint8ClampedArray(byteLen);
  if (totalPixels === 0) {
    return { output, diffPixels: 0, totalPixels: 0, diffRatioPercent: 0 };
  }

  const tol = Math.max(0, Math.min(255, Math.round(tolerance)));
  let diffPixels = 0;

  for (let i = 0; i < byteLen; i += 4) {
    const ar = a[i] ?? 0;
    const ag = a[i + 1] ?? 0;
    const ab = a[i + 2] ?? 0;
    const aa = a[i + 3] ?? 255;

    const br = b[i] ?? 0;
    const bg = b[i + 1] ?? 0;
    const bb = b[i + 2] ?? 0;
    const ba = b[i + 3] ?? 255;

    const dr = Math.abs(ar - br);
    const dg = Math.abs(ag - bg);
    const db = Math.abs(ab - bb);
    const da = Math.abs(aa - ba);
    const maxDelta = Math.max(dr, dg, db, da);

    if (maxDelta > tol) {
      diffPixels += 1;
      const intensity = Math.min(1, 0.55 + (maxDelta / 255) * 0.45);
      output[i] = Math.round(244 * intensity + 11);
      output[i + 1] = Math.round(63 * (1 - intensity * 0.35));
      output[i + 2] = Math.round(94 * intensity + 12);
      output[i + 3] = 255;
    } else {
      const luma = Math.round((ar * 0.299 + ag * 0.587 + ab * 0.114) * 0.42 + 18);
      output[i] = luma;
      output[i + 1] = luma;
      output[i + 2] = luma;
      output[i + 3] = 255;
    }
  }

  const diffRatioPercent = Number(((diffPixels / totalPixels) * 100).toFixed(2));
  return { output, diffPixels, totalPixels, diffRatioPercent };
}
