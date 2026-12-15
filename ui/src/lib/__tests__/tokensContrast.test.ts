import { readdirSync, readFileSync, statSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrastRatio } from '../colorUtils';

function walkSourceFiles(dir: string, exts: string[]): string[] {
  const results: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = resolve(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      results.push(...walkSourceFiles(full, exts));
    } else if (exts.some((ext) => entry.endsWith(ext))) {
      results.push(full);
    }
  }
  return results;
}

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

describe('tokens.css WCAG AA contrast parity & design token integrity', () => {
  const uiSrcRoot = resolve(__dirname, '../..');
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

  it('guarantees zero undefined CSS custom properties (var(--...)) across all UI files', () => {
    const globalTokens = new Set(Array.from(css.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g), (m) => m[1]));
    const files = walkSourceFiles(uiSrcRoot, ['.svelte', '.css']);
    const violations: string[] = [];

    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      const localDefs = new Set(Array.from(content.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g), (m) => m[1]));
      for (const m of content.matchAll(/var\(\s*(--[a-zA-Z0-9_-]+)/g)) {
        const token = m[1];
        if (!globalTokens.has(token) && !localDefs.has(token)) {
          const line = content.slice(0, m.index ?? 0).split('\n').length;
          violations.push(`${relative(uiSrcRoot, file)}:${line} references undefined ${token}`);
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it('guarantees zero undefined @keyframes and zero unknown <Icon name="..."> across all Svelte components', () => {
    const globalKeyframes = new Set(Array.from(css.matchAll(/@keyframes\s+([a-zA-Z0-9_-]+)/g), (m) => m[1]));
    const iconSrc = readFileSync(resolve(uiSrcRoot, 'components/Icon.svelte'), 'utf8');
    const typeMatch = iconSrc.match(/type\s+IconName\s*=([^;]+);/s);
    const validIcons = new Set(Array.from((typeMatch?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g), (m) => m[1]));
    expect(validIcons.size).toBeGreaterThan(50);

    const svelteFiles = walkSourceFiles(uiSrcRoot, ['.svelte']);
    const kfViolations: string[] = [];
    const iconViolations: string[] = [];

    for (const file of svelteFiles) {
      const content = readFileSync(file, 'utf8');
      const rel = relative(uiSrcRoot, file);
      const localKeyframes = new Set(Array.from(content.matchAll(/@keyframes\s+([a-zA-Z0-9_-]+)/g), (m) => m[1]));
      const styleBlock = content.match(/<style[^>]*>([\s\S]*?)<\/style>/)?.[1] ?? '';

      for (const m of styleBlock.matchAll(/animation(?:-name)?:\s*([a-zA-Z_-][a-zA-Z0-9_-]*)/g)) {
        const name = m[1];
        if (['none', 'inherit', 'initial', 'unset'].includes(name)) continue;
        if (!globalKeyframes.has(name) && !localKeyframes.has(name)) {
          kfViolations.push(`${rel} uses undefined @keyframes ${name}`);
        }
      }

      for (const m of content.matchAll(/<Icon\b[^>]*\bname="([a-z0-9-]+)"/g)) {
        if (!validIcons.has(m[1])) {
          iconViolations.push(`${rel} uses unknown Icon "${m[1]}"`);
        }
      }
    }

    expect(kfViolations).toEqual([]);
    expect(iconViolations).toEqual([]);
  });

  it('guards StudioRecorderModal against transparent-dialog regression and ensures Escape-to-close', () => {
    const modal = readFileSync(resolve(uiSrcRoot, 'components/StudioRecorderModal.svelte'), 'utf8');
    expect(modal).toContain('studio-modal-scrim');
    expect(modal).toContain('studio-modal-card');
    expect(modal).toContain('var(--bg-card)');
    expect(modal).toContain('var(--bg-surface-subtle)');
    expect(modal).toContain('var(--brand-primary)');
    expect(modal).toContain("e.key === 'Escape'");
    expect(modal).not.toContain('--bg-surface)');
    expect(modal).not.toContain('--bg-subtle');
    expect(modal).not.toContain('--accent-primary');
  });
});
