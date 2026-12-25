import { describe, expect, it } from 'vitest';
import {
  AnnotationHistory,
  applyBoxBlurToRgba,
  applyMagnifierLoupeToRgba,
  applyMosaicToRgba,
  applySmartEraseToRgba,
  computeExportCropMapping,
  computeRulerMetrics,
  computeSpotlightMaskRects,
  constrainPointWithShift,
  getAnnotationBounds,
  getAnnotationHandles,
  getCurvedArrowControlPoint,
  getNextStepNumber,
  hitTestAnnotation,
  moveAnnotation,
  resizeAnnotationHandle,
  type AnnotationItem,
} from '../annotationEngine';

describe('annotationEngine', () => {
  it('applyMosaicToRgba averages each NxN block uniformly and leaves outside pixels intact', () => {
    const w = 8;
    const h = 8;
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const off = (y * w + x) * 4;
        rgba[off] = (x + y) % 2 === 0 ? 200 : 40;
        rgba[off + 1] = 100;
        rgba[off + 2] = 50;
        rgba[off + 3] = 255;
      }
    }

    applyMosaicToRgba(rgba, w, h, { x: 0, y: 0, width: 4, height: 4 }, 4);

    // Every pixel in top-left 4x4 block must equal exact average (120, 100, 50, 255)
    for (let y = 0; y < 4; y++) {
      for (let x = 0; x < 4; x++) {
        const off = (y * w + x) * 4;
        expect(rgba[off]).toBe(120);
        expect(rgba[off + 1]).toBe(100);
        expect(rgba[off + 2]).toBe(50);
        expect(rgba[off + 3]).toBe(255);
      }
    }

    // Outside pixel (6, 6) stays untouched (200)
    expect(rgba[(6 * w + 6) * 4]).toBe(200);
  });

  it('applyBoxBlurToRgba smooths sharp step edge while preserving flat regions', () => {
    const w = 16;
    const h = 8;
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const off = (y * w + x) * 4;
        const val = x < 8 ? 0 : 255;
        rgba[off] = val;
        rgba[off + 1] = val;
        rgba[off + 2] = val;
        rgba[off + 3] = 255;
      }
    }

    applyBoxBlurToRgba(rgba, w, h, { x: 0, y: 0, width: w, height: h }, 2, 3);

    // Transition at x=7..8 must be smoothed strictly between 0 and 255
    const leftEdge = rgba[(4 * w + 7) * 4];
    const rightEdge = rgba[(4 * w + 8) * 4];
    expect(leftEdge).toBeGreaterThan(20);
    expect(leftEdge).toBeLessThan(200);
    expect(rightEdge).toBeGreaterThan(leftEdge);
    expect(rightEdge).toBeLessThan(240);
  });

  it('computeSpotlightMaskRects partitions canvas with zero overlap and exact area conservation', () => {
    const cw = 1920;
    const ch = 1080;
    const spot = { x: 300, y: 200, width: 400, height: 250 };
    const masks = computeSpotlightMaskRects(cw, ch, spot);

    expect(masks.length).toBe(4);
    const maskArea = masks.reduce((acc, r) => acc + r.width * r.height, 0);
    expect(maskArea + spot.width * spot.height).toBe(cw * ch);

    // Pairwise disjoint check
    for (let i = 0; i < masks.length; i++) {
      for (let j = i + 1; j < masks.length; j++) {
        const a = masks[i];
        const b = masks[j];
        const overlapX = Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x));
        const overlapY = Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));
        expect(overlapX * overlapY).toBe(0);
      }
    }
  });

  it('supports hit-testing, move, resize handles, ruler metrics, step numbering, and undo/redo', () => {
    const rectItem: AnnotationItem = {
      id: 'a1',
      tool: 'rect',
      color: '#EF4444',
      strokeWidth: 4,
      startX: 100,
      startY: 100,
      endX: 260,
      endY: 200,
      points: [],
    };
    const arrowItem: AnnotationItem = {
      id: 'a2',
      tool: 'arrow',
      color: '#2563EB',
      strokeWidth: 4,
      startX: 300,
      startY: 120,
      endX: 420,
      endY: 120,
      points: [],
    };
    const step1: AnnotationItem = {
      id: 'a3',
      tool: 'stepNumber',
      color: '#EF4444',
      strokeWidth: 4,
      startX: 50,
      startY: 50,
      endX: 50,
      endY: 50,
      points: [],
      stepNumber: 1,
    };
    const ruler: AnnotationItem = {
      id: 'a4',
      tool: 'ruler',
      color: '#0EA5E9',
      strokeWidth: 2,
      startX: 10,
      startY: 300,
      endX: 110,
      endY: 300,
      points: [],
    };

    const list = [rectItem, arrowItem, step1, ruler];
    expect(getNextStepNumber(list)).toBe(2);

    // Hit test rect edge & SE handle when selected
    expect(hitTestAnnotation(list, 100, 150)?.itemId).toBe('a1');
    expect(hitTestAnnotation(list, 260, 200, 'a1')).toEqual({ itemId: 'a1', handle: 'se' });
    expect(getAnnotationHandles(arrowItem).map((h) => h.kind)).toEqual(['start', 'end']);
    expect(hitTestAnnotation(list, 420, 120, 'a2')).toEqual({ itemId: 'a2', handle: 'end' });
    expect(hitTestAnnotation(list, 60, 300)?.itemId).toBe('a4');

    // Move & resize
    const moved = moveAnnotation(rectItem, 20, -10);
    expect(getAnnotationBounds(moved)).toEqual({ x: 120, y: 90, width: 160, height: 100 });
    const resized = resizeAnnotationHandle(rectItem, 'se', 300, 240);
    expect(getAnnotationBounds(resized)).toEqual({ x: 100, y: 100, width: 200, height: 140 });

    // Ruler metrics (HiDPI 2x)
    const rm = computeRulerMetrics(10, 300, 110, 300, 2);
    expect(rm.distancePx).toBe(200);
    expect(rm.label).toBe('200 px');

    // Undo / Redo stack
    const history = new AnnotationHistory();
    history.commit([rectItem]);
    history.commit([rectItem, arrowItem]);
    expect(history.items.length).toBe(2);
    expect(history.canUndo).toBe(true);
    expect(history.undo()?.length).toBe(1);
    expect(history.canRedo).toBe(true);
    expect(history.redo()?.length).toBe(2);
  });

  it('computeExportCropMapping maps centered re_annotate images accurately without stretching or OOB crop', () => {
    // Small 400x300 local image centered on 1920x1080 viewport (1x DPR)
    const stage = { x: 760, y: 390, width: 400, height: 300 };
    const fullSel = { x: 760, y: 390, width: 400, height: 300 };
    const mappedFull = computeExportCropMapping(400, 300, fullSel, 1, stage);
    expect(mappedFull).toMatchObject({ sx: 0, sy: 0, sw: 400, sh: 300, outW: 400, outH: 300 });

    // Sub-selection inside centered image (offset +50,+40, size 200x100)
    const subSel = { x: 810, y: 430, width: 200, height: 100 };
    const mappedSub = computeExportCropMapping(400, 300, subSel, 1, stage);
    expect(mappedSub).toMatchObject({ sx: 50, sy: 40, sw: 200, sh: 100, outW: 200, outH: 100 });

    // Giant 3840x2160 local image downscaled 0.5x to fit 1920x1080 preview preserves 4K output resolution
    const scaledStage = { x: 40, y: 75, width: 1840, height: 920 };
    const mapped4k = computeExportCropMapping(3840, 2160, scaledStage, 1, scaledStage);
    expect(mapped4k).toMatchObject({ sx: 0, sy: 0, sw: 3840, sh: 2160, outW: 3840, outH: 2160 });
  });

  it('constrainPointWithShift locks Rect/Ellipse to exact Square/Circle across quadrants', () => {
    // Shift off returns exact input
    expect(constrainPointWithShift('rect', { x: 10, y: 20 }, { x: 90, y: 50 }, false)).toEqual({
      x: 90,
      y: 50,
    });

    // Bottom-right square (dx=80, dy=30 -> side=80)
    expect(constrainPointWithShift('rect', { x: 10, y: 20 }, { x: 90, y: 50 }, true)).toEqual({
      x: 90,
      y: 100,
    });

    // Top-left negative quadrant circle (dx=-30, dy=-70 -> side=70)
    expect(constrainPointWithShift('ellipse', { x: 100, y: 100 }, { x: 70, y: 30 }, true)).toEqual({
      x: 30,
      y: 30,
    });
  });

  it('constrainPointWithShift snaps Arrow, Line, and Ruler to 45-degree increments', () => {
    // Near horizontal (0 deg)
    const horiz = constrainPointWithShift('line', { x: 0, y: 0 }, { x: 100, y: 12 }, true);
    expect(horiz.y).toBeCloseTo(0, 5);
    expect(horiz.x).toBeCloseTo(Math.hypot(100, 12), 5);

    // Near 45 deg diagonal
    const diag = constrainPointWithShift('arrow', { x: 10, y: 10 }, { x: 110, y: 95 }, true);
    expect(diag.x - 10).toBeCloseTo(diag.y - 10, 5);

    // Near vertical (90 deg)
    const vert = constrainPointWithShift('ruler', { x: 50, y: 50 }, { x: 58, y: 150 }, true);
    expect(vert.x).toBeCloseTo(50, 5);
    expect(vert.y).toBeGreaterThan(149);

    // Near 180 deg negative X
    const negX = constrainPointWithShift('arrow', { x: 100, y: 100 }, { x: 0, y: 108 }, true);
    expect(negX.y).toBeCloseTo(100, 5);
    expect(negX.x).toBeLessThan(1);
  });

  it('computes accurate bounds and hit-testing for Pen, Highlighter, and Text annotations', () => {
    const pen: AnnotationItem = {
      id: 'p1',
      tool: 'pen',
      color: '#10B981',
      strokeWidth: 4,
      startX: 10,
      startY: 10,
      endX: 80,
      endY: 40,
      points: [
        { x: 10, y: 10 },
        { x: 45, y: 25 },
        { x: 80, y: 40 },
      ],
    };
    const hl: AnnotationItem = {
      id: 'h1',
      tool: 'highlight',
      color: '#F59E0B',
      strokeWidth: 4,
      startX: 20,
      startY: 120,
      endX: 160,
      endY: 120,
      points: [
        { x: 20, y: 120 },
        { x: 160, y: 120 },
      ],
    };
    const txt: AnnotationItem = {
      id: 't1',
      tool: 'text',
      color: '#FFFFFF',
      strokeWidth: 4,
      startX: 200,
      startY: 200,
      endX: 280,
      endY: 230,
      points: [],
      text: '瞬贴 PinShot\n高亮说明',
      fontSize: 18,
    };

    const list = [pen, hl, txt];
    expect(hitTestAnnotation(list, 45, 25)?.itemId).toBe('p1');
    expect(hitTestAnnotation(list, 90, 124)?.itemId).toBe('h1');
    const txtBounds = getAnnotationBounds(txt);
    expect(txtBounds.width).toBeGreaterThan(80);
    expect(txtBounds.height).toBeGreaterThan(40);
    expect(hitTestAnnotation(list, 220, 215)?.itemId).toBe('t1');
  });

  it('computes diagonal ruler WxH label and clamps out-of-bounds spotlight masks safely', () => {
    const diag = computeRulerMetrics(0, 0, 30, 40, 2);
    expect(diag.distancePx).toBe(100);
    expect(diag.label).toBe('100 px (60×80)');

    // Out-of-bounds spotlight extending past edges still conserves total area
    const masks = computeSpotlightMaskRects(800, 600, { x: -50, y: -20, width: 250, height: 120 });
    const maskArea = masks.reduce((acc, r) => acc + r.width * r.height, 0);
    expect(maskArea + 200 * 100).toBe(800 * 600);
  });

  it('ignores Shift constraint for freehand tools (pen, highlight, text, stepNumber)', () => {
    expect(constrainPointWithShift('pen', { x: 0, y: 0 }, { x: 37, y: 19 }, true)).toEqual({
      x: 37,
      y: 19,
    });
    expect(constrainPointWithShift('highlight', { x: 0, y: 0 }, { x: 52, y: 11 }, true)).toEqual({
      x: 52,
      y: 11,
    });
  });

  it('localized patch redaction produces bit-for-bit identical pixels to full-frame mosaic & blur', () => {
    const fullW = 24;
    const fullH = 16;
    const fullMosaic = new Uint8ClampedArray(fullW * fullH * 4);
    for (let y = 0; y < fullH; y++) {
      for (let x = 0; x < fullW; x++) {
        const off = (y * fullW + x) * 4;
        fullMosaic[off] = (x * 17 + y * 9) & 255;
        fullMosaic[off + 1] = (x * 5 + y * 23) & 255;
        fullMosaic[off + 2] = (x * 11 + y * 13) & 255;
        fullMosaic[off + 3] = 255;
      }
    }
    const fullBlur = new Uint8ClampedArray(fullMosaic);
    const rx = 6;
    const ry = 4;
    const rw = 10;
    const rh = 8;

    // Extract localized sub-patch (identical to ctx.getImageData(rx, ry, rw, rh))
    const patchMosaic = new Uint8ClampedArray(rw * rh * 4);
    for (let row = 0; row < rh; row++) {
      const srcOff = ((ry + row) * fullW + rx) * 4;
      patchMosaic.set(fullMosaic.subarray(srcOff, srcOff + rw * 4), row * rw * 4);
    }
    const patchBlur = new Uint8ClampedArray(patchMosaic);

    applyMosaicToRgba(fullMosaic, fullW, fullH, { x: rx, y: ry, width: rw, height: rh }, 4);
    applyMosaicToRgba(patchMosaic, rw, rh, { x: 0, y: 0, width: rw, height: rh }, 4);

    applyBoxBlurToRgba(fullBlur, fullW, fullH, { x: rx, y: ry, width: rw, height: rh }, 2, 3);
    applyBoxBlurToRgba(patchBlur, rw, rh, { x: 0, y: 0, width: rw, height: rh }, 2, 3);

    for (let row = 0; row < rh; row++) {
      const fullOff = ((ry + row) * fullW + rx) * 4;
      const patchOff = row * rw * 4;
      expect(Array.from(patchMosaic.subarray(patchOff, patchOff + rw * 4))).toEqual(
        Array.from(fullMosaic.subarray(fullOff, fullOff + rw * 4))
      );
      expect(Array.from(patchBlur.subarray(patchOff, patchOff + rw * 4))).toEqual(
        Array.from(fullBlur.subarray(fullOff, fullOff + rw * 4))
      );
    }
  });

  it('applySmartEraseToRgba samples surrounding background color and wipes inner text pixels cleanly', () => {
    const w = 16;
    const h = 12;
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < rgba.length; i += 4) {
      rgba[i] = 241;
      rgba[i + 1] = 245;
      rgba[i + 2] = 249;
      rgba[i + 3] = 255;
    }
    for (let y = 4; y < 8; y++) {
      for (let x = 5; x < 11; x++) {
        const off = (y * w + x) * 4;
        rgba[off] = 15;
        rgba[off + 1] = 23;
        rgba[off + 2] = 42;
      }
    }
    const [r, g, b] = applySmartEraseToRgba(rgba, w, h, { x: 4, y: 3, width: 8, height: 6 });
    expect([r, g, b]).toEqual([241, 245, 249]);
    const centerOff = (6 * w + 8) * 4;
    expect([rgba[centerOff], rgba[centerOff + 1], rgba[centerOff + 2]]).toEqual([241, 245, 249]);
  });

  it('applyMagnifierLoupeToRgba zooms inner circular area 2x while leaving exterior corners untouched', () => {
    const w = 20;
    const h = 20;
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const off = (y * w + x) * 4;
        const isCenter = x >= 8 && x < 12 && y >= 8 && y < 12;
        rgba[off] = isCenter ? 255 : 0;
        rgba[off + 1] = 0;
        rgba[off + 2] = isCenter ? 0 : 255;
        rgba[off + 3] = 255;
      }
    }
    applyMagnifierLoupeToRgba(rgba, w, h, 2.0);
    expect(rgba[0]).toBe(0);
    expect(rgba[2]).toBe(255);
    const expandedOff = (10 * w + 7) * 4;
    expect(rgba[expandedOff]).toBeGreaterThan(200);
  });

  it('supports curvedArrow quadratic Bézier control handle, arc hit-test, move, and free solid redact bar', () => {
    const curved: AnnotationItem = {
      id: 'ca1',
      tool: 'curvedArrow',
      color: '#EF4444',
      strokeWidth: 4,
      startX: 100,
      startY: 200,
      endX: 300,
      endY: 200,
      points: [],
      shadow: true,
    };
    const defaultCp = getCurvedArrowControlPoint(curved);
    expect(defaultCp.x).toBeCloseTo(200, 3);
    expect(defaultCp.y).toBeLessThan(200);

    const handles = getAnnotationHandles(curved);
    expect(handles.map((h) => h.kind)).toEqual(['start', 'control', 'end']);

    // Drag control handle to bend arc downward
    const bent = resizeAnnotationHandle(curved, 'control', 200, 290);
    expect(bent.controlX).toBe(200);
    expect(bent.controlY).toBe(290);
    expect(bent.shadow).toBe(true);

    // Hit test on curved arc midpoint (t=0.5 => y = 0.25*200 + 0.5*290 + 0.25*200 = 245)
    expect(hitTestAnnotation([bent], 200, 245)?.itemId).toBe('ca1');
    expect(hitTestAnnotation([bent], 200, 290, 'ca1')).toEqual({ itemId: 'ca1', handle: 'control' });

    // Moving curved arrow shifts start, end, and explicit control point identically
    const moved = moveAnnotation(bent, 30, -20);
    expect(moved.startX).toBe(130);
    expect(moved.endX).toBe(330);
    expect(moved.controlX).toBe(230);
    expect(moved.controlY).toBe(270);

    // Free solid redact bar supports 4-corner handles and interior hit-test
    const redact: AnnotationItem = {
      id: 'rd1',
      tool: 'redact',
      color: '#111827',
      strokeWidth: 4,
      startX: 40,
      startY: 60,
      endX: 180,
      endY: 96,
      points: [],
    };
    expect(getAnnotationHandles(redact).map((h) => h.kind)).toEqual(['nw', 'ne', 'sw', 'se']);
    expect(hitTestAnnotation([redact], 100, 78)?.itemId).toBe('rd1');
    expect(constrainPointWithShift('redact', { x: 10, y: 10 }, { x: 60, y: 30 }, true)).toEqual({
      x: 60,
      y: 60,
    });
  });
});
