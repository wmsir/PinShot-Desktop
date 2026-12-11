/**
 * Pure responsive layout & 4-direction rotation geometry helpers for PinWindowView.
 *
 * Ensures:
 * 1. Small/narrow pin windows never wrap or clip hover toolbars (micro / compact / full modes).
 * 2. 90° / 270° rotated pins swap CSS layout box (`100vh x 100vw`) so rotated images fill
 *    the swapped OS window edge-to-edge at exact 1:1 pixels without shrinking or letterboxing.
 * 3. Screen-space flip + rotation order (`scaleX * scaleY * rotate`) matches Rust pixel export.
 */

export type PinChromeMode = 'micro' | 'compact' | 'full';
export type QuarterRotationDeg = 0 | 90 | 180 | 270;

export interface PinMediaGeometry {
  rotationDeg: QuarterRotationDeg;
  isQuarterTurn: boolean;
  widthCss: string;
  heightCss: string;
  transformCss: string;
}

export function normalizeQuarterRotation(deg: number): QuarterRotationDeg {
  if (!Number.isFinite(deg)) return 0;
  const wrapped = ((Math.round(deg) % 360) + 360) % 360;
  const snapped = (Math.floor((wrapped + 45) / 90) * 90) % 360;
  if (snapped === 90 || snapped === 180 || snapped === 270) {
    return snapped;
  }
  return 0;
}

export function stepQuarterRotation(currentDeg: number, deltaDeg: number): QuarterRotationDeg {
  return normalizeQuarterRotation(normalizeQuarterRotation(currentDeg) + deltaDeg);
}

export function rotationDirectionLabel(deg: number): string {
  const rot = normalizeQuarterRotation(deg);
  switch (rot) {
    case 90:
      return '90°（右转）';
    case 180:
      return '180°（倒置）';
    case 270:
      return '270°（左转）';
    default:
      return '0°（正常）';
  }
}

export function computePinChromeMode(
  viewportWidth: number,
  viewportHeight: number
): PinChromeMode {
  const w = Math.max(0, Math.round(viewportWidth));
  const h = Math.max(0, Math.round(viewportHeight));
  if (w < 170 || h < 64) {
    return 'micro';
  }
  if (w < 360 || h < 110) {
    return 'compact';
  }
  return 'full';
}

export function computePinMediaGeometry(
  rotationDeg: number,
  flipHorizontal: boolean,
  flipVertical: boolean
): PinMediaGeometry {
  const rot = normalizeQuarterRotation(rotationDeg);
  const isQuarterTurn = rot === 90 || rot === 270;
  const sx = flipHorizontal ? -1 : 1;
  const sy = flipVertical ? -1 : 1;
  return {
    rotationDeg: rot,
    isQuarterTurn,
    widthCss: isQuarterTurn ? '100vh' : '100%',
    heightCss: isQuarterTurn ? '100vw' : '100%',
    transformCss: `scaleX(${sx}) scaleY(${sy}) rotate(${rot}deg)`,
  };
}
