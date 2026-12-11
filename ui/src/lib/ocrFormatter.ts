/**
 * 瞬贴 PinShot Desktop — Structured Offline OCR Post-Formatters
 *
 * Pure geometric layout recovery helpers (100% local, zero DOM dependencies):
 * 1. `formatOcrAsCode`: reconstructs leading indentation & same-line horizontal spacing
 *    from OCR bounding boxes for terminal / IDE / log screenshots.
 * 2. `formatOcrAsTable`: clusters OCR blocks into rows & columns and exports both
 *    Excel-ready TSV (tab-separated values) and GitHub-Flavored Markdown tables.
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

export interface FormattedOcrTable {
  rows: string[][];
  colCount: number;
  tsv: string;
  markdown: string;
}

function escapeTsvCell(cell: string): string {
  const clean = cell.replace(/\r?\n/g, ' ').trim();
  if (clean.includes('\t') || clean.includes('"')) {
    return `"${clean.replace(/"/g, '""')}"`;
  }
  return clean;
}

function escapeMarkdownCell(cell: string): string {
  return cell.replace(/\r?\n/g, ' ').replace(/\|/g, '\\|').trim();
}

/**
 * Reconstructs tabular OCR output into Excel-ready TSV and Markdown table formats.
 */
export function formatOcrAsTable(blocks: readonly OcrTextBlock[]): FormattedOcrTable {
  const visualRows = groupBlocksIntoVisualRows(blocks);
  if (visualRows.length === 0) {
    return { rows: [], colCount: 0, tsv: '', markdown: '' };
  }

  const charW = estimateCharWidth(blocks);
  const colGapThreshold = Math.max(18, charW * 2.4);

  // Build column anchors by clustering x-start positions across all cells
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

  // If blocks in a single row are already tab/multi-space delimited inside one OCR line,
  // split them cleanly when anchor clustering found only 1 column.
  if (anchors.length <= 1) {
    const splitRows = visualRows.map((row) => {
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
    return buildTableStrings(normalized, maxCols);
  }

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
  return buildTableStrings(compactGrid, nonEmptyCols.length);
}

function buildTableStrings(rows: string[][], colCount: number): FormattedOcrTable {
  if (rows.length === 0 || colCount === 0) {
    return { rows: [], colCount: 0, tsv: '', markdown: '' };
  }
  const tsv = rows.map((row) => row.map(escapeTsvCell).join('\t')).join('\n');
  const header = rows[0];
  const mdLines: string[] = [
    `| ${header.map(escapeMarkdownCell).join(' | ')} |`,
    `| ${header.map(() => '---').join(' | ')} |`,
  ];
  for (let i = 1; i < rows.length; i++) {
    mdLines.push(`| ${rows[i].map(escapeMarkdownCell).join(' | ')} |`);
  }
  return {
    rows,
    colCount,
    tsv,
    markdown: mdLines.join('\n'),
  };
}
