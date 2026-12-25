import { describe, expect, it, vi } from 'vitest';
import {
  STICKER_PRESETS,
  alignAnnotations,
  bringAnnotationToFront,
  cloneAnnotation,
  constrainPointWithShift,
  duplicateAnnotation,
  getAnnotationBounds,
  getAnnotationHandles,
  getCalloutTailPoint,
  hitTestAnnotation,
  moveAnnotation,
  moveAnnotationsByIds,
  renderAnnotationsToContext,
  resizeAnnotationHandle,
  sendAnnotationToBack,
  type AnnotationItem,
} from '../annotationEngine';
import {
  clampCropBounds,
  computeExtendedCanvasLayout,
  translateAnnotationsForCrop,
  translateAnnotationsForExtend,
} from '../annotationCanvasOps';

function createMockCanvasContext(): CanvasRenderingContext2D {
  const noop = vi.fn();
  return {
    save: noop,
    restore: noop,
    scale: noop,
    translate: noop,
    rotate: noop,
    beginPath: noop,
    closePath: noop,
    moveTo: noop,
    lineTo: noop,
    quadraticCurveTo: noop,
    arc: noop,
    ellipse: noop,
    rect: noop,
    clip: noop,
    fill: noop,
    stroke: noop,
    fillRect: noop,
    strokeRect: noop,
    fillText: vi.fn(),
    setLineDash: noop,
    drawImage: noop,
    measureText: (txt: string) => ({ width: txt.length * 10 }) as TextMetrics,
    fillStyle: '#000',
    strokeStyle: '#000',
    lineWidth: 1,
    lineCap: 'round',
    lineJoin: 'round',
    font: '14px sans-serif',
    textAlign: 'left',
    textBaseline: 'top',
    globalAlpha: 1,
    shadowColor: 'transparent',
    shadowBlur: 0,
    shadowOffsetX: 0,
    shadowOffsetY: 0,
  } as unknown as CanvasRenderingContext2D;
}

describe('annotationEngine 3.0 — callout, sticker, imageOverlay, layer & multi-select ops', () => {
  it('supports callout bubble bounds, 4-corner + tail control handles, tail dragging, hit-testing, and move', () => {
    const callout: AnnotationItem = {
      id: 'c1',
      tool: 'callout',
      color: '#EF4444',
      strokeWidth: 4,
      startX: 100,
      startY: 80,
      endX: 280,
      endY: 150,
      points: [],
      text: '此处检查字段校验',
      shadow: true,
    };

    expect(getAnnotationBounds(callout)).toEqual({ x: 100, y: 80, width: 180, height: 70 });

    const defaultTail = getCalloutTailPoint(callout);
    expect(defaultTail.x).toBeGreaterThan(100);
    expect(defaultTail.y).toBeGreaterThan(150);

    const handles = getAnnotationHandles(callout);
    expect(handles.map((h) => h.kind)).toEqual(['nw', 'ne', 'sw', 'se', 'control']);

    // Drag tail tip to top-right
    const retargeted = resizeAnnotationHandle(callout, 'control', 320, 40);
    expect(retargeted.controlX).toBe(320);
    expect(retargeted.controlY).toBe(40);
    expect(getCalloutTailPoint(retargeted)).toEqual({ x: 320, y: 40 });

    // Hit-test bubble interior, tail handle when selected, and tail segment
    expect(hitTestAnnotation([retargeted], 180, 110)?.itemId).toBe('c1');
    expect(hitTestAnnotation([retargeted], 320, 40, 'c1')).toEqual({
      itemId: 'c1',
      handle: 'control',
    });
    expect(hitTestAnnotation([retargeted], 315, 44)?.itemId).toBe('c1');

    // Moving callout shifts both box and explicit tail tip identically
    const moved = moveAnnotation(retargeted, 25, -15);
    expect(getAnnotationBounds(moved)).toEqual({ x: 125, y: 65, width: 180, height: 70 });
    expect(moved.controlX).toBe(345);
    expect(moved.controlY).toBe(25);
  });

  it('supports sticker presets, 4-corner handles, Shift 1:1 lock, hit-testing, and resize', () => {
    expect(STICKER_PRESETS.length).toBeGreaterThanOrEqual(12);
    expect(STICKER_PRESETS).toContain('✅');
    expect(STICKER_PRESETS).toContain('🔥');
    expect(STICKER_PRESETS).toContain('📌');

    const sticker: AnnotationItem = {
      id: 's1',
      tool: 'sticker',
      color: '#F59E0B',
      strokeWidth: 4,
      startX: 60,
      startY: 60,
      endX: 120,
      endY: 120,
      points: [],
      text: '💡',
    };

    expect(getAnnotationBounds(sticker)).toEqual({ x: 60, y: 60, width: 60, height: 60 });
    expect(getAnnotationHandles(sticker).map((h) => h.kind)).toEqual(['nw', 'ne', 'sw', 'se']);
    expect(hitTestAnnotation([sticker], 90, 90)?.itemId).toBe('s1');
    expect(hitTestAnnotation([sticker], 120, 120, 's1')).toEqual({ itemId: 's1', handle: 'se' });

    expect(constrainPointWithShift('sticker', { x: 20, y: 20 }, { x: 90, y: 50 }, true)).toEqual({
      x: 90,
      y: 90,
    });

    const resized = resizeAnnotationHandle(sticker, 'se', 160, 160);
    expect(getAnnotationBounds(resized)).toEqual({ x: 60, y: 60, width: 100, height: 100 });
  });

  it('supports imageOverlay dataUrl cloning, 4-corner handles, hit-test, and headless placeholder render', () => {
    const imgItem: AnnotationItem = {
      id: 'io1',
      tool: 'imageOverlay',
      color: '#FFFFFF',
      strokeWidth: 2,
      startX: 40,
      startY: 50,
      endX: 240,
      endY: 190,
      points: [],
      imageDataUrl: 'data:image/png;base64,iVBORw0KGgo=',
      shadow: true,
    };

    const cloned = cloneAnnotation(imgItem);
    expect(cloned.imageDataUrl).toBe('data:image/png;base64,iVBORw0KGgo=');
    expect(getAnnotationBounds(imgItem)).toEqual({ x: 40, y: 50, width: 200, height: 140 });
    expect(getAnnotationHandles(imgItem).map((h) => h.kind)).toEqual(['nw', 'ne', 'sw', 'se']);
    expect(hitTestAnnotation([imgItem], 120, 100)?.itemId).toBe('io1');
    expect(
      constrainPointWithShift('imageOverlay', { x: 10, y: 10 }, { x: 50, y: 90 }, true)
    ).toEqual({ x: 90, y: 90 });

    const ctx = createMockCanvasContext();
    renderAnnotationsToContext(ctx, [imgItem], 800, 600, 1, 'io1', true);
    expect(ctx.fillText).toHaveBeenCalledWith('叠加图片', 140, 120);
  });

  it('duplicates annotations cleanly without mutating the source item', () => {
    const src: AnnotationItem = {
      id: 'orig1',
      tool: 'callout',
      color: '#2563EB',
      strokeWidth: 4,
      startX: 50,
      startY: 60,
      endX: 190,
      endY: 120,
      points: [],
      controlX: 80,
      controlY: 155,
      text: '重点说明',
      imageDataUrl: 'data:image/png;base64,AA==',
    };

    const dup = duplicateAnnotation(src, 24);
    expect(dup.id).not.toBe(src.id);
    expect(dup.startX).toBe(74);
    expect(dup.startY).toBe(84);
    expect(dup.endX).toBe(214);
    expect(dup.endY).toBe(144);
    expect(dup.controlX).toBe(104);
    expect(dup.controlY).toBe(179);
    expect(dup.text).toBe('重点说明');
    expect(dup.imageDataUrl).toBe('data:image/png;base64,AA==');
    // Original untouched
    expect(src.startX).toBe(50);
    expect(src.controlX).toBe(80);
  });

  it('reorders layers with bringAnnotationToFront and sendAnnotationToBack immutably', () => {
    const a: AnnotationItem = {
      id: 'a',
      tool: 'rect',
      color: '#EF4444',
      strokeWidth: 2,
      startX: 0,
      startY: 0,
      endX: 40,
      endY: 40,
      points: [],
    };
    const b: AnnotationItem = { ...a, id: 'b' };
    const c: AnnotationItem = { ...a, id: 'c' };
    const list = [a, b, c];

    const frontA = bringAnnotationToFront(list, 'a');
    expect(frontA.map((x) => x.id)).toEqual(['b', 'c', 'a']);
    expect(list.map((x) => x.id)).toEqual(['a', 'b', 'c']);

    const backC = sendAnnotationToBack(list, 'c');
    expect(backC.map((x) => x.id)).toEqual(['c', 'a', 'b']);

    // Unknown ID returns same order
    expect(bringAnnotationToFront(list, 'missing').map((x) => x.id)).toEqual(['a', 'b', 'c']);
    expect(sendAnnotationToBack(list, 'missing').map((x) => x.id)).toEqual(['a', 'b', 'c']);
  });

  it('aligns multi-selected annotations across all 6 modes and moves selected subsets accurately', () => {
    const itemA: AnnotationItem = {
      id: 'a',
      tool: 'rect',
      color: '#EF4444',
      strokeWidth: 2,
      startX: 20,
      startY: 40,
      endX: 80,
      endY: 100,
      points: [],
    }; // x: 20..80 (w=60), y: 40..100 (h=60)
    const itemB: AnnotationItem = {
      id: 'b',
      tool: 'sticker',
      color: '#10B981',
      strokeWidth: 2,
      startX: 160,
      startY: 120,
      endX: 260,
      endY: 200,
      points: [],
      text: '✅',
    }; // x: 160..260 (w=100), y: 120..200 (h=80)
    const itemC: AnnotationItem = {
      id: 'c',
      tool: 'rect',
      color: '#2563EB',
      strokeWidth: 2,
      startX: 400,
      startY: 400,
      endX: 450,
      endY: 450,
      points: [],
    }; // unselected control item

    const list = [itemA, itemB, itemC];
    const sel = ['a', 'b'];

    // Left align -> both x=20, c stays at 400
    const left = alignAnnotations(list, sel, 'left');
    expect(getAnnotationBounds(left[0]).x).toBe(20);
    expect(getAnnotationBounds(left[1]).x).toBe(20);
    expect(getAnnotationBounds(left[2]).x).toBe(400);

    // Right align -> both right edge = 260
    const right = alignAnnotations(list, sel, 'right');
    expect(getAnnotationBounds(right[0]).x + getAnnotationBounds(right[0]).width).toBe(260);
    expect(getAnnotationBounds(right[1]).x + getAnnotationBounds(right[1]).width).toBe(260);

    // CenterX align -> group [20..260], centerX = 140
    const centerX = alignAnnotations(list, sel, 'centerX');
    const b0 = getAnnotationBounds(centerX[0]);
    const b1 = getAnnotationBounds(centerX[1]);
    expect(b0.x + b0.width / 2).toBeCloseTo(140, 5);
    expect(b1.x + b1.width / 2).toBeCloseTo(140, 5);

    // Top align -> both y=40
    const top = alignAnnotations(list, sel, 'top');
    expect(getAnnotationBounds(top[0]).y).toBe(40);
    expect(getAnnotationBounds(top[1]).y).toBe(40);

    // Bottom align -> both bottom = 200
    const bottom = alignAnnotations(list, sel, 'bottom');
    expect(getAnnotationBounds(bottom[0]).y + getAnnotationBounds(bottom[0]).height).toBe(200);
    expect(getAnnotationBounds(bottom[1]).y + getAnnotationBounds(bottom[1]).height).toBe(200);

    // CenterY align -> group [40..200], centerY = 120
    const centerY = alignAnnotations(list, sel, 'centerY');
    const cy0 = getAnnotationBounds(centerY[0]);
    const cy1 = getAnnotationBounds(centerY[1]);
    expect(cy0.y + cy0.height / 2).toBeCloseTo(120, 5);
    expect(cy1.y + cy1.height / 2).toBeCloseTo(120, 5);

    // moveAnnotationsByIds only shifts selected IDs
    const moved = moveAnnotationsByIds(list, sel, 15, -10);
    expect(getAnnotationBounds(moved[0])).toEqual({ x: 35, y: 30, width: 60, height: 60 });
    expect(getAnnotationBounds(moved[1])).toEqual({ x: 175, y: 110, width: 100, height: 80 });
    expect(getAnnotationBounds(moved[2])).toEqual({ x: 400, y: 400, width: 50, height: 50 });

    // Multi-select rendering chrome draws without throwing
    const ctx = createMockCanvasContext();
    renderAnnotationsToContext(ctx, list, 600, 600, 1, null, true, 1, undefined, sel);
    expect(ctx.strokeRect).toHaveBeenCalled();
  });

  it('annotationCanvasOps computes extended canvas layout and translates annotations for extend & crop', () => {
    const layout = computeExtendedCanvasLayout(800, 600, {
      top: 48,
      right: 48,
      bottom: 48,
      left: 48,
      fillColor: '#FFFFFF',
    });
    expect(layout).toEqual({
      width: 896,
      height: 696,
      offsetX: 48,
      offsetY: 48,
      sourceWidth: 800,
      sourceHeight: 600,
      fillColor: '#FFFFFF',
    });

    // Clamps negative margins safely to 0
    const clampedLayout = computeExtendedCanvasLayout(400, 300, {
      top: -20,
      right: 10,
      bottom: 0,
      left: -5,
      fillColor: '',
    });
    expect(clampedLayout).toMatchObject({
      width: 410,
      height: 300,
      offsetX: 0,
      offsetY: 0,
      fillColor: 'transparent',
    });

    const items: AnnotationItem[] = [
      {
        id: 'p1',
        tool: 'pen',
        color: '#EF4444',
        strokeWidth: 4,
        startX: 100,
        startY: 120,
        endX: 150,
        endY: 160,
        points: [
          { x: 100, y: 120 },
          { x: 150, y: 160 },
        ],
      },
      {
        id: 'c1',
        tool: 'callout',
        color: '#2563EB',
        strokeWidth: 4,
        startX: 200,
        startY: 180,
        endX: 340,
        endY: 240,
        points: [],
        controlX: 230,
        controlY: 270,
        text: '测试气泡',
      },
    ];

    const extended = translateAnnotationsForExtend(items, 48, 32);
    expect(extended[0].points).toEqual([
      { x: 148, y: 152 },
      { x: 198, y: 192 },
    ]);
    expect(extended[1].startX).toBe(248);
    expect(extended[1].startY).toBe(212);
    expect(extended[1].controlX).toBe(278);
    expect(extended[1].controlY).toBe(302);

    const cropped = translateAnnotationsForCrop(extended, 48, 32);
    expect(cropped[0].points).toEqual(items[0].points);
    expect(cropped[1].startX).toBe(200);
    expect(cropped[1].startY).toBe(180);
    expect(cropped[1].controlX).toBe(230);
    expect(cropped[1].controlY).toBe(270);

    // Crop bounds clamping
    expect(clampCropBounds({ x: -10, y: 50, width: 900, height: 700 }, 800, 600)).toEqual({
      x: 0,
      y: 50,
      width: 800,
      height: 550,
    });
  });
});
