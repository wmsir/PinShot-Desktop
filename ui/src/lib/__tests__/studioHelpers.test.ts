import { describe, expect, it } from 'vitest';
import type { AnnotationToolId } from '../annotationEngine';
import {
  DEFAULT_TOOL_STYLES,
  canRepeatLastCapture,
  computeVuMeterBars,
  formatLastCaptureBadge,
  formatUpdateSummary,
  resolveRecorderVuSignal,
  resolveToolStyle,
  updateToolStyleMap,
} from '../studioHelpers';
import { createDefaultAppSettings } from '../types';

describe('studioHelpers — per-tool annotation style memory', () => {
  it('returns distinct flagship defaults for Highlighter vs Arrow vs Mosaic/Blur', () => {
    expect(resolveToolStyle('highlight')).toEqual({ color: '#FACC15', strokeWidth: 16 });
    expect(resolveToolStyle('arrow')).toEqual({ color: '#EF4444', strokeWidth: 3 });
    expect(resolveToolStyle('mosaic')).toEqual({ color: '#111827', strokeWidth: 6 });
    expect(resolveToolStyle('ruler')).toEqual(DEFAULT_TOOL_STYLES.ruler);
  });

  it('provides valid hex colors and positive widths for every single AnnotationToolId', () => {
    const allTools: AnnotationToolId[] = [
      'select',
      'rect',
      'ellipse',
      'arrow',
      'line',
      'pen',
      'highlight',
      'stepNumber',
      'text',
      'mosaic',
      'blur',
      'spotlight',
      'ruler',
    ];
    for (const tool of allTools) {
      const style = resolveToolStyle(tool);
      expect(style.color).toMatch(/^#[0-9A-F]{6}$/);
      expect(style.strokeWidth).toBeGreaterThanOrEqual(1);
      expect(style.strokeWidth).toBeLessThanOrEqual(32);
    }
  });

  it('persists per-tool overrides immutably and clamps invalid widths/colors safely', () => {
    const step1 = updateToolStyleMap({}, 'arrow', { color: '#2563eb', strokeWidth: 8 });
    const step2 = updateToolStyleMap(step1, 'highlight', { strokeWidth: 99 });

    // Arrow retains its own custom style unaffected by Highlighter edit
    expect(resolveToolStyle('arrow', step2)).toEqual({ color: '#2563EB', strokeWidth: 8 });
    // Highlighter clamps width to 32 and retains yellow default color
    expect(resolveToolStyle('highlight', step2)).toEqual({ color: '#FACC15', strokeWidth: 32 });
    // Invalid hex falls back cleanly to default color
    const badColor = updateToolStyleMap(step2, 'rect', { color: 'not-a-color', strokeWidth: 0 });
    expect(resolveToolStyle('rect', badColor)).toEqual({ color: '#EF4444', strokeWidth: 1 });
  });

  it('does not mutate the caller savedStyles map when updating a tool preset', () => {
    const original = { arrow: { color: '#EF4444', strokeWidth: 3 } };
    const updated = updateToolStyleMap(original, 'arrow', { color: '#10B981', strokeWidth: 6 });
    expect(original.arrow).toEqual({ color: '#EF4444', strokeWidth: 3 });
    expect(updated.arrow).toEqual({ color: '#10B981', strokeWidth: 6 });
  });

  it('defaults text backgroundColor to transparent and persists/normalizes custom hex backgrounds', () => {
    expect(resolveToolStyle('text')).toEqual({
      color: '#EF4444',
      strokeWidth: 4,
      backgroundColor: 'transparent',
    });
    // Legacy saved settings without backgroundColor default cleanly to transparent
    expect(resolveToolStyle('text', { text: { color: '#2563EB', strokeWidth: 6 } })).toEqual({
      color: '#2563EB',
      strokeWidth: 6,
      backgroundColor: 'transparent',
    });
    const withBg = updateToolStyleMap({}, 'text', { backgroundColor: '#fef3c7' });
    expect(resolveToolStyle('text', withBg)).toEqual({
      color: '#EF4444',
      strokeWidth: 4,
      backgroundColor: '#FEF3C7',
    });
    const backToTransparent = updateToolStyleMap(withBg, 'text', { backgroundColor: 'transparent' });
    expect(resolveToolStyle('text', backToTransparent).backgroundColor).toBe('transparent');
    const invalidBg = updateToolStyleMap(withBg, 'text', { backgroundColor: 'bad-value' });
    expect(resolveToolStyle('text', invalidBg).backgroundColor).toBe('transparent');
  });
});

describe('studioHelpers — 5-bar real-time audio VU meter mapping', () => {
  it('renders all bars flat & inactive on silence, muted, or NaN levels', () => {
    for (const [lvl, muted] of [
      [0, false],
      [0.85, true],
      [Number.NaN, false],
      [-0.5, false],
    ] as const) {
      const bars = computeVuMeterBars(lvl, muted, 5);
      expect(bars.length).toBe(5);
      expect(bars.every((b) => !b.active && b.heightPct === 22)).toBe(true);
    }
  });

  it('animates mid-speech bars cleanly and hits peak zone on full-scale audio', () => {
    const mid = computeVuMeterBars(0.32, false, 5);
    const activeMid = mid.filter((b) => b.active).length;
    expect(activeMid).toBeGreaterThanOrEqual(2);
    expect(activeMid).toBeLessThanOrEqual(4);

    const loud = computeVuMeterBars(1.0, false, 5);
    expect(loud.every((b) => b.active)).toBe(true);
    expect(loud[0].zone).toBe('low');
    expect(loud[3].zone).toBe('mid');
    expect(loud[4].zone).toBe('peak');
    // Active bar heights climb monotonically from bar 0 to bar 4
    for (let i = 1; i < loud.length; i += 1) {
      expect(loud[i].heightPct).toBeGreaterThan(loud[i - 1].heightPct);
    }
  });

  it('clamps extreme barCount inputs safely between 3 and 12 bars', () => {
    expect(computeVuMeterBars(0.5, false, 1).length).toBe(3);
    expect(computeVuMeterBars(0.5, false, 99).length).toBe(12);
  });

  it('animates VU bars on default system-audio-only and dual-source recording even when mic is muted', () => {
    // Default AppSettings: system audio ON, mic OFF -> Rust emits micMuted=true with live systemLevel
    const sysOnly = resolveRecorderVuSignal({
      micLevel: 0,
      systemLevel: 0.48,
      micMuted: true,
      recordMicrophone: false,
      recordSystemAudio: true,
      active: true,
    });
    expect(sysOnly.allMuted).toBe(false);
    expect(sysOnly.level).toBeCloseTo(0.48, 5);
    expect(computeVuMeterBars(sysOnly.level, sysOnly.allMuted, 5).some((b) => b.active)).toBe(true);

    // Dual-source with mic muted: muted mic level must be ignored, system audio still drives bars
    const dualMicMuted = resolveRecorderVuSignal({
      micLevel: 0.92,
      systemLevel: 0.35,
      micMuted: true,
      recordMicrophone: true,
      recordSystemAudio: true,
      active: true,
    });
    expect(dualMicMuted.allMuted).toBe(false);
    expect(dualMicMuted.level).toBeCloseTo(0.35, 5);

    // Mic-only muted or both audio tracks disabled -> allMuted=true and zero level
    const micOnlyMuted = resolveRecorderVuSignal({
      micLevel: 0.8,
      systemLevel: 0.5,
      micMuted: true,
      recordMicrophone: true,
      recordSystemAudio: false,
      active: true,
    });
    expect(micOnlyMuted).toEqual({ level: 0, allMuted: true });

    // Paused recording flattens bars to zero while preserving unmuted track indicator
    const paused = resolveRecorderVuSignal({
      micLevel: 0.7,
      systemLevel: 0.6,
      micMuted: false,
      recordMicrophone: true,
      recordSystemAudio: true,
      active: false,
    });
    expect(paused).toEqual({ level: 0, allMuted: false });
  });
});

describe('studioHelpers — RepeatLastCapture, v1.0.3 defaults & UpdateCheckResult formatters', () => {
  it('validates RepeatLastCapture region dimensions and formats badge cleanly', () => {
    expect(canRepeatLastCapture(null)).toBe(false);
    expect(canRepeatLastCapture({ displayId: 0, region: { x: 0, y: 0, width: 4, height: 4 } })).toBe(false);
    expect(formatLastCaptureBadge(undefined)).toBe('');

    const valid = { displayId: 1, region: { x: 100, y: 80, width: 1280, height: 720 } };
    expect(canRepeatLastCapture(valid)).toBe(true);
    expect(formatLastCaptureBadge(valid)).toBe('1280×720');
  });

  it('formats UpdateCheckResult status labels accurately', () => {
    expect(
      formatUpdateSummary({
        currentVersion: '1.0.3',
        latestVersion: '1.0.3',
        hasUpdate: false,
        releaseUrl: '',
        notes: '',
      })
    ).toBe('已是最新版本 v1.0.3');

    expect(
      formatUpdateSummary({
        currentVersion: '1.0.3',
        latestVersion: 'v1.1.0',
        hasUpdate: true,
        releaseUrl: 'https://fwpt.cn/pinshot.html',
        notes: '性能提升',
      })
    ).toBe('发现新版本 v1.1.0');
  });

  it('ships v1.0.3 AppSettings defaults with strictly unique non-conflicting global hotkeys', () => {
    const st = createDefaultAppSettings();
    expect(st.showRecordingBorder).toBe(true);
    expect(st.excludeSelfFromRecording).toBe(true);
    expect(st.preferredMicDeviceId).toBeNull();
    expect(st.lastCaptureRegion).toBeNull();
    expect(st.toolStyles).toEqual({});

    const repeatHk = st.hotkeys.find((h) => h.action === 'repeat_last_capture');
    const recordHk = st.hotkeys.find((h) => h.action === 'record_screen');
    expect(repeatHk?.shortcut).toBe('CommandOrControl+Alt+R');
    expect(recordHk?.shortcut).toBe('CommandOrControl+Shift+R');

    const shortcuts = st.hotkeys.map((h) => h.shortcut.toLowerCase());
    expect(new Set(shortcuts).size).toBe(shortcuts.length);
  });
});
