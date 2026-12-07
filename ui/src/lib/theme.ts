/**
 * Live 3-way desktop theme engine: 'system' | 'light' | 'dark'.
 */

export type ThemePreference = 'system' | 'light' | 'dark';

let mediaListener: ((e: MediaQueryListEvent) => void) | null = null;
let currentMql: MediaQueryList | null = null;

export function resolveEffectiveTheme(pref: ThemePreference): 'light' | 'dark' {
  if (pref === 'light' || pref === 'dark') {
    return pref;
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}

export function applyThemePreference(pref: ThemePreference): 'light' | 'dark' {
  const effective = resolveEffectiveTheme(pref);
  if (typeof document !== 'undefined') {
    document.documentElement.setAttribute('data-theme', effective);
  }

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
