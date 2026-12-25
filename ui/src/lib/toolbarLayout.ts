/**
 * Pure floating toolbar & magnifier loupe clamping geometry for CaptureOverlayView.
 * Ensures the floating pill stays completely inside screen bounds — below selection
 * by default, above if bottom space is tight, and docked bottom-center on fullscreen.
 */

export interface BoxRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ToolbarPlacement {
  x: number;
  y: number;
  docked: 'below' | 'above' | 'bottom-center';
}

export function computeFloatingToolbarPosition(
  selection: BoxRect,
  toolbarWidth: number,
  toolbarHeight: number,
  viewportWidth: number,
  viewportHeight: number,
  margin: number = 12,
  gap: number = 10
): ToolbarPlacement {
  const safeW = Math.max(1, viewportWidth);
  const safeH = Math.max(1, viewportHeight);
  const clampedW = Math.min(toolbarWidth, Math.max(200, safeW - margin * 2));
  const clampedH = Math.min(toolbarHeight, Math.max(40, safeH - margin * 2));

  const isNearFullscreen =
    selection.width >= safeW * 0.92 && selection.height >= safeH * 0.88;

  if (isNearFullscreen) {
    return {
      x: Math.round(Math.max(margin, (safeW - clampedW) / 2)),
      y: Math.round(Math.max(margin, safeH - clampedH - margin - 8)),
      docked: 'bottom-center',
    };
  }

  // Right-align with selection right edge first, falling back to centered if wider.
  let targetX = selection.x + selection.width - clampedW;
  if (targetX < margin) {
    targetX = selection.x;
  }
  const maxX = Math.max(margin, safeW - clampedW - margin);
  targetX = Math.min(Math.max(margin, targetX), maxX);

  const belowY = selection.y + selection.height + gap;
  if (belowY + clampedH + margin <= safeH) {
    return {
      x: Math.round(targetX),
      y: Math.round(belowY),
      docked: 'below',
    };
  }

  const aboveY = selection.y - clampedH - gap;
  if (aboveY >= margin) {
    return {
      x: Math.round(targetX),
      y: Math.round(aboveY),
      docked: 'above',
    };
  }

  // Selection fills vertical viewport: dock inside bottom edge cleanly.
  return {
    x: Math.round(Math.max(margin, (safeW - clampedW) / 2)),
    y: Math.round(Math.max(margin, safeH - clampedH - margin - 6)),
    docked: 'bottom-center',
  };
}

export interface LoupePlacement {
  x: number;
  y: number;
}

export function computeLoupePosition(
  cursorX: number,
  cursorY: number,
  loupeWidth: number,
  loupeHeight: number,
  viewportWidth: number,
  viewportHeight: number,
  offset: number = 18,
  margin: number = 10
): LoupePlacement {
  let x = cursorX + offset;
  let y = cursorY + offset;

  if (x + loupeWidth + margin > viewportWidth) {
    x = cursorX - loupeWidth - offset;
  }
  if (y + loupeHeight + margin > viewportHeight) {
    y = cursorY - loupeHeight - offset;
  }

  x = Math.max(margin, Math.min(x, Math.max(margin, viewportWidth - loupeWidth - margin)));
  y = Math.max(margin, Math.min(y, Math.max(margin, viewportHeight - loupeHeight - margin)));

  return { x: Math.round(x), y: Math.round(y) };
}

export interface LoupeBlitRects {
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  dx: number;
  dy: number;
  dw: number;
  dh: number;
  empty: boolean;
}

/**
 * Computes Safari/WKWebView-safe clamped source & destination rectangles for drawing a
 * zoomed pixel grid around `(centerPx, centerPy)`. Guarantees `sx >= 0`, `sy >= 0`,
 * `sx + sw <= sourceWidth`, and `sy + sh <= sourceHeight` so `ctx.drawImage` never
 * fails or renders blank near screen edges while keeping the center pixel aligned.
 */
export function computeLoupeBlitRects(
  centerPx: number,
  centerPy: number,
  sourceWidth: number,
  sourceHeight: number,
  sampleCells: number,
  gridPx: number
): LoupeBlitRects {
  const safeSrcW = Math.max(0, Math.floor(sourceWidth));
  const safeSrcH = Math.max(0, Math.floor(sourceHeight));
  const cells = Math.max(1, Math.floor(sampleCells));
  const outSize = Math.max(1, gridPx);

  if (safeSrcW === 0 || safeSrcH === 0) {
    return { sx: 0, sy: 0, sw: 0, sh: 0, dx: 0, dy: 0, dw: 0, dh: 0, empty: true };
  }

  const half = Math.floor(cells / 2);
  const rawSx = Math.round(centerPx) - half;
  const rawSy = Math.round(centerPy) - half;
  const rawEx = rawSx + cells;
  const rawEy = rawSy + cells;

  const sx = Math.max(0, Math.min(safeSrcW, rawSx));
  const sy = Math.max(0, Math.min(safeSrcH, rawSy));
  const ex = Math.max(0, Math.min(safeSrcW, rawEx));
  const ey = Math.max(0, Math.min(safeSrcH, rawEy));
  const sw = ex - sx;
  const sh = ey - sy;

  if (sw <= 0 || sh <= 0) {
    return { sx: 0, sy: 0, sw: 0, sh: 0, dx: 0, dy: 0, dw: 0, dh: 0, empty: true };
  }

  const cell = outSize / cells;
  return {
    sx,
    sy,
    sw,
    sh,
    dx: (sx - rawSx) * cell,
    dy: (sy - rawSy) * cell,
    dw: sw * cell,
    dh: sh * cell,
    empty: false,
  };
}

/**
 * Resolves a named aspect ratio preset (`'16:9'`, `'4:3'`, `'1:1'`, `'3:4'`, `'9:16'`)
 * into its numeric width/height ratio, returning `null` for `'free'` or unknown presets.
 */
export function aspectRatioPresetToNumber(preset: string): number | null {
  switch (preset) {
    case '16:9':
      return 16 / 9;
    case '4:3':
      return 4 / 3;
    case '1:1':
      return 1;
    case '3:4':
      return 3 / 4;
    case '9:16':
      return 9 / 16;
    default:
      return null;
  }
}

/**
 * Fits an existing selection rectangle cleanly to a target aspect ratio (`width / height`)
 * while staying strictly clamped within `[0, viewportWidth] x [0, viewportHeight]`.
 */
export function applyAspectRatioToRect(
  rect: BoxRect,
  ratio: number,
  viewportWidth: number,
  viewportHeight: number
): BoxRect {
  if (!Number.isFinite(ratio) || ratio <= 0) {
    return rect;
  }
  const maxW = Math.max(16, viewportWidth);
  const maxH = Math.max(16, viewportHeight);
  let width = Math.max(16, rect.width);
  let height = Math.max(16, Math.round(width / ratio));

  if (height > maxH) {
    height = maxH;
    width = Math.max(16, Math.round(height * ratio));
  }
  if (width > maxW) {
    width = maxW;
    height = Math.max(16, Math.round(width / ratio));
  }

  const cx = rect.x + rect.width / 2;
  const cy = rect.y + rect.height / 2;
  const x = Math.max(0, Math.min(maxW - width, Math.round(cx - width / 2)));
  const y = Math.max(0, Math.min(maxH - height, Math.round(cy - height / 2)));
  return { x, y, width, height };
}
