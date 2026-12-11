import { describe, expect, it } from 'vitest';
import {
  formatOcrAsCode,
  formatOcrAsTable,
  normalizeSpreadsheetNumber,
} from '../ocrFormatter';
import type { OcrTextBlock } from '../types';

function blk(id: string, text: string, x: number, y: number, width: number, height = 18): OcrTextBlock {
  return { id, text, bounds: { x, y, width, height }, confidence: 0.98 };
}

describe('ocrFormatter — code indentation & smart Excel/CSV/JSON table recovery', () => {
  it('reconstructs leading code indentation and blank lines from OCR bounding boxes', () => {
    const blocks: OcrTextBlock[] = [
      blk('1', 'function sum(a, b) {', 20, 10, 160),
      blk('2', 'return a + b;', 38, 34, 110),
      blk('3', '}', 20, 58, 10),
      blk('4', 'console.log(sum(1, 2));', 20, 118, 190),
    ];
    const code = formatOcrAsCode(blocks);
    const lines = code.split('\n');
    expect(lines[0]).toBe('function sum(a, b) {');
    expect(lines[1]).toMatch(/^ {2,}return a \+ b;$/);
    expect(lines[2]).toBe('}');
    expect(lines[3]).toBe('');
    expect(lines[4]).toBe('console.log(sum(1, 2));');
  });

  it('clusters multi-column OCR blocks into Excel-ready TSV and Markdown tables', () => {
    const blocks: OcrTextBlock[] = [
      blk('h1', '项目', 10, 10, 40),
      blk('h2', '数量', 140, 10, 40),
      blk('h3', '金额', 260, 10, 40),
      blk('r1c1', '服务器续费', 12, 42, 85),
      blk('r1c2', '2', 144, 42, 16),
      blk('r1c3', '¥1,200.00', 262, 42, 82),
      blk('r2c1', '域名备案', 11, 74, 70),
      blk('r2c2', '1', 142, 74, 16),
      blk('r2c3', '¥88.00', 260, 74, 58),
    ];
    const table = formatOcrAsTable(blocks);
    expect(table.colCount).toBe(3);
    expect(table.rows).toEqual([
      ['项目', '数量', '金额'],
      ['服务器续费', '2', '¥1,200.00'],
      ['域名备案', '1', '¥88.00'],
    ]);
    expect(table.tsv).toBe('项目\t数量\t金额\n服务器续费\t2\t¥1,200.00\n域名备案\t1\t¥88.00');
    expect(table.markdown).toContain('| 项目 | 数量 | 金额 |');
    expect(table.markdown).toContain('| --- | --- | --- |');
    expect(table.markdown).toContain('| 服务器续费 | 2 | ¥1,200.00 |');
  });

  it('normalizes currency, thousand separators, and accounting negatives while preserving dates & IDs', () => {
    expect(normalizeSpreadsheetNumber('¥1,200.50')).toBe('1200.50');
    expect(normalizeSpreadsheetNumber('￥ 12，345.00元')).toBe('12345.00');
    expect(normalizeSpreadsheetNumber('$9,800')).toBe('9800');
    expect(normalizeSpreadsheetNumber('(1,250.75)')).toBe('-1250.75');
    expect(normalizeSpreadsheetNumber('¥(500.00)')).toBe('-500.00');
    expect(normalizeSpreadsheetNumber('12.5 %')).toBe('12.5%');
    // Must preserve dates, times, leading-zero SKU/zip codes, and 11-digit phone numbers
    expect(normalizeSpreadsheetNumber('2026-12-11')).toBe('2026-12-11');
    expect(normalizeSpreadsheetNumber('00123')).toBe('00123');
    expect(normalizeSpreadsheetNumber('13812345678')).toBe('13812345678');
  });

  it('exports cleaned summable Excel TSV, UTF-8 BOM CSV, and typed JSON object arrays', () => {
    const blocks: OcrTextBlock[] = [
      blk('r0', '科目   编码   金额', 10, 10, 320),
      blk('r1', '云主机   00108   ¥12,500.50', 10, 42, 320),
      blk('r2', '退款冲红   00109   (3,200.00)', 10, 74, 320),
    ];
    const table = formatOcrAsTable(blocks, { cleanNumbers: true });
    expect(table.colCount).toBe(3);
    expect(table.rows).toEqual([
      ['科目', '编码', '金额'],
      ['云主机', '00108', '12500.50'],
      ['退款冲红', '00109', '-3200.00'],
    ]);
    expect(table.tsv).toBe('科目\t编码\t金额\n云主机\t00108\t12500.50\n退款冲红\t00109\t-3200.00');
    expect(table.csv.startsWith('\uFEFF科目,编码,金额')).toBe(true);
    expect(table.jsonObjects).toEqual([
      { 科目: '云主机', 编码: '00108', 金额: 12500.5 },
      { 科目: '退款冲红', 编码: '00109', 金额: -3200 },
    ]);
    expect(table.numericCellCount).toBe(2);
  });
});
