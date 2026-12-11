/**
 * 瞬贴 PinShot Desktop — Structured Offline OCR Post-Formatters
 *
 * Pure geometric layout recovery helpers (100% local, zero DOM dependencies):
 * 1. `formatOcrAsCode`: reconstructs leading indentation & same-line horizontal spacing
 *    from OCR bounding boxes for terminal / IDE / log screenshots.
 * 2. `normalizeSpreadsheetNumber`: strips currency symbols, thousand separators (ASCII/full-width),
 *    and accounting negative parentheses so Excel =SUM() works cleanly without mutating dates,
 *    phone numbers, or leading-zero codes.
 * 3. `formatOcrAsTable`: clusters OCR blocks into rows & columns (including intra-block multi-space
 *    splitting) and exports Excel TSV, UTF-8 BOM CSV, structured JSON object arrays, and Markdown.
 */

import type { OcrTextBlock } from './types';

interface VisualRow {
  avgY: number;
  avgHeight: number;
  blocks: OcrTextBlock[];
}

function groupBlocksIntoVisualRows(blocks: readonly OcrTextBlock[]): VisualRow[] {
  const valid = blocks
    .filter((b) => b && typeof b.text === 'string' && b.text.trim().length > 0)
    .slice()
    .sort((a, b) => {
      const cyA = a.bounds.y + a.bounds.height * 0.5;
      const cyB = b.bounds.y + b.bounds.height * 0.5;
      if (Math.abs(cyA - cyB) > 2) return cyA - cyB;
      return a.bounds.x - b.bounds.x;
    });

  const rows: VisualRow[] = [];
  for (const blk of valid) {
    const h = Math.max(8, blk.bounds.height);
    const cy = blk.bounds.y + h * 0.5;
    let bestRow: VisualRow | null = null;
    let bestDelta = Number.POSITIVE_INFINITY;
    for (const row of rows) {
      const tol = Math.max(6, Math.min(row.avgHeight, h) * 0.6);
      const delta = Math.abs(cy - row.avgY);
      if (delta <= tol && delta < bestDelta) {
        bestDelta = delta;
        bestRow = row;
      }
    }
    if (bestRow) {
      const n = bestRow.blocks.length;
      bestRow.avgY = (bestRow.avgY * n + cy) / (n + 1);
      bestRow.avgHeight = (bestRow.avgHeight * n + h) / (n + 1);
      bestRow.blocks.push(blk);
    } else {
      rows.push({ avgY: cy, avgHeight: h, blocks: [blk] });
    }
  }

  rows.sort((a, b) => a.avgY - b.avgY);
  for (const row of rows) {
    row.blocks.sort((a, b) => a.bounds.x - b.bounds.x);
  }
  return rows;
}

function estimateCharWidth(blocks: readonly OcrTextBlock[]): number {
  let sumCharW = 0;
  let weight = 0;
  for (const b of blocks) {
    const text = b.text.trim();
    if (!text || b.bounds.width <= 0) continue;
    let units = 0;
    for (const ch of text) {
      units += ch.charCodeAt(0) > 127 ? 1.8 : 1.0;
    }
    if (units > 0) {
      const cw = b.bounds.width / units;
      if (cw >= 3 && cw <= 48) {
        sumCharW += cw * units;
        weight += units;
      }
    }
  }
  if (weight > 0) {
    return Math.max(4, Math.min(28, sumCharW / weight));
  }
  return 8.5;
}

/**
 * Reconstructs code / log text preserving indentation and blank-line gaps from OCR bounding boxes.
 */
export function formatOcrAsCode(blocks: readonly OcrTextBlock[]): string {
  const rows = groupBlocksIntoVisualRows(blocks);
  if (rows.length === 0) return '';

  const charW = estimateCharWidth(blocks);
  let minLeft = Number.POSITIVE_INFINITY;
  for (const row of rows) {
    const firstX = row.blocks[0].bounds.x;
    if (firstX < minLeft) minLeft = firstX;
  }
  if (!Number.isFinite(minLeft)) minLeft = 0;

  const lines: string[] = [];
  let prevRow: VisualRow | null = null;
  for (const row of rows) {
    if (prevRow) {
      const gap = row.avgY - prevRow.avgY;
      const lineStep = Math.max(10, (row.avgHeight + prevRow.avgHeight) * 0.5);
      if (gap > lineStep * 2.15) {
        lines.push('');
      }
    }

    const first = row.blocks[0];
    const indentPx = Math.max(0, first.bounds.x - minLeft);
    // Quantize to 2-space code indentation steps when clearly indented
    const rawSpaces = Math.round(indentPx / charW);
    const indentSpaces = rawSpaces <= 1 ? 0 : Math.min(24, Math.round(rawSpaces / 2) * 2);
    let line = ' '.repeat(indentSpaces) + first.text.trimEnd();
    let prevRight = first.bounds.x + first.bounds.width;

    for (let i = 1; i < row.blocks.length; i++) {
      const cur = row.blocks[i];
      const gapPx = Math.max(0, cur.bounds.x - prevRight);
      const gapSpaces = Math.max(1, Math.min(12, Math.round(gapPx / charW)));
      line += ' '.repeat(gapSpaces) + cur.text.trim();
      prevRight = Math.max(prevRight, cur.bounds.x + cur.bounds.width);
    }

    lines.push(line);
    prevRow = row;
  }

  return lines.join('\n');
}

/**
 * Normalizes financial/spreadsheet numeric cells so Excel =SUM() works out-of-the-box:
 * - Strips currency prefixes/suffixes (`¥`, `￥`, `$`, `€`, `£`, `RMB`, `CNY`, `USD`, `元`)
 * - Removes ASCII and full-width thousand-separator commas (`,`, `，`)
 * - Converts accounting negatives `(1,234.50)` / `¥(500)` into `-1234.50` / `-500`
 * - Strictly preserves dates, times, phone numbers, and leading-zero IDs/SKUs (e.g. `00123`)
 */
export function normalizeSpreadsheetNumber(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return trimmed;

  // Never alter dates, timestamps, ratios, or ranges
  if (/^\d{4}[-/.年]\d{1,2}[-/.月]\d{1,2}/.test(trimmed) || /^\d{1,2}:\d{2}/.test(trimmed)) {
    return trimmed;
  }

  // Keep percentages clean (remove commas/spaces inside e.g. "1,234.5 %")
  const pctMatch = trimmed.match(/^([+-]?)\s*([\d,，]+(?:\.\d+)?)\s*%$/);
  if (pctMatch) {
    const numPart = pctMatch[2].replace(/[,，]/g, '');
    if (/^\d+(?:\.\d+)?$/.test(numPart)) {
      return `${pctMatch[1]}${numPart}%`;
    }
  }

  let work = trimmed;
  let negative = false;

  // Handle outer accounting parentheses: "(¥1,234.50)" or "¥(1,234.50)"
  if (work.startsWith('(') && work.endsWith(')')) {
    negative = true;
    work = work.slice(1, -1).trim();
  }

  // Strip leading sign before currency symbol
  if (work.startsWith('-')) {
    negative = !negative;
    work = work.slice(1).trim();
  } else if (work.startsWith('+')) {
    work = work.slice(1).trim();
  }

  const hadCurrencyPrefix = /^(?:RMB|CNY|USD|EUR|HKD|JPY|[¥￥$€£])\s*/i.test(work);
  work = work.replace(/^(?:RMB|CNY|USD|EUR|HKD|JPY|[¥￥$€£])\s*/i, '').trim();

  if (work.startsWith('(') && work.endsWith(')')) {
    negative = !negative;
    work = work.slice(1, -1).trim();
  }
  if (work.startsWith('-')) {
    negative = !negative;
    work = work.slice(1).trim();
  }

  const hadCurrencySuffix = /\s*元$/.test(work);
  work = work.replace(/\s*元$/, '').trim();

  const hadCurrency = hadCurrencyPrefix || hadCurrencySuffix;
  const hadComma = /[,，]/.test(work);

  // Validate numeric shape strictly: either proper grouped thousands or plain digits with optional decimal
  const groupedPattern = /^\d{1,3}(?:[,，]\d{3})+(?:\.\d+)?$/;
  const plainPattern = /^\d+(?:\.\d+)?$/;
  if (!groupedPattern.test(work) && !plainPattern.test(work)) {
    return trimmed;
  }

  const digitsClean = work.replace(/[,，]/g, '');

  // Preserve leading-zero identifiers like "00123" or "0755" unless explicitly currency/decimal
  if (
    !hadCurrency &&
    !negative &&
    !hadComma &&
    !digitsClean.includes('.') &&
    digitsClean.length > 1 &&
    digitsClean.startsWith('0')
  ) {
    return trimmed;
  }

  // Preserve 11+ digit plain integer IDs / phone numbers / order codes when no currency/comma/decimal
  if (!hadCurrency && !negative && !hadComma && !digitsClean.includes('.') && digitsClean.length >= 11) {
    return trimmed;
  }

  return negative ? `-${digitsClean}` : digitsClean;
}

export function isNumericSpreadsheetValue(cell: string): boolean {
  const s = cell.trim();
  if (!/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(s)) return false;
  if (!s.includes('.') && !s.startsWith('-') && s.length >= 11) return false;
  return true;
}

export interface TableFormatOptions {
  cleanNumbers?: boolean;
}

export interface FormattedOcrTable {
  rows: string[][];
  colCount: number;
  tsv: string;
  csv: string;
  markdown: string;
  json: string;
  jsonObjects: Record<string, string | number>[];
  numericCellCount: number;
}

function escapeTsvCell(cell: string): string {
  const clean = cell.replace(/\r?\n/g, ' ').trim();
  if (clean.includes('\t') || clean.includes('"')) {
    return `"${clean.replace(/"/g, '""')}"`;
  }
  return clean;
}

function escapeCsvCell(cell: string): string {
  const clean = cell.replace(/\r?\n/g, ' ').trim();
  if (/[",\r\n]/.test(clean)) {
    return `"${clean.replace(/"/g, '""')}"`;
  }
  return clean;
}

function escapeMarkdownCell(cell: string): string {
  return cell.replace(/\r?\n/g, ' ').replace(/\|/g, '\\|').trim();
}

/**
 * Splits a single wide OCR block that contains tab or multi-space internal column separators
 * into proportional sub-blocks so tight PDF/web tables recover individual columns cleanly.
 */
function expandIntraBlockColumns(blocks: readonly OcrTextBlock[]): OcrTextBlock[] {
  const expanded: OcrTextBlock[] = [];
  for (const blk of blocks) {
    const raw = blk.text;
    if (!/\t|\s{2,}/.test(raw)) {
      expanded.push(blk);
      continue;
    }
    const unitWeight = (ch: string): number => (ch.charCodeAt(0) > 127 ? 1.8 : 1.0);
    const prefixUnits: number[] = [0];
    for (let i = 0; i < raw.length; i++) {
      prefixUnits.push(prefixUnits[i] + unitWeight(raw[i]));
    }
    const totalUnits = Math.max(1, prefixUnits[raw.length]);

    const regex = /[^\t]+?(?=\t|\s{2,}|$)/g;
    const matches: { text: string; start: number; end: number }[] = [];
    let m: RegExpExecArray | null;
    while ((m = regex.exec(raw)) !== null) {
      const trimmed = m[0].trim();
      if (trimmed.length > 0) {
        const leading = m[0].indexOf(trimmed);
        matches.push({
          text: trimmed,
          start: m.index + leading,
          end: m.index + leading + trimmed.length,
        });
      }
    }
    if (matches.length <= 1) {
      expanded.push(blk);
      continue;
    }
    matches.forEach((seg, idx) => {
      const uStart = prefixUnits[seg.start] ?? 0;
      const uEnd = prefixUnits[seg.end] ?? totalUnits;
      const sx = blk.bounds.x + Math.round((blk.bounds.width * uStart) / totalUnits);
      const sw = Math.max(
        8,
        Math.round((blk.bounds.width * Math.max(0.5, uEnd - uStart)) / totalUnits)
      );
      expanded.push({
        ...blk,
        id: `${blk.id}_c${idx}`,
        text: seg.text,
        bounds: {
          x: sx,
          y: blk.bounds.y,
          width: sw,
          height: blk.bounds.height,
        },
      });
    });
  }
  return expanded;
}

function buildColumnAnchors(blocks: readonly OcrTextBlock[]): number[] {
  const charW = estimateCharWidth(blocks);
  const colGapThreshold = Math.max(18, charW * 2.4);
  const anchors: number[] = [];
  const allXs = blocks
    .filter((b) => b.text.trim().length > 0)
    .map((b) => b.bounds.x)
    .sort((a, b) => a - b);

  for (const x of allXs) {
    if (anchors.length === 0) {
      anchors.push(x);
      continue;
    }
    const last = anchors[anchors.length - 1];
    if (x - last > colGapThreshold) {
      anchors.push(x);
    } else {
      anchors[anchors.length - 1] = (last + x) * 0.5;
    }
  }
  return anchors;
}

/**
 * Reconstructs tabular OCR output into Excel-ready TSV, UTF-8 BOM CSV, structured JSON objects,
 * and Markdown table formats.
 */
export function formatOcrAsTable(
  blocks: readonly OcrTextBlock[],
  options?: TableFormatOptions
): FormattedOcrTable {
  const rawVisualRows = groupBlocksIntoVisualRows(blocks);
  if (rawVisualRows.length === 0) {
    return {
      rows: [],
      colCount: 0,
      tsv: '',
      csv: '',
      markdown: '',
      json: '[]',
      jsonObjects: [],
      numericCellCount: 0,
    };
  }

  const cleanNumbers = options?.cleanNumbers === true;
  const rawAnchors = buildColumnAnchors(blocks);

  // If the OCR engine emitted full lines as single blocks (one column anchor), split each line
  // directly by tab or 2+ spaces to preserve exact column order without proportional x-drift.
  if (rawAnchors.length <= 1) {
    const splitRows = rawVisualRows.map((row) => {
      const joined = row.blocks.map((b) => b.text.trim()).join('   ');
      const parts = joined.split(/\t+|\s{2,}/).map((p) => p.trim()).filter(Boolean);
      return parts.length > 0 ? parts : [joined.trim()];
    });
    const maxCols = Math.max(1, ...splitRows.map((r) => r.length));
    const normalized = splitRows.map((r) => {
      const padded = r.slice();
      while (padded.length < maxCols) padded.push('');
      return padded;
    });
    return buildTableOutputs(normalized, maxCols, cleanNumbers);
  }

  // Multi-column OCR layout: expand any horizontally merged blocks into sub-cells before assignment.
  const expandedBlocks = expandIntraBlockColumns(blocks);
  const visualRows = groupBlocksIntoVisualRows(expandedBlocks);
  const anchors = buildColumnAnchors(expandedBlocks);

  const colCount = anchors.length;
  const grid: string[][] = [];

  for (const vRow of visualRows) {
    const cells = new Array<string>(colCount).fill('');
    for (const blk of vRow.blocks) {
      let bestCol = 0;
      let bestDist = Number.POSITIVE_INFINITY;
      for (let c = 0; c < anchors.length; c++) {
        const dist = Math.abs(blk.bounds.x - anchors[c]);
        if (dist < bestDist) {
          bestDist = dist;
          bestCol = c;
        }
      }
      const txt = blk.text.trim();
      cells[bestCol] = cells[bestCol] ? `${cells[bestCol]} ${txt}` : txt;
    }
    if (cells.some((c) => c.length > 0)) {
      grid.push(cells);
    }
  }

  // Prune completely empty columns
  const nonEmptyCols: number[] = [];
  for (let c = 0; c < colCount; c++) {
    if (grid.some((r) => r[c].length > 0)) {
      nonEmptyCols.push(c);
    }
  }
  const compactGrid = grid.map((r) => nonEmptyCols.map((c) => r[c]));
  return buildTableOutputs(compactGrid, nonEmptyCols.length, cleanNumbers);
}

function buildUniqueHeaders(headerRow: string[], colCount: number): string[] {
  const seen = new Map<string, number>();
  const keys: string[] = [];
  for (let c = 0; c < colCount; c++) {
    const base = (headerRow[c] || '').trim() || `col_${c + 1}`;
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    keys.push(count === 0 ? base : `${base}_${count + 1}`);
  }
  return keys;
}

function buildTableOutputs(
  rawRows: string[][],
  colCount: number,
  cleanNumbers: boolean
): FormattedOcrTable {
  if (rawRows.length === 0 || colCount === 0) {
    return {
      rows: [],
      colCount: 0,
      tsv: '',
      csv: '',
      markdown: '',
      json: '[]',
      jsonObjects: [],
      numericCellCount: 0,
    };
  }

  let numericCellCount = 0;
  const rows = rawRows.map((row, rIdx) =>
    row.map((cell) => {
      // Keep header row untouched when normalizing numbers
      if (cleanNumbers && rIdx > 0) {
        const norm = normalizeSpreadsheetNumber(cell);
        if (isNumericSpreadsheetValue(norm)) numericCellCount += 1;
        return norm;
      }
      if (rIdx > 0 && isNumericSpreadsheetValue(normalizeSpreadsheetNumber(cell))) {
        numericCellCount += 1;
      }
      return cell;
    })
  );

  const tsv = rows.map((row) => row.map(escapeTsvCell).join('\t')).join('\n');
  const csv = '\uFEFF' + rows.map((row) => row.map(escapeCsvCell).join(',')).join('\r\n');

  const header = rows[0];
  const mdLines: string[] = [
    `| ${header.map(escapeMarkdownCell).join(' | ')} |`,
    `| ${header.map(() => '---').join(' | ')} |`,
  ];
  for (let i = 1; i < rows.length; i++) {
    mdLines.push(`| ${rows[i].map(escapeMarkdownCell).join(' | ')} |`);
  }

  const keys = buildUniqueHeaders(header, colCount);
  const jsonObjects: Record<string, string | number>[] = [];
  for (let r = 1; r < rows.length; r++) {
    const obj: Record<string, string | number> = {};
    for (let c = 0; c < colCount; c++) {
      const val = rows[r][c] ?? '';
      if (cleanNumbers && isNumericSpreadsheetValue(val)) {
        const parsed = Number(val);
        obj[keys[c]] = Number.isSafeInteger(parsed) || val.includes('.') ? parsed : val;
      } else {
        obj[keys[c]] = val;
      }
    }
    jsonObjects.push(obj);
  }
  const json = JSON.stringify(jsonObjects, null, 2);

  return {
    rows,
    colCount,
    tsv,
    csv,
    markdown: mdLines.join('\n'),
    json,
    jsonObjects,
    numericCellCount,
  };
}
