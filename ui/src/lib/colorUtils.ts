/**
 * Color formatting, palette scale, export, and WCAG 2.1 contrast calculation utilities.
 */

import type { ColorCopyFormat, ColorSwatchItem } from './types';

export interface FormattedColor {
  r: number;
  g: number;
  b: number;
  hex: string;
  rgb: string;
  hsl: string;
  tailwind: string;
}

export interface TailwindColorMatch {
  token: string;
  className: string;
  hex: string;
  exact: boolean;
}

const TAILWIND_PALETTE: ReadonlyArray<readonly [string, number, number, number]> = [
  ['white', 255, 255, 255],
  ['black', 0, 0, 0],
  ['slate-50', 248, 250, 252],
  ['slate-100', 241, 245, 249],
  ['slate-200', 226, 232, 240],
  ['slate-300', 203, 213, 225],
  ['slate-400', 148, 163, 184],
  ['slate-500', 100, 116, 139],
  ['slate-600', 71, 85, 105],
  ['slate-700', 51, 65, 85],
  ['slate-800', 30, 41, 59],
  ['slate-900', 15, 23, 42],
  ['slate-950', 2, 6, 23],
  ['gray-200', 229, 231, 235],
  ['gray-500', 107, 114, 128],
  ['gray-800', 31, 41, 55],
  ['red-400', 248, 113, 113],
  ['red-500', 239, 68, 68],
  ['red-600', 220, 38, 38],
  ['orange-400', 251, 146, 60],
  ['orange-500', 249, 115, 22],
  ['amber-400', 251, 191, 36],
  ['amber-500', 245, 158, 11],
  ['yellow-400', 250, 204, 21],
  ['lime-500', 132, 204, 22],
  ['green-500', 34, 197, 94],
  ['emerald-400', 52, 211, 153],
  ['emerald-500', 16, 185, 129],
  ['teal-500', 20, 184, 166],
  ['cyan-400', 34, 211, 238],
  ['cyan-500', 6, 182, 212],
  ['sky-400', 56, 189, 248],
  ['sky-500', 14, 165, 233],
  ['blue-500', 59, 130, 246],
  ['blue-600', 37, 99, 235],
  ['indigo-500', 99, 102, 241],
  ['indigo-600', 79, 70, 229],
  ['violet-500', 139, 92, 246],
  ['purple-500', 168, 85, 247],
  ['fuchsia-500', 217, 70, 239],
  ['pink-500', 236, 72, 153],
  ['rose-500', 244, 63, 94],
];

export function nearestTailwindColor(r: number, g: number, b: number): TailwindColorMatch {
  const cr = clampByte(r);
  const cg = clampByte(g);
  const cb = clampByte(b);
  let best = TAILWIND_PALETTE[0];
  let bestDist = Number.POSITIVE_INFINITY;
  for (const item of TAILWIND_PALETTE) {
    const dr = cr - item[1];
    const dg = cg - item[2];
    const db = cb - item[3];
    const dist = dr * dr + dg * dg + db * db;
    if (dist < bestDist) {
      bestDist = dist;
      best = item;
    }
  }
  const hex = rgbToHex(cr, cg, cb);
  if (bestDist <= 1800) {
    return {
      token: best[0],
      className: `bg-${best[0]}`,
      hex: rgbToHex(best[1], best[2], best[3]),
      exact: bestDist === 0,
    };
  }
  return {
    token: `bg-[${hex}]`,
    className: `bg-[${hex}]`,
    hex,
    exact: false,
  };
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

export function rgbToHex(r: number, g: number, b: number): string {
  const rr = clampByte(r).toString(16).padStart(2, '0');
  const gg = clampByte(g).toString(16).padStart(2, '0');
  const bb = clampByte(b).toString(16).padStart(2, '0');
  return `#${rr}${gg}${bb}`.toUpperCase();
}

export function rgbToHslString(r: number, g: number, b: number): string {
  const rn = clampByte(r) / 255;
  const gn = clampByte(g) / 255;
  const bn = clampByte(b) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const delta = max - min;
  const l = (max + min) / 2;

  let h = 0;
  let s = 0;
  if (delta > 0.0001) {
    s = delta / (1 - Math.abs(2 * l - 1));
    if (max === rn) {
      h = 60 * (((gn - bn) / delta) % 6);
    } else if (max === gn) {
      h = 60 * ((bn - rn) / delta + 2);
    } else {
      h = 60 * ((rn - gn) / delta + 4);
    }
    if (h < 0) h += 360;
  }

  return `hsl(${Math.round(h)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)`;
}

export function formatRgbSample(r: number, g: number, b: number): FormattedColor {
  const cr = clampByte(r);
  const cg = clampByte(g);
  const cb = clampByte(b);
  return {
    r: cr,
    g: cg,
    b: cb,
    hex: rgbToHex(cr, cg, cb),
    rgb: `rgb(${cr}, ${cg}, ${cb})`,
    hsl: rgbToHslString(cr, cg, cb),
    tailwind: nearestTailwindColor(cr, cg, cb).token,
  };
}

export function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace('#', '');
  if (clean.length === 3) {
    return [
      parseInt(clean[0] + clean[0], 16),
      parseInt(clean[1] + clean[1], 16),
      parseInt(clean[2] + clean[2], 16),
    ];
  }
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

export function relativeLuminance(hex: string): number {
  const [r, g, b] = parseHexRgb(hex);
  const channel = (v: number): number => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

export function contrastRatio(hexA: string, hexB: string): number {
  const l1 = relativeLuminance(hexA);
  const l2 = relativeLuminance(hexB);
  const bright = Math.max(l1, l2);
  const dark = Math.min(l1, l2);
  return (bright + 0.05) / (dark + 0.05);
}

export function formatColorValue(
  sample: { hex: string; rgb: string; hsl: string; tailwind?: string },
  format: ColorCopyFormat
): string {
  switch (format) {
    case 'hex_no_hash':
      return sample.hex.replace(/^#/, '');
    case 'rgb':
      return sample.rgb;
    case 'hsl':
      return sample.hsl;
    case 'tailwind': {
      if (sample.tailwind && sample.tailwind.trim().length > 0) {
        return sample.tailwind;
      }
      const [r, g, b] = parseHexRgb(sample.hex);
      return nearestTailwindColor(r, g, b).token;
    }
    case 'hex':
    default:
      return sample.hex;
  }
}

export type WcagLevel = 'AAA' | 'AA' | 'FAIL';

export interface WcagContrastResult {
  onWhite: number;
  onBlack: number;
  preferredText: '#FFFFFF' | '#0F172A';
  whiteLevel: WcagLevel;
  blackLevel: WcagLevel;
}

function classifyWcag(ratio: number): WcagLevel {
  if (ratio >= 7.0) return 'AAA';
  if (ratio >= 4.5) return 'AA';
  return 'FAIL';
}

export function computeWcagContrast(r: number, g: number, b: number): WcagContrastResult {
  const hex = rgbToHex(r, g, b);
  const onWhite = Math.round(contrastRatio(hex, '#FFFFFF') * 100) / 100;
  const onBlack = Math.round(contrastRatio(hex, '#000000') * 100) / 100;
  return {
    onWhite,
    onBlack,
    preferredText: onWhite >= onBlack ? '#FFFFFF' : '#0F172A',
    whiteLevel: classifyWcag(onWhite),
    blackLevel: classifyWcag(onBlack),
  };
}

export interface TintShadeStep {
  label: string;
  hex: string;
}

export function generateTintShadeScale(r: number, g: number, b: number): TintShadeStep[] {
  const cr = clampByte(r);
  const cg = clampByte(g);
  const cb = clampByte(b);
  const mixWhite = (factor: number): string =>
    rgbToHex(
      cr + (255 - cr) * factor,
      cg + (255 - cg) * factor,
      cb + (255 - cb) * factor
    );
  const mixBlack = (factor: number): string =>
    rgbToHex(cr * (1 - factor), cg * (1 - factor), cb * (1 - factor));

  return [
    { label: '+40%', hex: mixWhite(0.4) },
    { label: '+20%', hex: mixWhite(0.2) },
    { label: '原色', hex: rgbToHex(cr, cg, cb) },
    { label: '-20%', hex: mixBlack(0.2) },
    { label: '-40%', hex: mixBlack(0.4) },
  ];
}

export function formatSwatchesAsCss(swatches: readonly ColorSwatchItem[]): string {
  const lines = swatches.map(
    (sw, idx) => `  --pinshot-color-${idx + 1}: ${sw.hex}; /* ${sw.rgb} | ${sw.hsl} */`
  );
  return `:root {\n${lines.join('\n')}\n}`;
}

export function formatSwatchesAsJson(swatches: readonly ColorSwatchItem[]): string {
  const exported = swatches.map((sw) => ({
    hex: sw.hex,
    hexNoHash: sw.hex.replace(/^#/, ''),
    rgb: sw.rgb,
    hsl: sw.hsl,
  }));
  return JSON.stringify(exported, null, 2);
}
