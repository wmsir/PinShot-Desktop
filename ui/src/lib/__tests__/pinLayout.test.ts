import { describe, expect, it } from 'vitest';
import {
  computePinChromeMode,
  computePinMediaGeometry,
  normalizeQuarterRotation,
  rotationDirectionLabel,
  stepQuarterRotation,
} from '../pinLayout';

describe('pinLayout responsive chrome & 4-direction rotation', () => {
  it('selects micro / compact / full hover bar cleanly by viewport size', () => {
    expect(computePinChromeMode(60, 40)).toBe('micro');
    expect(computePinChromeMode(160, 120)).toBe('micro');
    expect(computePinChromeMode(400, 50)).toBe('micro');

    expect(computePinChromeMode(200, 80)).toBe('compact');
    expect(computePinChromeMode(340, 260)).toBe('compact');
    expect(computePinChromeMode(500, 96)).toBe('compact');

    expect(computePinChromeMode(420, 200)).toBe('full');
    expect(computePinChromeMode(360, 110)).toBe('full');
  });

  it('normalizes and steps through all 4 directions (0 / 90 / 180 / 270)', () => {
    expect(normalizeQuarterRotation(0)).toBe(0);
    expect(normalizeQuarterRotation(90)).toBe(90);
    expect(normalizeQuarterRotation(180)).toBe(180);
    expect(normalizeQuarterRotation(270)).toBe(270);
    expect(normalizeQuarterRotation(-90)).toBe(270);
    expect(normalizeQuarterRotation(450)).toBe(90);

    expect(stepQuarterRotation(0, 90)).toBe(90);
    expect(stepQuarterRotation(0, -90)).toBe(270);
    expect(stepQuarterRotation(270, 90)).toBe(0);
    expect(stepQuarterRotation(90, 180)).toBe(270);

    expect(rotationDirectionLabel(0)).toContain('0°');
    expect(rotationDirectionLabel(90)).toContain('90°');
    expect(rotationDirectionLabel(180)).toContain('180°');
    expect(rotationDirectionLabel(270)).toContain('270°');
  });

  it('swaps CSS layout dimensions at 90° and 270° so rotated pins fill edge-to-edge', () => {
    const g0 = computePinMediaGeometry(0, false, false);
    expect(g0.isQuarterTurn).toBe(false);
    expect(g0.widthCss).toBe('100%');
    expect(g0.heightCss).toBe('100%');
    expect(g0.transformCss).toBe('scaleX(1) scaleY(1) rotate(0deg)');

    const g90 = computePinMediaGeometry(90, false, false);
    expect(g90.isQuarterTurn).toBe(true);
    expect(g90.widthCss).toBe('100vh');
    expect(g90.heightCss).toBe('100vw');
    expect(g90.transformCss).toBe('scaleX(1) scaleY(1) rotate(90deg)');

    const g180 = computePinMediaGeometry(180, true, false);
    expect(g180.isQuarterTurn).toBe(false);
    expect(g180.widthCss).toBe('100%');
    expect(g180.heightCss).toBe('100%');
    expect(g180.transformCss).toBe('scaleX(-1) scaleY(1) rotate(180deg)');

    const g270 = computePinMediaGeometry(270, true, true);
    expect(g270.isQuarterTurn).toBe(true);
    expect(g270.widthCss).toBe('100vh');
    expect(g270.heightCss).toBe('100vw');
    expect(g270.transformCss).toBe('scaleX(-1) scaleY(-1) rotate(270deg)');
  });
});
