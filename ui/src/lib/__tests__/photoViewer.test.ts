import { describe, expect, it } from 'vitest';
import { applySmartEraseToRgba } from '../annotationEngine';
import { applySmartCutoutToRgba, createDefaultCutoutStyle } from '../photoEditor';
import {
  COLLAGE_TEMPLATE_OPTIONS,
  DEFAULT_PHOTO_VIEWER_PREFS,
  PRINT_LAYOUT_OPTIONS,
  VIEWER_BACKDROP_OPTIONS,
  clampPanOffset,
  clampViewerZoom,
  compareNaturalNames,
  computeCursorAnchoredZoom,
  computeImageHistogram,
  computeMinimapViewportRect,
  formatExifSummaryText,
  loadPhotoViewerPrefs,
  minimapNormToPan,
  previewBatchRename,
  removeViewerTab,
  rgbToHex,
  rgbToHslText,
  savePhotoViewerPrefs,
  sortAndFilterSiblings,
  toggleFavoritePath,
  upsertViewerTab,
} from '../photoViewer';
import type { PhotoEditorSession, PhotoSiblingEntry } from '../types';

describe('photoViewer engine', () => {
  it('defaults viewer backdrop to follow_app and migrates v1 prefs to v2 while resetting backdrop to follow_app', () => {
    expect(DEFAULT_PHOTO_VIEWER_PREFS.backdrop).toBe('follow_app');
    expect(VIEWER_BACKDROP_OPTIONS[0].id).toBe('follow_app');
    expect(VIEWER_BACKDROP_OPTIONS[0].label).toBe('随主界面');

    const store = new Map<string, string>();
    const prevStorage = globalThis.localStorage;
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v);
        },
        removeItem: (k: string) => {
          store.delete(k);
        },
      },
    });
    try {
      // Simulate legacy v1 user with obsidian backdrop + custom wheelMode & slideshowIntervalSec
      store.set(
        'pinshot.photoViewer.prefs.v1',
        JSON.stringify({
          backdrop: 'obsidian',
          wheelMode: 'navigate',
          loopNavigation: false,
          slideshowIntervalSec: 8,
        })
      );
      const migrated = loadPhotoViewerPrefs();
      expect(migrated.backdrop).toBe('follow_app');
      expect(migrated.wheelMode).toBe('navigate');
      expect(migrated.loopNavigation).toBe(false);
      expect(migrated.slideshowIntervalSec).toBe(8);

      // Saving persists to v2 and respects explicit v2 backdrop choices
      savePhotoViewerPrefs({ ...migrated, backdrop: 'checker' });
      expect(store.has('pinshot.photoViewer.prefs.v2')).toBe(true);
      expect(loadPhotoViewerPrefs().backdrop).toBe('checker');
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        configurable: true,
        value: prevStorage,
      });
    }
  });

  it('clamps zoom within 5%..1600% and keeps cursor-anchored point stationary on zoom', () => {
    expect(clampViewerZoom(0.001)).toBe(0.05);
    expect(clampViewerZoom(99)).toBe(16);
    expect(clampViewerZoom(1.5)).toBe(1.5);

    // Zooming 2x while cursor is 100px right of center should shift pan by -100px
    const next = computeCursorAnchoredZoom(1.0, 2.0, 0, 0, 100, -50);
    expect(next.panX).toBeCloseTo(-100, 4);
    expect(next.panY).toBeCloseTo(50, 4);
  });

  it('clamps 2D pan offsets and computes Eagle-Eye minimap viewport + click-to-pan round-trip', () => {
    // Smaller than viewport -> centered at (0, 0), minimap hidden
    const smallPan = clampPanOffset(200, -150, 600, 400, 1000, 800);
    expect(smallPan).toEqual({ panX: 0, panY: 0 });
    expect(computeMinimapViewportRect(0, 0, 600, 400, 1000, 800).visible).toBe(false);

    // Larger than viewport -> visible minimap box centered when pan = (0, 0)
    const mm = computeMinimapViewportRect(0, 0, 2000, 1000, 1000, 500);
    expect(mm.visible).toBe(true);
    expect(mm.x).toBeCloseTo(0.25, 3);
    expect(mm.y).toBeCloseTo(0.25, 3);
    expect(mm.w).toBeCloseTo(0.5, 3);
    expect(mm.h).toBeCloseTo(0.5, 3);

    // Clicking top-left corner of minimap pans positively so top-left comes into view
    const cornerPan = minimapNormToPan(0.1, 0.1, 2000, 1000, 1000, 500);
    expect(cornerPan.panX).toBeGreaterThan(0);
    expect(cornerPan.panY).toBeGreaterThan(0);
  });

  it('sorts directory siblings naturally (img2 < img10) and filters by name/format', () => {
    const items: PhotoSiblingEntry[] = [
      { path: '/a/img10.jpg', fileName: 'img10.jpg', formatLabel: 'JPG', fileSizeBytes: 500, modifiedAtMs: 2000, thumbToken: 't1' },
      { path: '/a/img2.png', fileName: 'img2.png', formatLabel: 'PNG', fileSizeBytes: 1500, modifiedAtMs: 1000, thumbToken: 't2' },
      { path: '/a/img1.webp', fileName: 'img1.webp', formatLabel: 'WEBP', fileSizeBytes: 200, modifiedAtMs: 3000, thumbToken: 't3' },
    ];
    expect(compareNaturalNames('img2.jpg', 'img10.jpg')).toBeLessThan(0);

    const byName = sortAndFilterSiblings(items, 'name', true);
    expect(byName.map((s) => s.fileName)).toEqual(['img1.webp', 'img2.png', 'img10.jpg']);

    const bySizeDesc = sortAndFilterSiblings(items, 'size', false);
    expect(bySizeDesc.map((s) => s.fileName)).toEqual(['img2.png', 'img10.jpg', 'img1.webp']);

    const filtered = sortAndFilterSiblings(items, 'name', true, 'png');
    expect(filtered).toHaveLength(1);
    expect(filtered[0].fileName).toBe('img2.png');
  });

  it('computes RGB + luminance histograms and formats eyedropper / batch rename / EXIF text cleanly', () => {
    // 2x2: red, green, blue, white
    const rgba = new Uint8ClampedArray([
      255, 0, 0, 255,
      0, 255, 0, 255,
      0, 0, 255, 255,
      128, 128, 128, 255,
    ]);
    const hist = computeImageHistogram(rgba, 2, 2);
    expect(hist.r[255]).toBe(1);
    expect(hist.g[255]).toBe(1);
    expect(hist.b[255]).toBe(1);
    expect(hist.r[128]).toBe(1);
    expect(hist.maxCount).toBeGreaterThanOrEqual(1);

    expect(rgbToHex(15, 160, 255)).toBe('#0FA0FF');
    expect(rgbToHslText(255, 0, 0)).toBe('HSL(0°, 100%, 50%)');

    const renamed = previewBatchRename(['DSC01.JPG', 'DSC02.PNG'], true, 'Trip', 5, 3, 'webp');
    expect(renamed).toEqual([
      { before: 'DSC01.JPG', after: 'Trip_005.webp' },
      { before: 'DSC02.PNG', after: 'Trip_006.webp' },
    ]);

    const mockSession: PhotoEditorSession = {
      sessionId: 's1',
      frameId: 'f1',
      sourcePath: 'C:/Photos/test.jpg',
      fileName: 'test.jpg',
      formatLabel: 'JPEG',
      width: 4000,
      height: 3000,
      originalWidth: 4000,
      originalHeight: 3000,
      fileSizeBytes: 2_500_000,
      exifOrientation: 1,
      canOverwriteOriginal: true,
      svgDataUrl: null,
      siblings: [],
      currentSiblingIndex: 0,
      openedAt: 1,
      isAnimated: false,
      frameCount: 1,
      frameDelaysMs: [],
      rawMediaToken: null,
      createdAtMs: 0,
      modifiedAtMs: 0,
      folderPath: 'C:/Photos',
      exif: {
        hasExif: true,
        cameraMake: 'SONY',
        cameraModel: 'ILCE-7M4',
        lensModel: 'FE 35mm F1.4 GM',
        dateTaken: '2026:10:01 12:30:00',
        exposureTime: '1/500 s',
        fNumber: 'f/1.4',
        iso: 100,
        focalLength: '35 mm',
        focalLength35mm: '35 mm',
        exposureBias: '0 EV',
        flash: '未闪光',
        whiteBalance: '自动白平衡',
        meteringMode: '评价/矩阵测光',
        colorSpace: 'sRGB',
        software: '',
        dpiX: 300,
        dpiY: 300,
        gpsLat: 31.2304,
        gpsLon: 121.4737,
      },
    };
    const summary = formatExifSummaryText(mockSession, '2.38 MB');
    expect(summary).toContain('SONY ILCE-7M4');
    expect(summary).toContain('f/1.4');
    expect(summary).toContain('1/500 s');
    expect(summary).toContain('ISO 100');
    expect(summary).toContain('31.230400, 121.473700');
  });

  it('manages multi-tab viewer sessions, favorites, smart cutout & boundary-diffusion magic eraser', () => {
    const baseSess = (id: string, p: string, name: string): PhotoEditorSession => ({
      sessionId: id,
      frameId: `f_${id}`,
      sourcePath: p,
      fileName: name,
      formatLabel: 'PNG',
      width: 800,
      height: 600,
      originalWidth: 800,
      originalHeight: 600,
      fileSizeBytes: 1024,
      exifOrientation: 1,
      canOverwriteOriginal: true,
      svgDataUrl: null,
      siblings: [],
      currentSiblingIndex: 0,
      openedAt: 1,
      isAnimated: false,
      frameCount: 1,
      frameDelaysMs: [],
      rawMediaToken: null,
      createdAtMs: 0,
      modifiedAtMs: 0,
      folderPath: 'C:/Photos',
      exif: {
        hasExif: false,
        cameraMake: '',
        cameraModel: '',
        lensModel: '',
        dateTaken: '',
        exposureTime: '',
        fNumber: '',
        iso: null,
        focalLength: '',
        focalLength35mm: '',
        exposureBias: '',
        flash: '',
        whiteBalance: '',
        meteringMode: '',
        colorSpace: '',
        software: '',
        dpiX: null,
        dpiY: null,
        gpsLat: null,
        gpsLon: null,
      },
    });

    const t1 = upsertViewerTab([], baseSess('1', 'C:/a.png', 'a.png'));
    const t2 = upsertViewerTab(t1.tabs, baseSess('2', 'C:/b.pdf', 'b.pdf'));
    expect(t2.tabs).toHaveLength(2);
    expect(t2.activeTabId).toBe('path:C:/b.pdf');

    const closed = removeViewerTab(t2.tabs, 'path:C:/b.pdf', t2.activeTabId);
    expect(closed.tabs).toHaveLength(1);
    expect(closed.nextActiveTab?.path).toBe('C:/a.png');

    const fav1 = toggleFavoritePath([], 'C:/a.png');
    expect(fav1).toEqual(['C:/a.png']);
    expect(toggleFavoritePath(fav1, 'C:/a.png')).toEqual([]);
    expect(COLLAGE_TEMPLATE_OPTIONS.length).toBeGreaterThanOrEqual(7);
    expect(PRINT_LAYOUT_OPTIONS.map((p) => p.perPage)).toEqual([1, 2, 4, 9]);

    // Smart Cutout removes outer white backdrop while keeping center subject
    const w = 24;
    const h = 24;
    const rgba = new Uint8ClampedArray(w * h * 4).fill(255);
    for (let y = 8; y < 16; y++) {
      for (let x = 8; x < 16; x++) {
        const o = (y * w + x) * 4;
        rgba[o] = 20;
        rgba[o + 1] = 40;
        rgba[o + 2] = 180;
        rgba[o + 3] = 255;
      }
    }
    applySmartCutoutToRgba(rgba, w, h, {
      ...createDefaultCutoutStyle(),
      enabled: true,
      tolerance: 40,
      feather: 10,
      backdropMode: 'id_red',
    });
    expect(rgba[0]).toBe(217);
    expect(rgba[1]).toBe(45);
    expect(rgba[(12 * w + 12) * 4 + 2]).toBe(180);

    // Boundary-diffusion Magic Eraser smoothly heals gradient instead of leaving a flat solid block
    const gw = 20;
    const gh = 20;
    const grad = new Uint8ClampedArray(gw * gh * 4);
    for (let y = 0; y < gh; y++) {
      for (let x = 0; x < gw; x++) {
        const o = (y * gw + x) * 4;
        const v = Math.round((x / (gw - 1)) * 200);
        grad[o] = v;
        grad[o + 1] = v;
        grad[o + 2] = v;
        grad[o + 3] = 255;
      }
    }
    // Paint red watermark in center 6..14
    for (let y = 6; y < 14; y++) {
      for (let x = 6; x < 14; x++) {
        const o = (y * gw + x) * 4;
        grad[o] = 255;
        grad[o + 1] = 0;
        grad[o + 2] = 0;
      }
    }
    applySmartEraseToRgba(grad, gw, gh, { x: 6, y: 6, width: 8, height: 8 });
    const leftHealed = grad[(10 * gw + 7) * 4];
    const rightHealed = grad[(10 * gw + 12) * 4];
    expect(rightHealed).toBeGreaterThan(leftHealed);
  });
});
