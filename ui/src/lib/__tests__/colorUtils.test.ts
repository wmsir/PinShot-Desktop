import { describe, expect, it } from 'vitest';
import {
  computeWcagContrast,
  formatColorValue,
  formatRgbSample,
  formatSwatchesAsCss,
  formatSwatchesAsJson,
  generateTintShadeScale,
  nearestTailwindColor,
  relativeLuminance,
} from '../colorUtils';
import type { ColorSwatchItem } from '../types';

describe('colorUtils — v1.0.5 Eyedropper & Swatch Studio helpers', () => {
  it('formats colors cleanly across hex, hex_no_hash, rgb, and hsl', () => {
    const sample = formatRgbSample(8, 80, 224);
    expect(formatColorValue(sample, 'hex')).toBe('#0850E0');
    expect(formatColorValue(sample, 'hex_no_hash')).toBe('0850E0');
    expect(formatColorValue(sample, 'rgb')).toBe('rgb(8, 80, 224)');
    expect(formatColorValue(sample, 'hsl')).toMatch(/^hsl\(\d+, \d+%, \d+%\)$/);
  });

  it('computes accurate WCAG 2.1 contrast levels and preferred foreground text', () => {
    const black = computeWcagContrast(0, 0, 0);
    expect(black.onWhite).toBe(21);
    expect(black.onBlack).toBe(1);
    expect(black.whiteLevel).toBe('AAA');
    expect(black.blackLevel).toBe('FAIL');
    expect(black.preferredText).toBe('#FFFFFF');

    const white = computeWcagContrast(255, 255, 255);
    expect(white.onWhite).toBe(1);
    expect(white.onBlack).toBe(21);
    expect(white.whiteLevel).toBe('FAIL');
    expect(white.blackLevel).toBe('AAA');
    expect(white.preferredText).toBe('#0F172A');

    const brandBlue = computeWcagContrast(8, 80, 224);
    expect(brandBlue.onWhite).toBeGreaterThanOrEqual(4.5);
    expect(brandBlue.whiteLevel === 'AA' || brandBlue.whiteLevel === 'AAA').toBe(true);
    expect(brandBlue.preferredText).toBe('#FFFFFF');
  });

  it('generates a monotonic 5-step tint/shade scale centered on the exact original color', () => {
    const scale = generateTintShadeScale(37, 99, 235);
    expect(scale.map((s) => s.label)).toEqual(['+40%', '+20%', '原色', '-20%', '-40%']);
    expect(scale[2].hex).toBe('#2563EB');

    const lums = scale.map((s) => relativeLuminance(s.hex));
    for (let i = 1; i < lums.length; i += 1) {
      expect(lums[i]).toBeLessThanOrEqual(lums[i - 1]);
    }
  });

  it('exports swatches into valid CSS custom properties and JSON arrays', () => {
    const items: ColorSwatchItem[] = [
      { id: 'c1', hex: '#0850E0', rgb: 'rgb(8, 80, 224)', hsl: 'hsl(220, 93%, 45%)', createdAt: 1 },
      { id: 'c2', hex: '#10B981', rgb: 'rgb(16, 185, 129)', hsl: 'hsl(160, 84%, 39%)', createdAt: 2 },
    ];
    const css = formatSwatchesAsCss(items);
    expect(css).toContain(':root {');
    expect(css).toContain('--pinshot-color-1: #0850E0;');
    expect(css).toContain('--pinshot-color-2: #10B981;');

    const parsed = JSON.parse(formatSwatchesAsJson(items)) as Array<{
      hex: string;
      hexNoHash: string;
      rgb: string;
      hsl: string;
    }>;
    expect(parsed).toHaveLength(2);
    expect(parsed[0]).toEqual({
      hex: '#0850E0',
      hexNoHash: '0850E0',
      rgb: 'rgb(8, 80, 224)',
      hsl: 'hsl(220, 93%, 45%)',
    });
  });

  it('maps RGB samples to nearest Tailwind CSS tokens and falls back to arbitrary bg-[#HEX]', () => {
    const sky = nearestTailwindColor(56, 189, 248);
    expect(sky.token).toBe('sky-400');
    expect(sky.exact).toBe(true);

    const slate = nearestTailwindColor(15, 23, 42);
    expect(slate.token).toBe('slate-900');

    const custom = nearestTailwindColor(123, 45, 67);
    expect(custom.token).toBe('bg-[#7B2D43]');

    const sample = formatRgbSample(56, 189, 248);
    expect(formatColorValue(sample, 'tailwind')).toBe('sky-400');
  });
});
