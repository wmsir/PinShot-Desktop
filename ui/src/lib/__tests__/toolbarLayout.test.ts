import { describe, expect, it } from 'vitest';
import {
  applyAspectRatioToRect,
  aspectRatioPresetToNumber,
  computeFloatingToolbarPosition,
  computeLoupeBlitRects,
  computeLoupePosition,
} from '../toolbarLayout';

describe('toolbarLayout', () => {
  it('places toolbar below selection when vertical room exists and clamps horizontal edges', () => {
    const pos = computeFloatingToolbarPosition(
      { x: 100, y: 100, width: 400, height: 220 },
      760,
      80,
      1920,
      1080
    );
    expect(pos.docked).toBe('below');
    expect(pos.y).toBe(330);
    expect(pos.x).toBeGreaterThanOrEqual(12);
    expect(pos.x + 760).toBeLessThanOrEqual(1920 - 12);
  });

  it('flips toolbar above selection when near bottom viewport edge', () => {
    const pos = computeFloatingToolbarPosition(
      { x: 400, y: 780, width: 400, height: 260 },
      760,
      80,
      1920,
      1080
    );
    expect(pos.docked).toBe('above');
    expect(pos.y).toBe(690);
  });

  it('docks bottom-center cleanly on fullscreen selection', () => {
    const pos = computeFloatingToolbarPosition(
      { x: 0, y: 0, width: 1920, height: 1080 },
      860,
      82,
      1920,
      1080
    );
    expect(pos.docked).toBe('bottom-center');
    expect(pos.x).toBe(Math.round((1920 - 860) / 2));
    expect(pos.y + 82).toBeLessThan(1080);
  });

  it('flips magnifier loupe away from bottom-right screen edge', () => {
    const pos = computeLoupePosition(1880, 1040, 196, 224, 1920, 1080);
    expect(pos.x + 196).toBeLessThanOrEqual(1920 - 10);
    expect(pos.y + 224).toBeLessThanOrEqual(1080 - 10);
  });

  it('computeLoupeBlitRects clamps Safari/WKWebView source coordinates cleanly at all 4 screen edges', () => {
    // Top-left corner (0, 0): must never emit negative sx/sy and must shift dx/dy to keep center aligned
    const tl = computeLoupeBlitRects(0, 0, 1920, 1080, 11, 148);
    expect(tl.empty).toBe(false);
    expect(tl.sx).toBe(0);
    expect(tl.sy).toBe(0);
    expect(tl.sw).toBe(6);
    expect(tl.sh).toBe(6);
    expect(tl.dx).toBeCloseTo((5 * 148) / 11, 5);
    expect(tl.dy).toBeCloseTo((5 * 148) / 11, 5);

    // Bottom-right corner (1919, 1079): sx + sw <= 1920 and sy + sh <= 1080
    const br = computeLoupeBlitRects(1919, 1079, 1920, 1080, 11, 148);
    expect(br.empty).toBe(false);
    expect(br.sx + br.sw).toBeLessThanOrEqual(1920);
    expect(br.sy + br.sh).toBeLessThanOrEqual(1080);
    expect(br.dx).toBe(0);
    expect(br.dy).toBe(0);

    // Center pixel: full 11x11 sample fills 148x148 square
    const mid = computeLoupeBlitRects(500, 400, 1920, 1080, 11, 148);
    expect(mid).toMatchObject({ empty: false, sx: 495, sy: 395, sw: 11, sh: 11, dx: 0, dy: 0, dw: 148, dh: 148 });
  });

  it('applyAspectRatioToRect locks selection ratio immediately and stays inside viewport', () => {
    const locked = applyAspectRatioToRect({ x: 100, y: 100, width: 320, height: 300 }, 16 / 9, 1920, 1080);
    expect(locked.width).toBe(320);
    expect(locked.height).toBe(180);
    expect(locked.x).toBeGreaterThanOrEqual(0);
    expect(locked.y).toBeGreaterThanOrEqual(0);
    expect(locked.x + locked.width).toBeLessThanOrEqual(1920);
    expect(locked.y + locked.height).toBeLessThanOrEqual(1080);
  });

  it('aspectRatioPresetToNumber resolves portrait 3:4, 9:16, landscape presets, and free', () => {
    expect(aspectRatioPresetToNumber('free')).toBeNull();
    expect(aspectRatioPresetToNumber('16:9')).toBeCloseTo(16 / 9, 5);
    expect(aspectRatioPresetToNumber('4:3')).toBeCloseTo(4 / 3, 5);
    expect(aspectRatioPresetToNumber('1:1')).toBe(1);
    expect(aspectRatioPresetToNumber('3:4')).toBeCloseTo(0.75, 5);
    expect(aspectRatioPresetToNumber('9:16')).toBeCloseTo(9 / 16, 5);

    const portrait = applyAspectRatioToRect({ x: 300, y: 100, width: 360, height: 360 }, 9 / 16, 1920, 1080);
    expect(portrait.width).toBe(360);
    expect(portrait.height).toBe(640);
  });
});
