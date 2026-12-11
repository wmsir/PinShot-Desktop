import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  TEXT_BG_PRESETS,
  clampTextEditorPosition,
  computeTextFontSize,
  getAnnotationBounds,
  hitTestAnnotation,
  isLightHexColor,
  moveAnnotation,
  normalizeTextBackgroundColor,
  renderAnnotationsToContext,
  type AnnotationItem,
} from '../annotationEngine';

describe('v1.3.3 inline text annotation engine & WebView2 regression guards', () => {
  it('computes consistent WYSIWYG text font sizes across all stroke presets', () => {
    expect(computeTextFontSize(1)).toBe(15);
    expect(computeTextFontSize(2)).toBe(16);
    expect(computeTextFontSize(4)).toBe(22);
    expect(computeTextFontSize(6)).toBe(28);
    expect(computeTextFontSize(10)).toBe(40);
  });

  it('classifies light vs dark annotation hex colors accurately for contrast backdrops', () => {
    expect(isLightHexColor('#FFFFFF')).toBe(true);
    expect(isLightHexColor('#F59E0B')).toBe(true);
    expect(isLightHexColor('#111827')).toBe(false);
    expect(isLightHexColor('#EF4444')).toBe(false);
    expect(isLightHexColor('#2563EB')).toBe(false);
    expect(isLightHexColor('invalid')).toBe(false);
  });

  it('clamps inline text editor position strictly inside viewport bounds', () => {
    expect(clampTextEditorPosition(120, 200, 1920, 1080)).toEqual({ left: 120, top: 200 });
    expect(clampTextEditorPosition(-40, -10, 1920, 1080)).toEqual({ left: 8, top: 8 });
    expect(clampTextEditorPosition(1900, 1060, 1920, 1080, 240, 96)).toEqual({
      left: 1920 - 240 - 8,
      top: 1080 - 96 - 8,
    });
    // Tiny viewport fallback still stays at >= 8px margin
    expect(clampTextEditorPosition(50, 50, 200, 80, 240, 96)).toEqual({ left: 8, top: 8 });
  });

  it('computes accurate multiline CJK text bounds, hit-tests, and moves cleanly', () => {
    const textItem: AnnotationItem = {
      id: 'txt_1',
      tool: 'text',
      color: '#111827',
      strokeWidth: 4,
      startX: 100,
      startY: 120,
      endX: 220,
      endY: 152,
      points: [],
      text: '第一步：点击这里\n第二步：确认保存 (OK)',
      fontSize: computeTextFontSize(4),
    };

    const bounds = getAnnotationBounds(textItem);
    expect(bounds.x).toBe(90);
    expect(bounds.y).toBe(114);
    expect(bounds.width).toBeGreaterThan(200);
    expect(bounds.height).toBeGreaterThan(60);

    // Hit inside the 2-line CJK box succeeds; outside misses
    expect(hitTestAnnotation([textItem], 160, 145)).toEqual({ itemId: 'txt_1', handle: null });
    expect(hitTestAnnotation([textItem], 20, 20)).toBeNull();

    // Moving shifts coordinates & bounds identically
    const moved = moveAnnotation(textItem, 50, -20);
    expect(moved.startX).toBe(150);
    expect(moved.startY).toBe(100);
    expect(hitTestAnnotation([moved], 210, 125)).toEqual({ itemId: 'txt_1', handle: null });
  });

  it('enforces WebView2 focus, IME, user-select, and non-blur static guards across UI sources', () => {
    const overlaySrc = readFileSync(
      resolve(__dirname, '../../views/CaptureOverlayView.svelte'),
      'utf8'
    );
    const toolbarSrc = readFileSync(
      resolve(__dirname, '../../components/FloatingToolbar.svelte'),
      'utf8'
    );
    const tokensCss = readFileSync(
      resolve(__dirname, '../styles/tokens.css'),
      'utf8'
    );

    // Regression 1: NEVER destroy textDraft via textarea onblur (WebView2 mousedown race)
    expect(overlaySrc).not.toMatch(/onblur\s*=\s*\{[^}]*commitTextDraft/);
    // Regression 2: Prevent canvas mousedown from stealing focus when opening or committing textDraft
    expect(overlaySrc).toMatch(/if\s*\(textDraft\)\s*\{\s*e\.preventDefault\(\);\s*commitTextDraft\(\);\s*return;\s*\}/);
    expect(overlaySrc).toMatch(/if\s*\(activeTool\s*===\s*'text'\)\s*\{\s*e\.preventDefault\(\);/);
    // Regression 3: Guard CJK IME composition before Ctrl+Enter / Esc handling
    expect(overlaySrc).toMatch(/e\.isComposing\s*\|\|\s*e\.keyCode\s*===\s*229/);
    // Regression 4: Explicit confirm/cancel buttons exist with aria-labels
    expect(overlaySrc).toContain('aria-label="确认添加文字标注"');
    expect(overlaySrc).toContain('aria-label="取消本次文字标注"');
    // Regression 5: FloatingToolbar color/stroke controls prevent default mousedown blur
    expect(toolbarSrc).toMatch(/class="swatch-btn"[\s\S]*?onmousedown=\{\(e\)\s*=>\s*\{\s*e\.preventDefault\(\);\s*e\.stopPropagation\(\);/);
    expect(toolbarSrc).toMatch(/class="stroke-btn"[\s\S]*?onmousedown=\{\(e\)\s*=>\s*\{\s*e\.preventDefault\(\);\s*e\.stopPropagation\(\);/);
    // Regression 6: tokens.css explicitly resets user-select: text on input, textarea
    expect(tokensCss).toMatch(/input,\s*textarea\s*\{[\s\S]*?user-select:\s*text;/);
    // Regression 7 (Pass 1 P1): Color/stroke updates never mutate stored annotation while textDraft is open
    expect(overlaySrc).toMatch(/function handleSelectColor[\s\S]*?if\s*\(!textDraft\s*&&\s*selectedAnnId\s*&&\s*activeTool\s*===\s*'select'\)/);
    expect(overlaySrc).toMatch(/function handleSelectStroke[\s\S]*?if\s*\(!textDraft\s*&&\s*selectedAnnId\s*&&\s*activeTool\s*===\s*'select'\)/);
    // Regression 8 (Pass 1 P2): Refocus textarea on 'text' tool click, prevent wrapper blur, and support window Ctrl+Enter
    expect(overlaySrc).toMatch(/if\s*\(tool\s*===\s*'text'\s*&&\s*textDraft\)\s*\{\s*textAreaEl\?\.focus\(\);\s*return;\s*\}/);
    expect(overlaySrc).toMatch(/if\s*\(e\.target\s*!==\s*textAreaEl\)\s*\{\s*e\.preventDefault\(\);\s*\}/);
    expect(overlaySrc).toMatch(/function handleKeyDown[\s\S]*?if\s*\(textDraft\)[\s\S]*?\(e\.ctrlKey\s*\|\|\s*e\.metaKey\)\s*&&\s*e\.key\s*===\s*'Enter'[\s\S]*?commitTextDraft\(\);/);
    // Regression 9 (v1.3.5): handleSelectTextBg also guards !textDraft so canceling re-edit never mutates stored annotation
    expect(overlaySrc).toMatch(/function handleSelectTextBg[\s\S]*?if\s*\(!textDraft\s*&&\s*selectedAnnId\s*&&\s*activeTool\s*===\s*'select'/);
    expect(overlaySrc).toContain("showTextBgControl={activeTool === 'text' || Boolean(textDraft) || (activeTool === 'select' && selectedTextAnnotation !== null)}");
    expect(toolbarSrc).toMatch(/class="bg-swatch-btn"[\s\S]*?onmousedown=\{\(e\)\s*=>\s*\{\s*e\.preventDefault\(\);\s*e\.stopPropagation\(\);/);
    // Regression 10 (v1.4.1): Native OS foreground focus activation, Enter commit (Shift+Enter newline),
    // WebView2 non-zero-alpha hit-test backing, and misclick guard when activeTool === 'text'
    expect(overlaySrc).toContain('focusOverlayWindow()');
    expect(overlaySrc).toContain("e.key === 'Enter' && !e.shiftKey && !e.altKey");
    expect(overlaySrc).toContain('rgba(15, 23, 42, 0.04)');
    expect(overlaySrc).toMatch(/if\s*\(!isInsideSelection\(x,\s*y\)\)\s*\{\s*if\s*\(activeTool\s*===\s*'text'\)/);
  });

  it('normalizes text background presets with transparent default and renders transparent vs filled text accurately', () => {
    expect(TEXT_BG_PRESETS[0].value).toBe('transparent');
    expect(normalizeTextBackgroundColor(undefined)).toBe('transparent');
    expect(normalizeTextBackgroundColor(null)).toBe('transparent');
    expect(normalizeTextBackgroundColor('')).toBe('transparent');
    expect(normalizeTextBackgroundColor('transparent')).toBe('transparent');
    expect(normalizeTextBackgroundColor('none')).toBe('transparent');
    expect(normalizeTextBackgroundColor('#fef3c7')).toBe('#FEF3C7');
    expect(normalizeTextBackgroundColor('rgb(1,2,3)')).toBe('transparent');

    const makeMockCtx = () => {
      const fills: string[] = [];
      const texts: string[] = [];
      const ctx = {
        fillStyle: '',
        strokeStyle: '',
        lineWidth: 1,
        lineCap: 'round',
        lineJoin: 'round',
        font: '',
        textAlign: 'left',
        textBaseline: 'top',
        shadowColor: 'transparent',
        shadowBlur: 0,
        shadowOffsetX: 0,
        shadowOffsetY: 0,
        save: () => {},
        restore: () => {},
        scale: () => {},
        beginPath: () => {},
        moveTo: () => {},
        lineTo: () => {},
        quadraticCurveTo: () => {},
        closePath: () => {},
        fill: () => {
          fills.push(String(ctx.fillStyle));
        },
        stroke: () => {},
        measureText: (s: string) => ({ width: s.length * 16 }),
        fillText: (s: string) => {
          texts.push(s);
        },
      };
      return { ctx: ctx as unknown as CanvasRenderingContext2D, fills, texts };
    };

    // 1. Default / undefined / 'transparent' -> draws text directly with ZERO pill fill()
    const transparentItem: AnnotationItem = {
      id: 'txt_tr',
      tool: 'text',
      color: '#EF4444',
      strokeWidth: 4,
      startX: 40,
      startY: 50,
      endX: 160,
      endY: 82,
      points: [],
      text: '默认透明文字',
      fontSize: computeTextFontSize(4),
    };
    const mock1 = makeMockCtx();
    renderAnnotationsToContext(mock1.ctx, [transparentItem], 800, 600, 1);
    expect(mock1.fills).toHaveLength(0);
    expect(mock1.texts).toEqual(['默认透明文字']);

    // 2. Explicit hex background (#FEF3C7) -> draws rounded pill fill() with rgba(254, 243, 199, 0.92) + text
    const filledItem: AnnotationItem = {
      ...transparentItem,
      id: 'txt_bg',
      backgroundColor: '#FEF3C7',
      text: '浅黄底文字',
    };
    const mock2 = makeMockCtx();
    renderAnnotationsToContext(mock2.ctx, [filledItem], 800, 600, 1);
    expect(mock2.fills).toEqual(['rgba(254, 243, 199, 0.92)']);
    expect(mock2.texts).toEqual(['浅黄底文字']);
  });
});
