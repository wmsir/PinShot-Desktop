import { describe, expect, it } from 'vitest';
import { formatShortcutForDisplay, keyboardEventToShortcut } from '../hotkeyRecorder';
import { clampVideoSegment, formatSecondsPrecise } from '../videoSegment';

describe('videoSegment clamping & formatting', () => {
  it('clamps normal, inverted, negative, and overflow ranges safely inside duration', () => {
    expect(clampVideoSegment(2, 8.5, 20)).toEqual({
      startSec: 2,
      endSec: 8.5,
      durationSec: 6.5,
    });

    // Swaps inverted start/end
    expect(clampVideoSegment(12, 4, 20)).toEqual({
      startSec: 4,
      endSec: 12,
      durationSec: 8,
    });

    // Clamps negative start and beyond-end upper bound
    expect(clampVideoSegment(-5, 99, 10)).toEqual({
      startSec: 0,
      endSec: 10,
      durationSec: 10,
    });
  });

  it('enforces minimum non-zero span, optional max span cap, and ultra-short clip safety', () => {
    // Colliding points expand to at least minSpanSec
    const tight = clampVideoSegment(5, 5, 10, 0.5);
    expect(tight.endSec - tight.startSec).toBeCloseTo(0.5, 3);

    // Optional maxSpanSec (e.g. 15s GIF limit) caps long selection
    const capped = clampVideoSegment(2, 40, 60, 0.5, 15);
    expect(capped).toEqual({ startSec: 2, endSec: 17, durationSec: 15 });

    // Ultra-short 0.3s recording never exceeds total duration
    const tiny = clampVideoSegment(0, 0.3, 0.3, 0.5);
    expect(tiny.startSec).toBe(0);
    expect(tiny.endSec).toBe(0.3);

    // Zero / NaN duration returns zeros safely
    expect(clampVideoSegment(1, 5, 0)).toEqual({ startSec: 0, endSec: 0, durationSec: 0 });
  });

  it('formats precise MM:SS.t timecodes', () => {
    expect(formatSecondsPrecise(0)).toBe('00:00.0');
    expect(formatSecondsPrecise(4.26)).toBe('00:04.2');
    expect(formatSecondsPrecise(65.9)).toBe('01:05.9');
    expect(formatSecondsPrecise(-2)).toBe('00:00.0');
  });
});

describe('hotkeyRecorder', () => {
  it('converts modifier+key and function keys to canonical Tauri accelerators', () => {
    expect(
      keyboardEventToShortcut({
        key: 'a',
        code: 'KeyA',
        ctrlKey: true,
        metaKey: false,
        altKey: false,
        shiftKey: true,
      })
    ).toBe('CommandOrControl+Shift+A');

    expect(
      keyboardEventToShortcut({
        key: 'F1',
        code: 'F1',
        ctrlKey: false,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBe('F1');

    expect(
      keyboardEventToShortcut({
        key: '3',
        code: 'Digit3',
        ctrlKey: false,
        metaKey: true,
        altKey: true,
        shiftKey: false,
      })
    ).toBe('CommandOrControl+Alt+3');
  });

  it('rejects bare modifier presses and unmodified single letters', () => {
    expect(
      keyboardEventToShortcut({
        key: 'Control',
        ctrlKey: true,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBeNull();

    expect(
      keyboardEventToShortcut({
        key: 'a',
        code: 'KeyA',
        ctrlKey: false,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBeNull();

    expect(formatShortcutForDisplay('CommandOrControl+Shift+A')).toMatch(/^(Ctrl|⌘)\+(Shift|⇧)\+A$/);
  });

  it('normalizes special keys (Space, Arrows, PrintScreen) and rejects Escape/Tab', () => {
    expect(
      keyboardEventToShortcut({
        key: ' ',
        code: 'Space',
        ctrlKey: true,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBe('CommandOrControl+Space');

    expect(
      keyboardEventToShortcut({
        key: 'PrintScreen',
        code: 'PrintScreen',
        ctrlKey: false,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBe('PrintScreen');

    expect(
      keyboardEventToShortcut({
        key: 'ArrowUp',
        code: 'ArrowUp',
        ctrlKey: true,
        metaKey: false,
        altKey: true,
        shiftKey: false,
      })
    ).toBe('CommandOrControl+Alt+ArrowUp');

    expect(
      keyboardEventToShortcut({
        key: 'Enter',
        code: 'Enter',
        ctrlKey: true,
        metaKey: false,
        altKey: false,
        shiftKey: true,
      })
    ).toBe('CommandOrControl+Shift+Enter');

    expect(
      keyboardEventToShortcut({
        key: 'Escape',
        ctrlKey: true,
        metaKey: false,
        altKey: false,
        shiftKey: false,
      })
    ).toBeNull();
  });

  it('handles NaN and infinite bounds gracefully in clampVideoSegment', () => {
    expect(clampVideoSegment(Number.NaN, Number.POSITIVE_INFINITY, 12)).toEqual({
      startSec: 0,
      endSec: 12,
      durationSec: 12,
    });
    expect(clampVideoSegment(0, 10, Number.NaN)).toEqual({
      startSec: 0,
      endSec: 0,
      durationSec: 0,
    });
  });
});
