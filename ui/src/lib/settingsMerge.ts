/**
 * Merges freshly loaded settings into the current ones while keeping the existing object for
 * every top-level field whose content did not change.
 *
 * Settings sub-panels keep local drafts (upload, storage, translation…) and reset a draft when
 * its source object reference changes. Reloading settings after every capture (only a counter
 * changes) used to hand out brand-new objects for every field and wiped what the user was typing.
 */
export function mergeSettingsPreservingRefs<T extends object>(prev: T, next: T): T {
  if (prev === next) return prev;
  const prevRecord = prev as Record<string, unknown>;
  const nextRecord = next as Record<string, unknown>;
  let changed = false;
  const merged: Record<string, unknown> = {};
  for (const key of Object.keys(nextRecord)) {
    const before = prevRecord[key];
    const after = nextRecord[key];
    if (before === after || sameJson(before, after)) {
      merged[key] = before;
    } else {
      merged[key] = after;
      changed = true;
    }
  }
  if (!changed && Object.keys(prevRecord).length === Object.keys(nextRecord).length) {
    return prev;
  }
  return merged as T;
}

function sameJson(a: unknown, b: unknown): boolean {
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) {
    return false;
  }
  try {
    return JSON.stringify(a) === JSON.stringify(b);
  } catch {
    return false;
  }
}
