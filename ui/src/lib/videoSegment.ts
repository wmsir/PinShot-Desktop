/**
 * Pure video segment clamping & timecode formatting utilities for VideoPreviewView.
 */

export interface VideoSegmentRange {
  startSec: number;
  endSec: number;
  durationSec: number;
}

const roundTenth = (n: number): number => Math.round(n * 10) / 10;

/**
 * Clamps a requested `[startSec, endSec]` slice cleanly inside `[0, totalDurationSec]`
 * with a minimum non-zero span (`minSpanSec`, capped at `totalDurationSec` for ultra-short clips)
 * and optional maximum span cap (e.g. 15s for GIF export).
 */
export function clampVideoSegment(
  rawStartSec: number,
  rawEndSec: number,
  totalDurationSec: number,
  minSpanSec: number = 0.5,
  maxSpanSec?: number
): VideoSegmentRange {
  const safeTotal = Number.isFinite(totalDurationSec) && totalDurationSec > 0 ? totalDurationSec : 0;
  if (safeTotal <= 0) {
    return { startSec: 0, endSec: 0, durationSec: 0 };
  }

  const effectiveMin = Math.min(safeTotal, Math.max(0.1, minSpanSec));
  let s = Number.isFinite(rawStartSec) ? rawStartSec : 0;
  let e = Number.isFinite(rawEndSec) ? rawEndSec : safeTotal;

  if (s > e) {
    const tmp = s;
    s = e;
    e = tmp;
  }

  s = Math.max(0, Math.min(safeTotal - effectiveMin, s));
  e = Math.max(s + effectiveMin, Math.min(safeTotal, e));

  if (maxSpanSec !== undefined && Number.isFinite(maxSpanSec) && maxSpanSec > 0 && e - s > maxSpanSec) {
    e = Math.min(safeTotal, s + Math.max(effectiveMin, maxSpanSec));
  }

  const startSec = roundTenth(s);
  const endSec = roundTenth(Math.max(startSec + Math.min(0.1, safeTotal), Math.min(safeTotal, e)));
  return {
    startSec,
    endSec,
    durationSec: roundTenth(Math.max(0, endSec - startSec)),
  };
}

export function formatSecondsPrecise(seconds: number): string {
  const safe = Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
  const mins = Math.floor(safe / 60);
  const secs = Math.floor(safe % 60);
  const tenths = Math.floor((safe - Math.floor(safe)) * 10);
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${tenths}`;
}
