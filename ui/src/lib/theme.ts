/**
 * Live 3-way desktop theme engine: 'system' | 'light' | 'dark'.
 * Persists preference to localStorage so `/boot.js` paints the matching surface on frame 0
 * and synchronizes the native OS window titlebar theme via Tauri's `setTheme`.
 */

import { getCurrentWindow } from '@tauri-apps/api/window';

export type ThemePreference = 'system' | 'light' | 'dark';

export const THEME_STORAGE_KEY = 'pinshot.theme.v1';

let mediaListener: ((e: MediaQueryListEvent) => void) | null = null;
let currentMql: MediaQueryList | null = null;
let lastAppliedNativeTheme: ThemePreference | null = null;

function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function getSavedThemePreference(): ThemePreference | null {
  if (typeof localStorage === 'undefined') return null;
  try {
    const raw = localStorage.getItem(THEME_STORAGE_KEY);
    if (raw === 'system' || raw === 'light' || raw === 'dark') {
      return raw;
    }
  } catch {
    // Ignore storage access errors
  }
  return null;
}

export function resolveEffectiveTheme(pref: ThemePreference): 'light' | 'dark' {
  if (pref === 'light' || pref === 'dark') {
    return pref;
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}

function syncNativeWindowTheme(pref: ThemePreference): void {
  if (!isTauriEnv()) return;
  if (lastAppliedNativeTheme === pref) return;
  lastAppliedNativeTheme = pref;
  try {
    void getCurrentWindow()
      .setTheme(pref === 'system' ? null : pref)
      .catch(() => {
        // Ignore on headless or frameless windows
      });
  } catch {
    // Non-fatal outside Tauri window context
  }
}

export function applyThemePreference(pref: ThemePreference): 'light' | 'dark' {
  const effective = resolveEffectiveTheme(pref);
  if (typeof document !== 'undefined') {
    document.documentElement.setAttribute('data-theme', effective);
  }
  if (typeof localStorage !== 'undefined') {
    try {
      localStorage.setItem(THEME_STORAGE_KEY, pref);
    } catch {
      // Ignore storage quota errors
    }
  }
  syncNativeWindowTheme(pref);

  if (currentMql && mediaListener) {
    currentMql.removeEventListener('change', mediaListener);
    currentMql = null;
    mediaListener = null;
  }

  if (pref === 'system' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    currentMql = window.matchMedia('(prefers-color-scheme: dark)');
    mediaListener = (e: MediaQueryListEvent) => {
      document.documentElement.setAttribute('data-theme', e.matches ? 'dark' : 'light');
    };
    currentMql.addEventListener('change', mediaListener);
  }

  return effective;
}
