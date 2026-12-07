import { describe, expect, it } from 'vitest';
import { computeFloatingToolbarPosition, computeLoupePosition } from '../toolbarLayout';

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
    const pos = computeLoupePosition(1880, 1040, 196, 194, 1920, 1080);
    expect(pos.x + 196).toBeLessThanOrEqual(1920 - 10);
    expect(pos.y + 194).toBeLessThanOrEqual(1080 - 10);
  });
});
