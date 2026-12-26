import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  EXTENDED_ARCHIVE_EXTENSIONS_V18,
  ICO_SIZE_PRESETS,
  LONG_PAGE_ASPECT_PRESETS,
  clampCustomGridDimsV18,
  computeSmartLongPageIdealHeight,
  exportPhotoCadVector,
  exportPhotoMultiSizeIco,
  filterCadSceneByLayoutAndLayers,
  isExtendedArchivePathV18,
  isLosslessMetadataFormatV18,
  normalizeIcoSizesV18,
  photoSliceCustomGridV18,
  photoSliceLongImageSmartPages,
  type CadVectorSceneV17,
} from '../apiPhotoV17';

const invokeMock = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(),
  save: vi.fn(),
}));

afterEach(() => {
  invokeMock.mockReset();
});

describe('PinShot v1.18 Deep Format & CAD / Grid Studio Parity', () => {
  it('Item #5: normalizes multi-size ICO layers (16..256) and invokes export_photo_multi_size_ico', async () => {
    expect([...ICO_SIZE_PRESETS]).toEqual([16, 32, 48, 64, 128, 256]);
    expect(normalizeIcoSizesV18([256, 32, 32, 0, 512, 16, 48])).toEqual([16, 32, 48, 256]);
    expect(normalizeIcoSizesV18([])).toEqual([16, 32, 48, 64, 128, 256]);

    invokeMock.mockResolvedValueOnce({
      savedPath: 'C:/tmp/app.ico',
      sizes: [16, 32, 48, 256],
      layerCount: 4,
      fileSizeBytes: 8192,
    });
    const res = await exportPhotoMultiSizeIco({
      sourcePath: 'C:/tmp/logo.png',
      sizes: [256, 48, 16, 32, 32],
      targetPath: 'C:/tmp/app.ico',
    });
    expect(res.layerCount).toBe(4);
    expect(invokeMock).toHaveBeenCalledWith('export_photo_multi_size_ico', {
      request: {
        sourcePath: 'C:/tmp/logo.png',
        sizes: [16, 32, 48, 256],
        targetPath: 'C:/tmp/app.ico',
      },
    });
  });

  it('Item #6: recognizes all 6 lossless orientation, privacy-strip and timestamp formats', () => {
    for (const fmt of ['jpg', 'JPEG', 'png', 'WebP', 'tif', 'TIFF', 'heic', 'HEIF', 'avif']) {
      expect(isLosslessMetadataFormatV18(fmt)).toBe(true);
    }
    for (const unsupported of ['bmp', 'gif', 'svg', 'dxf', '']) {
      expect(isLosslessMetadataFormatV18(unsupported)).toBe(false);
    }
  });

  it('Item #8: detects extended archive formats (.epub, .tar, .tar.gz, .tgz, .tar.zst, .7z, .zip)', () => {
    expect(EXTENDED_ARCHIVE_EXTENSIONS_V18).toContain('epub');
    expect(EXTENDED_ARCHIVE_EXTENSIONS_V18).toContain('tar');
    expect(EXTENDED_ARCHIVE_EXTENSIONS_V18).toContain('tgz');
    expect(EXTENDED_ARCHIVE_EXTENSIONS_V18).toContain('zst');

    expect(isExtendedArchivePathV18('/books/manga.epub')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\bundle.tar')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\bundle.tar.gz')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\bundle.tgz')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\bundle.tar.zst')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\pack.7z')).toBe(true);
    expect(isExtendedArchivePathV18('D:\\photos\\photo.png')).toBe(false);
    expect(isExtendedArchivePathV18('D:\\photos\\plain.gz')).toBe(false);
  });

  it('Item #9: clamps custom N×M grid (1..12), computes smart long-image page height, and invokes commands', async () => {
    expect(clampCustomGridDimsV18(1, 5)).toEqual({ rows: 1, cols: 5 });
    expect(clampCustomGridDimsV18(0, 99)).toEqual({ rows: 1, cols: 12 });
    expect(clampCustomGridDimsV18(12, 12)).toEqual({ rows: 12, cols: 12 });

    expect(LONG_PAGE_ASPECT_PRESETS.map((p) => p.id)).toEqual(['3:4', '9:16', '1:1', 'A4']);
    expect(computeSmartLongPageIdealHeight(900, '3:4')).toBe(1200);
    expect(computeSmartLongPageIdealHeight(900, '9:16')).toBe(1600);
    expect(computeSmartLongPageIdealHeight(900, '1:1')).toBe(900);
    expect(computeSmartLongPageIdealHeight(1000, 'A4')).toBe(1414);

    invokeMock.mockResolvedValueOnce({
      targetDir: 'C:/out',
      rows: 1,
      cols: 5,
      cellWidth: 400,
      cellHeight: 400,
      savedPaths: ['C:/out/card_01.png'],
      previewTiles: ['data:image/jpeg;base64,AA=='],
    });
    await photoSliceCustomGridV18({
      sourcePath: 'C:/in/banner.png',
      rows: 1,
      cols: 5,
      squareCells: false,
      cornerRadiusPx: 16,
      outerPaddingPx: 12,
      gapPx: 6,
      backgroundHex: '#FFFFFF',
      targetDir: 'C:/out',
    });
    expect(invokeMock).toHaveBeenCalledWith('photo_slice_social_grid', {
      request: expect.objectContaining({
        rows: 1,
        cols: 5,
        cornerRadiusPx: 16,
        outerPaddingPx: 12,
        gapPx: 6,
      }),
    });

    invokeMock.mockResolvedValueOnce({
      targetDir: 'C:/out',
      aspectPreset: '3:4',
      pageCount: 3,
      cutYs: [1180, 2376, 3400],
      savedPaths: ['C:/out/p01.png', 'C:/out/p02.png', 'C:/out/p03.png'],
      previewTiles: [],
    });
    const paged = await photoSliceLongImageSmartPages({
      sourcePath: 'C:/in/long.png',
      aspectPreset: '3:4',
      searchBandPct: 0.12,
      cornerRadiusPx: 12,
      outerPaddingPx: 16,
      backgroundHex: '#FFFFFF',
      targetDir: 'C:/out',
    });
    expect(paged.pageCount).toBe(3);
    expect(invokeMock).toHaveBeenCalledWith('photo_slice_long_image_smart_pages', {
      request: expect.objectContaining({ aspectPreset: '3:4', searchBandPct: 0.12 }),
    });
  });

  it('Item #10: filters CAD scene by Model/Paper-Space layout and layer visibility and invokes vector export', async () => {
    const sampleScene: CadVectorSceneV17 = {
      formatVersion: 'DXF 矢量图纸',
      layers: [
        { name: 'WALL', colorHex: '#38BDF8', visible: true, entityCount: 1 },
        { name: 'DIM', colorHex: '#FACC15', visible: true, entityCount: 1 },
      ],
      entities: [
        { kind: 'line', layer: 'WALL', colorHex: '#38BDF8', x1: 0, y1: 0, x2: 100, y2: 0 },
        { kind: 'circle', layer: 'DIM', colorHex: '#FACC15', cx: 50, cy: 50, r: 20 },
      ],
      texts: [
        {
          layer: 'WALL',
          colorHex: '#38BDF8',
          text: 'ROOM A',
          x: 10,
          y: 10,
          height: 5,
          rotationDeg: 0,
        },
        {
          layer: 'DIM',
          colorHex: '#FACC15',
          text: 'SHEET 1',
          x: 50,
          y: 50,
          height: 5,
          rotationDeg: 0,
        },
      ],
      minX: 0,
      minY: 0,
      maxX: 100,
      maxY: 100,
      hasVectorEntities: true,
      backdropPngDataUrl: null,
      backdropWidth: 0,
      backdropHeight: 0,
      hatches: [],
      decompressionMode: 'dxf_v17_expanded',
      decompressedSections: [],
      blocksDefined: 0,
      insertsExpanded: 0,
      splinesSampled: 0,
      ellipsesSampled: 0,
      dimensionsParsed: 0,
      layouts: ['Model', 'Layout1'],
      entityLayouts: ['Model', 'Layout1'],
      textLayouts: ['Model', 'Layout1'],
      hatchLayouts: [],
    };

    const modelOnly = filterCadSceneByLayoutAndLayers(sampleScene, 'Model', {
      WALL: true,
      DIM: true,
    });
    expect(modelOnly.entities).toHaveLength(1);
    expect(modelOnly.entities[0].kind).toBe('line');
    expect(modelOnly.texts.map((t) => t.text)).toEqual(['ROOM A']);

    const layout1HiddenDim = filterCadSceneByLayoutAndLayers(sampleScene, 'Layout1', {
      WALL: true,
      DIM: false,
    });
    expect(layout1HiddenDim.entities).toHaveLength(0);
    expect(layout1HiddenDim.texts).toHaveLength(0);

    invokeMock.mockResolvedValueOnce({
      savedPath: 'C:/out/plan.svg',
      format: 'SVG',
      bytesWritten: 2048,
    });
    const svgRes = await exportPhotoCadVector({
      filePath: 'C:/in/plan.dxf',
      outputFormat: 'svg',
      activeLayout: 'Model',
      visibleLayers: ['WALL'],
      lightPaper: true,
      targetPath: 'C:/out/plan.svg',
    });
    expect(svgRes.format).toBe('SVG');
    expect(invokeMock).toHaveBeenCalledWith('export_photo_cad_vector', {
      request: expect.objectContaining({
        outputFormat: 'svg',
        activeLayout: 'Model',
        visibleLayers: ['WALL'],
      }),
    });
  });
});
