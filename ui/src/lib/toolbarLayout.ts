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
