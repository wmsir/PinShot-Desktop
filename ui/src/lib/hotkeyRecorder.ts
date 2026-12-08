/**
 * Converts a browser KeyboardEvent into a Tauri v2 global-shortcut accelerator string
 * (e.g. `CommandOrControl+Shift+A`, `Alt+F2`, `F1`), rejecting bare modifier presses.
 */

export interface KeyLikeEvent {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

const MODIFIER_ONLY_KEYS = new Set([
  'Control',
  'Shift',
  'Alt',
  'Meta',
  'OS',
  'CapsLock',
  'NumLock',
  'ScrollLock',
  'Escape',
  'Tab',
]);

function normalizePrimaryKey(e: KeyLikeEvent): string | null {
  if (!e.key || MODIFIER_ONLY_KEYS.has(e.key)) {
    return null;
  }

  // Function keys F1..F24
  if (/^F([1-9]|1\d|2[0-4])$/i.test(e.key)) {
    return e.key.toUpperCase();
  }

  // Prefer physical code for letters & digits so Alt/Shift symbols still map to A-Z / 0-9
  if (e.code) {
    const letter = /^Key([A-Z])$/.exec(e.code);
    if (letter) return letter[1];
    const digit = /^Digit([0-9])$/.exec(e.code);
    if (digit) return digit[1];
  }

  if (e.key.length === 1 && /^[a-zA-Z0-9]$/.test(e.key)) {
    return e.key.toUpperCase();
  }

  const specialMap: Record<string, string> = {
    ' ': 'Space',
    Spacebar: 'Space',
    ArrowUp: 'ArrowUp',
    ArrowDown: 'ArrowDown',
    ArrowLeft: 'ArrowLeft',
    ArrowRight: 'ArrowRight',
    Enter: 'Enter',
    Backspace: 'Backspace',
    Delete: 'Delete',
    Insert: 'Insert',
    Home: 'Home',
    End: 'End',
    PageUp: 'PageUp',
    PageDown: 'PageDown',
    PrintScreen: 'PrintScreen',
  };

  return specialMap[e.key] ?? null;
}

/**
 * Returns a normalized Tauri accelerator string, or `null` if the press is incomplete
 * (e.g. bare modifier key or non-function single letter without a modifier).
 */
export function keyboardEventToShortcut(e: KeyLikeEvent): string | null {
  const primary = normalizePrimaryKey(e);
  if (!primary) {
    return null;
  }

  const mods: string[] = [];
  if (e.ctrlKey || e.metaKey) mods.push('CommandOrControl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');

  const isFunctionKey = /^F([1-9]|1\d|2[0-4])$/.test(primary) || primary === 'PrintScreen';
  if (mods.length === 0 && !isFunctionKey) {
    // Reject bare printable keys like "A" to avoid hijacking normal typing
    return null;
  }

  return mods.length > 0 ? `${mods.join('+')}+${primary}` : primary;
}

export function formatShortcutForDisplay(shortcut: string): string {
  const isMac =
    typeof navigator !== 'undefined' && /mac|darwin/i.test(navigator.platform || navigator.userAgent);
  return shortcut
    .replaceAll('CommandOrControl', isMac ? '⌘' : 'Ctrl')
    .replaceAll('Alt', isMac ? '⌥' : 'Alt')
    .replaceAll('Shift', isMac ? '⇧' : 'Shift');
}
