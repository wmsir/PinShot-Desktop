import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(async () => null),
  save: vi.fn(async () => null),
}));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn(() => ({})) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));

import { invoke } from '@tauri-apps/api/core';
import {
  computeCenteredScroll,
  findBlockAtPoint,
  isBoxVisibleInStage,
  normalizeLtrbBox,
  normalizeXywhBounds,
  orderBlocksReadingOrder,
  rebuildTextFromLines,
  replaceLineInText,
  stepLineIndex,
  type NormRect,
} from '../../views/OcrResultView.svelte';
import {
  buildMergedTablePayload,
  CLOUD_SOURCE_PRESETS_V18,
  cloudTokenOnlyHint,
  countRepeatedHeaders,
  defaultEndpointForCloudPreset,
  describeBookDewarpResult,
  docBookDewarpV18,
  docConvertPdfToRichDocV18,
  docExportMergedTablesXlsxV18,
  docPdfGenerateSigningCertV18,
  docPdfSignDigitalV18,
  fileExtLower,
  isOfficeToPdfSupported,
  mergeCloudPresetsV18,
  normalizeSigningAlgorithm,
  oauthProviderForSource,
  OFFICE_TO_PDF_EXTS,
  richDocDefaultName,
  richDocFormatFilters,
  sanitizeSheetName,
  SIGNING_ALGORITHMS,
  withSigningAlgorithm,
} from '../../components/DocStudioTab.svelte';

describe('docV18 proofreading geometry (OcrResultView / DocStudioTab)', () => {
  it('normalizes pixel boxes and clamps to the image', () => {
    const n = normalizeLtrbBox({ left: 300, top: 100, right: 100, bottom: 50 }, 1000, 500);
    expect(n.x).toBeCloseTo(0.1);
    expect(n.y).toBeCloseTo(0.1);
    expect(n.w).toBeCloseTo(0.2);
    expect(n.h).toBeCloseTo(0.1);
    const r = normalizeXywhBounds({ x: 900, y: -10, width: 300, height: 60 }, 1000, 500);
    expect(r.x).toBeCloseTo(0.9);
    expect(r.w).toBeCloseTo(0.1);
    expect(r.y).toBe(0);
    expect(normalizeLtrbBox({ left: 1, top: 1, right: 2, bottom: 2 }, 0, 0)).toEqual({
      x: 0,
      y: 0,
      w: 0,
      h: 0,
    });
  });

  it('computes scroll offsets that center a box inside the stage, clamped to range', () => {
    const img = { left: 8, top: 8, width: 2000, height: 1000 };
    const stage = { width: 400, height: 300, scrollWidth: 2016, scrollHeight: 1016 };
    const box: NormRect = { x: 0.5, y: 0.5, w: 0.1, h: 0.04 };
    expect(computeCenteredScroll(box, img, stage, { left: 0, top: 0 })).toEqual({
      left: 908,
      top: 378,
    });
    const scrolled = { ...img, left: img.left - 500, top: img.top - 200 };
    expect(computeCenteredScroll(box, scrolled, stage, { left: 500, top: 200 })).toEqual({
      left: 908,
      top: 378,
    });
    expect(
      computeCenteredScroll({ x: 0, y: 0, w: 0.01, h: 0.01 }, img, stage, { left: 0, top: 0 })
    ).toEqual({ left: 0, top: 0 });
    expect(
      computeCenteredScroll({ x: 0.98, y: 0.98, w: 0.02, h: 0.02 }, img, stage, {
        left: 0,
        top: 0,
      })
    ).toEqual({ left: 1616, top: 716 });
  });

  it('reports whether a box is already fully visible', () => {
    const img = { left: 0, top: 0, width: 400, height: 300 };
    const stage = { width: 400, height: 300 };
    expect(isBoxVisibleInStage({ x: 0.25, y: 0.25, w: 0.2, h: 0.1 }, img, stage)).toBe(true);
    expect(isBoxVisibleInStage({ x: 0.95, y: 0.25, w: 0.2, h: 0.1 }, img, stage)).toBe(false);
  });

  it('finds the block under a point, preferring the smallest containing box', () => {
    const blocks = [
      { id: 'para', rect: { x: 0.1, y: 0.1, w: 0.8, h: 0.5 } },
      { id: 'line', rect: { x: 0.2, y: 0.2, w: 0.3, h: 0.05 } },
      { id: 'far', rect: { x: 0.8, y: 0.8, w: 0.1, h: 0.05 } },
    ];
    expect(findBlockAtPoint(blocks, 0.3, 0.22)).toBe('line');
    expect(findBlockAtPoint(blocks, 0.7, 0.5)).toBe('para');
    expect(findBlockAtPoint(blocks, 0.795, 0.82, 0.01)).toBe('far');
    expect(findBlockAtPoint(blocks, 0.02, 0.95)).toBeNull();
  });

  it('orders boxes in reading order with row grouping and two-column mode', () => {
    const r = (id: string, x: number, y: number): { id: string; rect: NormRect } => ({
      id,
      rect: { x, y, w: 0.3, h: 0.04 },
    });
    const shuffled = [
      r('b2', 0.55, 0.205),
      r('a1', 0.05, 0.1),
      r('b1', 0.05, 0.2),
      r('a2', 0.55, 0.098),
    ];
    expect(orderBlocksReadingOrder(shuffled, (b) => b.rect).map((b) => b.id)).toEqual([
      'a1',
      'a2',
      'b1',
      'b2',
    ]);
    expect(orderBlocksReadingOrder(shuffled, (b) => b.rect, true).map((b) => b.id)).toEqual([
      'a1',
      'b1',
      'a2',
      'b2',
    ]);
    expect(orderBlocksReadingOrder([], (b: { rect: NormRect }) => b.rect)).toEqual([]);
  });

  it('rebuilds text, steps line indices and replaces lines inside merged paragraphs', () => {
    expect(rebuildTextFromLines(['第一行', '  ', '第二\n行 ', '第三行'])).toBe(
      '第一行\n第二 行\n第三行'
    );
    expect(stepLineIndex(-1, 1, 3)).toBe(0);
    expect(stepLineIndex(2, 1, 3)).toBe(2);
    expect(stepLineIndex(0, -1, 3)).toBe(0);
    expect(stepLineIndex(-1, -1, 3)).toBe(2);
    expect(stepLineIndex(0, 1, 0)).toBe(-1);

    const text = '合计 100 元。备注 100 元。';
    expect(replaceLineInText(text, '100', '200', 12)).toEqual({
      text: '合计 100 元。备注 200 元。',
      index: 12,
    });
    expect(replaceLineInText(text, '100', '200', 0).text).toBe('合计 200 元。备注 100 元。');
    expect(replaceLineInText('ab', '', 'X', 1)).toEqual({ text: 'aXb', index: 1 });
    expect(replaceLineInText('ab', 'zz', 'X', 1)).toEqual({ text: 'ab', index: -1 });
  });
});

describe('docV18 tables, formats, signing, cloud & IPC contracts', () => {
  it('builds merged table payloads with padded rows and unique safe sheet names', () => {
    const payload = buildMergedTablePayload(
      [
        { rows: [['名称', '金额'], ['A', '1']], columnCount: 2 },
        { rows: [['', ''], [' ', '']], columnCount: 2 },
        { rows: [['名称', '金额', '备注'], ['B']], columnCount: 3 },
        { rows: [['x']], columnCount: 1 },
      ],
      'multi_sheet',
      'C:/out.xlsx',
      ['报销/明细', 'empty', '报销:明细', 'a'.repeat(40)]
    );
    expect(payload.tables).toHaveLength(3);
    expect(payload.tables[1].rows[1]).toEqual(['B', '', '']);
    expect(payload.sheetNames).toEqual(['报销 明细', '报销 明细_2', 'a'.repeat(31)]);
    expect(payload.targetPath).toBe('C:/out.xlsx');

    const append = buildMergedTablePayload(
      [{ rows: [['h']], columnCount: 1 }],
      'append_same_header',
      'x.xlsx'
    );
    expect(append.sheetNames).toBeNull();
    expect(sanitizeSheetName('  [*]  ', '表格1')).toBe('表格1');
    expect(
      countRepeatedHeaders([
        { rows: [['名称', '金额'], ['A', '1']], columnCount: 2 },
        { rows: [['名 称', '金额'], ['B', '2']], columnCount: 2 },
        { rows: [['其他', '列'], ['C', '3']], columnCount: 2 },
      ])
    ).toBe(1);
  });

  it('exposes office-to-PDF extensions and rich document filters', () => {
    for (const ext of [
      'doc',
      'wps',
      'xls',
      'et',
      'ppt',
      'dps',
      'rtf',
      'epub',
      'html',
      'htm',
      'xhtml',
      'docx',
      'md',
      'csv',
    ]) {
      expect(OFFICE_TO_PDF_EXTS as readonly string[]).toContain(ext);
    }
    expect(isOfficeToPdfSupported('C:\\docs\\报告.WPS')).toBe(true);
    expect(isOfficeToPdfSupported('/tmp/book.epub')).toBe(true);
    expect(isOfficeToPdfSupported('/tmp/photo.png')).toBe(false);
    expect(fileExtLower('/a.b/noext')).toBe('');
    expect(richDocFormatFilters('epub')).toEqual({
      name: 'EPUB 电子书 (.epub)',
      extensions: ['epub'],
    });
    expect(richDocFormatFilters('html').extensions).toEqual(['html', 'htm']);
    expect(richDocDefaultName('D:\\a\\合同.PDF', 'rtf', 'v1')).toBe('合同_v1.rtf');
  });

  it('maps all 8 cloud OAuth providers and keeps new presets on kind cloud_alist + presetId', () => {
    expect(oauthProviderForSource('aliyun_drive')).toBe('aliyun_drive');
    expect(oauthProviderForSource('baidu_netdisk')).toBe('baidu_netdisk');
    expect(oauthProviderForSource('one_drive')).toBe('onedrive');
    expect(oauthProviderForSource('onedrive')).toBe('onedrive');
    expect(oauthProviderForSource('quark_drive')).toBe('quark_drive');
    expect(oauthProviderForSource('tianyi_cloud', 'cloud_alist')).toBe('tianyi_cloud');
    expect(oauthProviderForSource('drive115', 'cloud_alist')).toBe('drive115');
    expect(oauthProviderForSource('google_drive', 'cloud_alist')).toBe('google_drive');
    expect(oauthProviderForSource('dropbox', 'cloud_alist')).toBe('dropbox');
    expect(oauthProviderForSource('web_dav')).toBeNull();
    expect(oauthProviderForSource('emby')).toBeNull();

    expect(cloudTokenOnlyHint('tianyi_cloud', 'cloud_alist')).toContain('WebDAV');
    expect(cloudTokenOnlyHint('quark_drive')).toContain('WebDAV');
    expect(cloudTokenOnlyHint('dropbox', 'cloud_alist')).toBeNull();

    for (const preset of CLOUD_SOURCE_PRESETS_V18) {
      expect(preset.kind).toBe('cloud_alist');
    }
    const merged = mergeCloudPresetsV18([
      {
        id: 'emby',
        name: 'Emby',
        kind: 'emby',
        category: 'media',
        endpointPlaceholder: 'http://127.0.0.1:8096',
        rootPathDefault: '/',
        accountLabel: '用户',
        secretLabel: '密钥',
        hint: '支持文档与电子书',
      },
      {
        id: 'cloud_alist',
        name: 'AList',
        kind: 'cloud_alist',
        category: 'cloud',
        endpointPlaceholder: 'http://127.0.0.1:5244',
        rootPathDefault: '/',
        accountLabel: '用户',
        secretLabel: '密钥',
        hint: '聚合网盘',
      },
    ]);
    const ids = merged.map((p) => p.id);
    expect(ids).toContain('emby');
    expect(ids).toContain('cloud_alist');
    for (const preset of CLOUD_SOURCE_PRESETS_V18) {
      expect(ids).toContain(preset.id);
    }
    expect(
      defaultEndpointForCloudPreset({ id: 'google_drive', kind: 'cloud_alist' })
    ).toContain('googleapis.com');
    expect(defaultEndpointForCloudPreset({ id: 'drive115', kind: 'cloud_alist' })).toContain(
      '115.com'
    );
  });

  it('normalizes signing algorithms and only attaches them in self-issued mode', () => {
    expect(SIGNING_ALGORITHMS.map((a) => a.id)).toEqual([
      'ed25519',
      'ecdsa_p256',
      'ecdsa_p384',
      'sm2',
    ]);
    expect(SIGNING_ALGORITHMS[0].label).toBe('Ed25519（默认）');
    expect(normalizeSigningAlgorithm('rsa')).toBe('ed25519');
    expect(withSigningAlgorithm({ mode: 'self_issued' }, 'sm2')).toEqual({
      mode: 'self_issued',
      algorithm: 'sm2',
    });
    expect(withSigningAlgorithm({ mode: 'pkcs12' }, 'sm2')).toEqual({ mode: 'pkcs12' });
    expect(
      describeBookDewarpResult({
        frameId: 'f1',
        width: 1000,
        height: 1400,
        dewarpApplied: true,
        fingersRemoved: 2,
        savedPath: '',
      })
    ).toBe('已展平书页曲面，已消除 2 处手指');
  });

  it('invokes backend commands with exact v1.18 command names and camelCase args', async () => {
    const mocked = vi.mocked(invoke);
    mocked.mockClear();
    await docConvertPdfToRichDocV18({
      pdfPath: 'a.pdf',
      password: '  ',
      format: 'epub',
      targetPath: 'a.epub',
    });
    expect(mocked).toHaveBeenLastCalledWith('convert_pdf_to_rich_doc_v18', {
      pdfPath: 'a.pdf',
      password: null,
      format: 'epub',
      targetPath: 'a.epub',
    });
    await docBookDewarpV18({ filePath: 'b.jpg', dewarp: true, removeFingers: false });
    expect(mocked).toHaveBeenLastCalledWith('doc_book_dewarp_v18', {
      request: { filePath: 'b.jpg', dewarp: true, removeFingers: false, targetPath: null },
    });
    await docExportMergedTablesXlsxV18({
      tables: [],
      mode: 'append_same_header',
      targetPath: 'c.xlsx',
    });
    expect(mocked).toHaveBeenLastCalledWith('doc_export_merged_tables_xlsx_v18', {
      request: { tables: [], mode: 'append_same_header', sheetNames: null, targetPath: 'c.xlsx' },
    });
    await docPdfGenerateSigningCertV18({
      commonName: '张三',
      organization: '',
      email: '',
      validityDays: 0,
      algorithm: 'ecdsa_p384',
    });
    expect(mocked).toHaveBeenLastCalledWith('doc_pdf_generate_signing_cert_v18', {
      request: {
        commonName: '张三',
        organization: '',
        email: '',
        validityDays: 365,
        algorithm: 'ecdsa_p384',
      },
    });
    await docPdfSignDigitalV18({
      pdfPath: 'in.pdf',
      password: null,
      mode: 'self_issued',
      signerName: '张三',
      algorithm: 'sm2',
      targetPath: 'out.pdf',
    });
    expect(mocked).toHaveBeenLastCalledWith('doc_pdf_sign_digital', {
      request: {
        pdfPath: 'in.pdf',
        password: null,
        mode: 'self_issued',
        signerName: '张三',
        algorithm: 'sm2',
        targetPath: 'out.pdf',
      },
    });
  });

  it('wires v1.18 UI cleanly in DocStudioTab & OcrResultView with zero forbidden jargon', () => {
    const docStudio = readFileSync(
      resolve(__dirname, '../../components/DocStudioTab.svelte'),
      'utf8'
    );
    const ocrView = readFileSync(
      resolve(__dirname, '../../views/OcrResultView.svelte'),
      'utf8'
    );

    expect(docStudio).not.toContain("s.kind !== 'emby'");
    expect(docStudio).not.toContain("p.kind !== 'emby'");
    expect(docStudio).toContain('convert_pdf_to_rich_doc_v18');
    expect(docStudio).toContain('doc_book_dewarp_v18');
    expect(docStudio).toContain('doc_export_merged_tables_xlsx_v18');
    expect(docStudio).toContain('doc_pdf_generate_signing_cert_v18');
    expect(docStudio).toContain('doc_pdf_sign_digital');
    expect(docStudio).toContain('图文对照逐行校对');
    expect(ocrView).toContain('逐行校对');
    expect(ocrView).toContain('centerBlockInStage');
    expect(ocrView).toContain('locateBlockFromBox');

    const forbidden =
      /\b(?:Rust|Tauri|WASM|WebAssembly|PDF\.js|GitHub|lopdf|Chromium|OOXML|ONNX)\b|(?<!\.)\bSvelte\b/i;
    for (const [name, src] of [
      ['DocStudioTab.svelte', docStudio],
      ['OcrResultView.svelte', ocrView],
    ] as const) {
      const nonImportNonCodeIds = src
        .split('\n')
        .filter(
          (line) =>
            !/^\s*import\s+/.test(line) &&
            !/from\s+['"]@?tauri|from\s+['"]svelte['"]/.test(line) &&
            !/isTauriRuntime|svelte:window|tauri-apps|data-tauri-drag-region/.test(line)
        )
        .join('\n');
      expect(nonImportNonCodeIds, `Forbidden tech jargon found in ${name}`).not.toMatch(forbidden);
    }
  });
});
