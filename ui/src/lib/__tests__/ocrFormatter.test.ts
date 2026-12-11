import { describe, expect, it } from 'vitest';
import { formatOcrAsCode, formatOcrAsTable } from '../ocrFormatter';
import type { OcrTextBlock } from '../types';

function blk(id: string, text: string, x: number, y: number, width: number, height = 18): OcrTextBlock {
  return { id, text, bounds: { x, y, width, height }, confidence: 0.98 };
}

describe('ocrFormatter — v1.5.0 code indentation & Excel/Markdown table recovery', () => {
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
});
