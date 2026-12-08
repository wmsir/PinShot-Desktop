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
  sample: { hex: string; rgb: string; hsl: string },
  format: ColorCopyFormat
): string {
  switch (format) {
    case 'hex_no_hash':
      return sample.hex.replace(/^#/, '');
    case 'rgb':
      return sample.rgb;
    case 'hsl':
      return sample.hsl;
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
