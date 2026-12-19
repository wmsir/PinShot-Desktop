import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  computeOverlayCanvasMetrics,
  hitTestAnnotation,
  renderAnnotationsToContext,
  type AnnotationItem,
} from '../annotationEngine';
import { createDefaultAppSettings } from '../types';

describe('v1.4.1 1:1 HiDPI crisp preview, filled shapes, upgraded pins & clipboard manager', () => {
  it('locks fullscreen overlay canvas to exact 1:1 physical bitmap pixels across fractional Windows DPI and mismatched scale factors', () => {
    // Windows 2560x1440 @ 150% DPI where innerWidth rounds to 1707 and xcap reports wrong scale=1.0
    const m150 = computeOverlayCanvasMetrics({
      baseWidth: 2560,
      baseHeight: 1440,
      viewportWidth: 1707,
      viewportHeight: 960,
      devicePixelRatio: 1.0,
      stageRect: { x: 0, y: 0, width: 1707, height: 960 },
      isFullscreenCapture: true,
    });
    expect(m150.canvasWidth).toBe(2560);
    expect(m150.canvasHeight).toBe(1440);
    expect(m150.dstW).toBe(2560);
    expect(m150.dstH).toBe(1440);
    expect(m150.exactOneToOneBlit).toBe(true);
    expect(m150.scaleX).toBeCloseTo(2560 / 1707, 5);
    expect(m150.scaleY).toBeCloseTo(1.5, 5);

    // Windows 1920x1080 @ 125% DPI (1536x864 CSS viewport)
    const m125 = computeOverlayCanvasMetrics({
      baseWidth: 1920,
      baseHeight: 1080,
      viewportWidth: 1536,
      viewportHeight: 864,
      devicePixelRatio: 1.25,
      stageRect: { x: 0, y: 0, width: 1536, height: 864 },
      isFullscreenCapture: true,
    });
    expect(m125.canvasWidth).toBe(1920);
    expect(m125.canvasHeight).toBe(1080);
    expect(m125.exactOneToOneBlit).toBe(true);
  });

  it('snaps centered re_annotate images at 100% scale to 1:1 pixels and enables high-quality downscaling only for oversized images', () => {
    // 600x400 image displayed at 100% on 150% DPI (CSS stage 400x267 -> 400*1.5=600, 267*1.5=401 off by 1px)
    const nativeCentered = computeOverlayCanvasMetrics({
      baseWidth: 600,
      baseHeight: 400,
      viewportWidth: 1707,
      viewportHeight: 960,
      devicePixelRatio: 1.5,
      stageRect: { x: 653, y: 346, width: 400, height: 267 },
      isFullscreenCapture: false,
    });
    expect(nativeCentered.exactOneToOneBlit).toBe(true);
    expect(nativeCentered.dstW).toBe(600);
    expect(nativeCentered.dstH).toBe(400);

    // Oversized 3840x2160 image fitted into 1200x675 stage on 1x display -> genuine downscale
    const downscaled = computeOverlayCanvasMetrics({
      baseWidth: 3840,
      baseHeight: 2160,
      viewportWidth: 1440,
      viewportHeight: 900,
      devicePixelRatio: 1.0,
      stageRect: { x: 120, y: 112, width: 1200, height: 675 },
      isFullscreenCapture: false,
    });
    expect(downscaled.exactOneToOneBlit).toBe(false);
    expect(downscaled.dstW).toBe(1200);
    expect(downscaled.dstH).toBe(675);
  });

  it('supports filled rect & ellipse rendering and interior hit-testing', () => {
    const filledRect: AnnotationItem = {
      id: 'rect_fill',
      tool: 'rect',
      color: '#2563EB',
      strokeWidth: 4,
      startX: 100,
      startY: 100,
      endX: 300,
      endY: 240,
      points: [],
      filled: true,
    };
    const outlineRect: AnnotationItem = {
      ...filledRect,
      id: 'rect_outline',
      filled: false,
    };

    // Center point (200, 170) hits filled rect, misses hollow outline rect
    expect(hitTestAnnotation([filledRect], 200, 170)).toEqual({ itemId: 'rect_fill', handle: null });
    expect(hitTestAnnotation([outlineRect], 200, 170)).toBeNull();

    let fillCalls = 0;
    let strokeCalls = 0;
    const mockCtx = {
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 1,
      lineCap: 'round',
      lineJoin: 'round',
      save: () => {},
      restore: () => {},
      scale: () => {},
      beginPath: () => {},
      moveTo: () => {},
      lineTo: () => {},
      quadraticCurveTo: () => {},
      ellipse: () => {},
      closePath: () => {},
      fill: () => {
        fillCalls += 1;
      },
      stroke: () => {
        strokeCalls += 1;
      },
    } as unknown as CanvasRenderingContext2D;

    renderAnnotationsToContext(mockCtx, [filledRect], 800, 600, 1);
    expect(fillCalls).toBe(1);
    expect(strokeCalls).toBe(1);
  });

  it('keeps PinWindowView border strictly in ::after overlay (zero 1:1 image squeeze) and wires thumbnail/flipV/lock/nudge', () => {
    const pinSrc = readFileSync(resolve(__dirname, '../../views/PinWindowView.svelte'), 'utf8');
    expect(pinSrc).toContain('.pin-shell::after');
    expect(pinSrc).toMatch(/\.pin-shell\s*\{[\s\S]*?border:\s*none;/);
    expect(pinSrc).toContain('nudgePinPosition');
    expect(pinSrc).toContain('thumbnailMode');
    expect(pinSrc).toContain('flipVertical');
    expect(pinSrc).toContain('meta.locked');
  });

  it('wires clipboard-popup capability, App route, Dashboard tab, and default clipboard settings', () => {
    const capJson = JSON.parse(
      readFileSync(resolve(__dirname, '../../../../src-tauri/capabilities/default.json'), 'utf8')
    ) as { windows: string[] };
    expect(capJson.windows).toContain('clipboard-popup');
    expect(capJson.windows).toContain('camera-bubble');

    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');
    expect(libRs).toContain('SYSTEM_TRAY_READY');

    const appSrc = readFileSync(resolve(__dirname, '../../App.svelte'), 'utf8');
    expect(appSrc).toMatch(/activeView === 'clipboard'|clipboard:\s*\(\)\s*=>\s*import\(['"]\.\/views\/ClipboardPopupView\.svelte['"]\)/);
    expect(appSrc).toContain('ClipboardPopupView');

    const dashSrc = readFileSync(resolve(__dirname, '../../views/DashboardView.svelte'), 'utf8');
    expect(dashSrc).toContain('ClipboardTab');
    expect(dashSrc).toContain('clipboard-updated');
    expect(dashSrc).toContain('startDelayedCapture');

    const defaults = createDefaultAppSettings();
    expect(defaults.clipboardHistoryEnabled).toBe(true);
    expect(defaults.clipboardMaxItems).toBe(200);
    expect(defaults.clipboardCaptureImages).toBe(true);
    expect(defaults.showCrosshairGuides).toBe(true);
  });
});
