import { describe, expect, it } from 'vitest';
import {
  ID_PHOTO_OUTFIT_OPTIONS,
  applyPortraitBeautyToRgba,
  applySpotHealToRgba,
  computeSkinMaskWeight,
  createDefaultPortraitBeautyConfig,
  drawIdPhotoOutfitOverlay,
  isSkinTonePixel,
  type PortraitBeautyConfig,
} from '../photoBeauty';

function makeSolidRgba(width: number, height: number, r: number, g: number, b: number, a = 255): Uint8ClampedArray {
  const buf = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    const o = i * 4;
    buf[o] = r;
    buf[o + 1] = g;
    buf[o + 2] = b;
    buf[o + 3] = a;
  }
  return buf;
}

function createMockCanvas2dContext() {
  let saveDepth = 0;
  let fillCount = 0;
  let strokeCount = 0;
  let pathCount = 0;

  const ctx = {
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    lineJoin: 'miter' as CanvasLineJoin,
    lineCap: 'butt' as CanvasLineCap,
    save() {
      saveDepth += 1;
    },
    restore() {
      saveDepth -= 1;
    },
    beginPath() {
      pathCount += 1;
    },
    closePath() {},
    moveTo() {},
    lineTo() {},
    quadraticCurveTo() {},
    arc() {},
    fill() {
      fillCount += 1;
    },
    stroke() {
      strokeCount += 1;
    },
    fillRect() {
      fillCount += 1;
    },
  };

  return {
    ctx: ctx as unknown as CanvasRenderingContext2D,
    getSaveDepth: () => saveDepth,
    getFillCount: () => fillCount,
    getStrokeCount: () => strokeCount,
    getPathCount: () => pathCount,
  };
}

describe('photoBeauty portrait retouch, spot heal & ID-photo outfit engine', () => {
  it('classifies skin tones via YCbCr mask while strictly excluding blue/green/gray backgrounds', () => {
    // Typical warm human skin tone
    expect(isSkinTonePixel(216, 166, 138)).toBe(true);
    expect(computeSkinMaskWeight(216, 166, 138)).toBeGreaterThan(0.5);

    // Non-skin ID-photo backgrounds & dark fabric
    expect(isSkinTonePixel(37, 99, 235)).toBe(false); // ID blue backdrop
    expect(isSkinTonePixel(20, 180, 75)).toBe(false); // Green screen
    expect(isSkinTonePixel(245, 245, 248)).toBe(false); // Pure white backdrop
    expect(isSkinTonePixel(18, 22, 30)).toBe(false); // Dark suit
  });

  it('smooths & brightens skin pixels while keeping non-skin background pixels 100% untouched', () => {
    const w = 16;
    const h = 16;
    // Left half: ID blue backdrop (#2563EB); Right half: noisy skin region
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const o = (y * w + x) * 4;
        if (x < 8) {
          rgba[o] = 37;
          rgba[o + 1] = 99;
          rgba[o + 2] = 235;
          rgba[o + 3] = 255;
        } else {
          const jitter = (x + y) % 2 === 0 ? 10 : -10;
          rgba[o] = 210 + jitter;
          rgba[o + 1] = 158 + jitter;
          rgba[o + 2] = 132 + jitter;
          rgba[o + 3] = 255;
        }
      }
    }

    const before = new Uint8ClampedArray(rgba);
    const cfg: PortraitBeautyConfig = {
      ...createDefaultPortraitBeautyConfig(),
      smooth: 80,
      whiten: 45,
      rosy: 35,
    };
    applyPortraitBeautyToRgba(rgba, w, h, cfg);

    // Every single blue background pixel (x < 8) must remain bit-for-bit unchanged
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < 8; x++) {
        const o = (y * w + x) * 4;
        expect([rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]).toEqual([37, 99, 235, 255]);
      }
    }

    // Center skin region should have lower alternating variance (smoothed) and higher mean red/luma
    const sampleA = (8 * w + 11) * 4;
    const sampleB = (8 * w + 12) * 4;
    const beforeDiff = Math.abs(before[sampleA] - before[sampleB]);
    const afterDiff = Math.abs(rgba[sampleA] - rgba[sampleB]);
    expect(afterDiff).toBeLessThan(beforeDiff);
    expect(rgba[sampleA]).toBeGreaterThan(before[sampleA] - 5);
    expect(rgba[sampleB]).toBeGreaterThan(before[sampleB]);
  });

  it('acts as a strict no-op when all portrait beauty sliders are zero', () => {
    const rgba = makeSolidRgba(8, 8, 214, 162, 136);
    const snapshot = new Uint8ClampedArray(rgba);
    applyPortraitBeautyToRgba(rgba, 8, 8, createDefaultPortraitBeautyConfig());
    expect(Array.from(rgba)).toEqual(Array.from(snapshot));
  });

  it('removes a dark blemish cleanly via circular perimeter interpolation while leaving outer pixels untouched', () => {
    const w = 24;
    const h = 24;
    const rgba = makeSolidRgba(w, h, 215, 168, 142);

    // Place a dark blemish at center (12, 12)
    for (let y = 10; y <= 14; y++) {
      for (let x = 10; x <= 14; x++) {
        const o = (y * w + x) * 4;
        rgba[o] = 60;
        rgba[o + 1] = 42;
        rgba[o + 2] = 36;
      }
    }
    // Distinct marker pixel well outside the heal circle
    const cornerOff = (1 * w + 1) * 4;
    rgba[cornerOff] = 12;
    rgba[cornerOff + 1] = 34;
    rgba[cornerOff + 2] = 56;

    applySpotHealToRgba(rgba, w, h, { x: 12, y: 12, radius: 5 });

    const centerOff = (12 * w + 12) * 4;
    expect(rgba[centerOff]).toBeGreaterThan(195);
    expect(rgba[centerOff + 1]).toBeGreaterThan(150);
    expect(rgba[centerOff + 2]).toBeGreaterThan(128);

    // Outer pixel untouched
    expect([rgba[cornerOff], rgba[cornerOff + 1], rgba[cornerOff + 2]]).toEqual([12, 34, 56]);
  });

  it('renders every ID-photo formal attire preset cleanly with balanced save/restore and skips none', () => {
    expect(ID_PHOTO_OUTFIT_OPTIONS.map((o) => o.id)).toEqual([
      'none',
      'suit_dark',
      'shirt_white',
      'blazer_navy',
    ]);

    const noneMock = createMockCanvas2dContext();
    drawIdPhotoOutfitOverlay(noneMock.ctx, 400, 560, 'none');
    expect(noneMock.getFillCount()).toBe(0);
    expect(noneMock.getSaveDepth()).toBe(0);

    for (const preset of ['suit_dark', 'shirt_white', 'blazer_navy'] as const) {
      const m = createMockCanvas2dContext();
      drawIdPhotoOutfitOverlay(m.ctx, 400, 560, preset);
      expect(m.getSaveDepth()).toBe(0);
      expect(m.getFillCount()).toBeGreaterThanOrEqual(4);
      expect(m.getPathCount()).toBeGreaterThanOrEqual(4);
    }
  });
});
