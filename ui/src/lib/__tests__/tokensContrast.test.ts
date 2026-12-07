import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrastRatio } from '../colorUtils';

function extractTokens(css: string, selector: string): Record<string, string> {
  const idx = css.indexOf(selector);
  expect(idx).toBeGreaterThanOrEqual(0);
  const start = css.indexOf('{', idx);
  const end = css.indexOf('}', start);
  const block = css.slice(start + 1, end);
  const map: Record<string, string> = {};
  for (const match of block.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    map[match[1]] = match[2].trim();
  }
  return map;
}

describe('tokens.css WCAG AA contrast parity', () => {
  const css = readFileSync(resolve(__dirname, '../styles/tokens.css'), 'utf8');
  const light = extractTokens(css, "[data-theme='light']");
  const dark = extractTokens(css, "[data-theme='dark']");

  it('maintains 1:1 semantic key parity between Light and Dark themes', () => {
    const lightKeys = Object.keys(light).filter((k) => !k.startsWith('--radius') && !k.startsWith('--font')).sort();
    const darkKeys = Object.keys(dark).sort();
    expect(darkKeys).toEqual(lightKeys);
  });

  it('satisfies WCAG AA (>= 4.5:1) contrast on all text/surface and primary button pairs in both themes', () => {
    // Light theme checks
    expect(contrastRatio(light['--text-primary'], light['--bg-card'])).toBeGreaterThanOrEqual(10);
    expect(contrastRatio(light['--text-secondary'], light['--bg-card'])).toBeGreaterThanOrEqual(7);
    expect(contrastRatio(light['--text-muted'], light['--bg-card'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(light['--text-muted'], light['--bg-canvas'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(light['--text-on-brand'], light['--brand-primary'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(light['--brand-text'], light['--bg-card'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(light['--pro-badge-text'], light['--pro-badge-bg'])).toBeGreaterThanOrEqual(5.6);

    // Dark theme checks
    expect(contrastRatio(dark['--text-primary'], dark['--bg-card'])).toBeGreaterThanOrEqual(10);
    expect(contrastRatio(dark['--text-secondary'], dark['--bg-card'])).toBeGreaterThanOrEqual(8);
    expect(contrastRatio(dark['--text-muted'], dark['--bg-card'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(dark['--text-muted'], dark['--bg-canvas'])).toBeGreaterThanOrEqual(5.6);
    expect(contrastRatio(dark['--text-on-brand'], dark['--brand-primary'])).toBeGreaterThanOrEqual(5.0);
    expect(contrastRatio(dark['--brand-text'], dark['--bg-card'])).toBeGreaterThanOrEqual(5.6);
  });
});
