/**
 * PinShot Desktop — Unified 16-Language (17-Locale) i18n Engine
 *
 * Canonical locales (17):
 *   en (global fallback), zh-CN, zh-TW, de, ja, hi, fr, ru, it, pt, ko, es, tr, id, nl, ar (RTL), vi
 *
 * Resolution priority on startup:
 *   1. User-persisted choice in localStorage (`pinshot.locale.v1`)
 *   2. Windows NSIS installer registry (`HKCU\Software\FWPT\PinShot\InstallLocale`) / OS display locale via Rust `get_initial_locale`
 *   3. WebView `navigator.languages` / `navigator.language`
 *   4. Fallback `'en'`
 */
import { writable, get } from 'svelte/store';
import { broadcastLocaleChanged, getInitialLocale, syncAppLocale } from '../api';
import { applyDomTranslation, initDomObserver, translateStringWithCompiled, compileLocaleDictionary, type CompiledLocaleDict } from './domBridge';

export type LocaleCode =
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'de'
  | 'ja'
  | 'hi'
  | 'fr'
  | 'ru'
  | 'it'
  | 'pt'
  | 'ko'
  | 'es'
  | 'tr'
  | 'id'
  | 'nl'
  | 'ar'
  | 'vi';

export interface LocaleMeta {
  readonly code: LocaleCode;
  readonly nativeName: string;
  readonly bcp47: string;
  readonly rtl?: boolean;
}

export const SUPPORTED_LOCALES: readonly LocaleMeta[] = [
  { code: 'en', nativeName: 'English', bcp47: 'en' },
  { code: 'zh-CN', nativeName: '简体中文', bcp47: 'zh-CN' },
  { code: 'zh-TW', nativeName: '繁體中文', bcp47: 'zh-TW' },
  { code: 'de', nativeName: 'Deutsch', bcp47: 'de' },
  { code: 'ja', nativeName: '日本語', bcp47: 'ja' },
  { code: 'hi', nativeName: 'हिन्दी', bcp47: 'hi' },
  { code: 'fr', nativeName: 'Français', bcp47: 'fr' },
  { code: 'ru', nativeName: 'Русский', bcp47: 'ru' },
  { code: 'it', nativeName: 'Italiano', bcp47: 'it' },
  { code: 'pt', nativeName: 'Português', bcp47: 'pt' },
  { code: 'ko', nativeName: '한국어', bcp47: 'ko' },
  { code: 'es', nativeName: 'Español', bcp47: 'es' },
  { code: 'tr', nativeName: 'Türkçe', bcp47: 'tr' },
  { code: 'id', nativeName: 'Bahasa Indonesia', bcp47: 'id' },
  { code: 'nl', nativeName: 'Nederlands', bcp47: 'nl' },
  { code: 'ar', nativeName: 'العربية', bcp47: 'ar', rtl: true },
  { code: 'vi', nativeName: 'Tiếng Việt', bcp47: 'vi' },
] as const;

export const LOCALE_STORAGE_KEY = 'pinshot.locale.v1';
export const FALLBACK_LOCALE: LocaleCode = 'en';

const RTL_CODES = new Set<LocaleCode>(['ar']);
const VALID_CODES = new Set<string>(SUPPORTED_LOCALES.map((item) => item.code));

export function isRtlLocale(locale: LocaleCode): boolean {
  return RTL_CODES.has(locale);
}

export function getLocaleMeta(locale: LocaleCode): LocaleMeta {
  return SUPPORTED_LOCALES.find((item) => item.code === locale) ?? SUPPORTED_LOCALES[0];
}

/** Normalize arbitrary BCP-47 / POSIX / Windows locale tags to a canonical LocaleCode, or null if unsupported. */
export function normalizeLocale(raw: string | null | undefined): LocaleCode | null {
  if (!raw) return null;
  const clean = raw.trim().replace(/_/g, '-');
  if (!clean) return null;
  if (VALID_CODES.has(clean)) return clean as LocaleCode;

  const lower = clean.toLowerCase();
  if (lower === 'zh' || lower === 'zh-cn' || lower === 'zh-sg' || lower.startsWith('zh-hans')) {
    return 'zh-CN';
  }
  if (
    lower === 'zh-tw' ||
    lower === 'zh-hk' ||
    lower === 'zh-mo' ||
    lower.startsWith('zh-hant')
  ) {
    return 'zh-TW';
  }
  const primary = lower.split('-')[0];
  switch (primary) {
    case 'zh':
      return 'zh-CN';
    case 'en':
      return 'en';
    case 'de':
      return 'de';
    case 'ja':
      return 'ja';
    case 'hi':
      return 'hi';
    case 'fr':
      return 'fr';
    case 'ru':
      return 'ru';
    case 'it':
      return 'it';
    case 'pt':
      return 'pt';
    case 'ko':
      return 'ko';
    case 'es':
      return 'es';
    case 'tr':
      return 'tr';
    case 'id':
    case 'in':
      return 'id';
    case 'nl':
      return 'nl';
    case 'ar':
      return 'ar';
    case 'vi':
      return 'vi';
    default:
      return null;
  }
}

/** Resolve any locale tag to a supported LocaleCode, falling back to `'en'`. */
export function resolveLocale(raw: string | null | undefined): LocaleCode {
  return normalizeLocale(raw) ?? FALLBACK_LOCALE;
}

export function getSavedLocale(): LocaleCode | null {
  if (typeof localStorage === 'undefined') return null;
  try {
    return normalizeLocale(localStorage.getItem(LOCALE_STORAGE_KEY));
  } catch {
    return null;
  }
}

export function detectNavigatorLocale(): LocaleCode {
  if (typeof navigator !== 'undefined') {
    const candidates: string[] = [];
    if (Array.isArray(navigator.languages)) {
      candidates.push(...navigator.languages);
    }
    if (navigator.language) {
      candidates.push(navigator.language);
    }
    for (const c of candidates) {
      const matched = normalizeLocale(c);
      if (matched) return matched;
    }
  }
  return FALLBACK_LOCALE;
}

const dictCache = new Map<LocaleCode, CompiledLocaleDict>();

async function loadRawLocaleJson(code: LocaleCode): Promise<Record<string, string>> {
  switch (code) {
    case 'en':
      return (await import('./locales/en.json')).default;
    case 'zh-CN':
      return (await import('./locales/zh-CN.json')).default;
    case 'zh-TW':
      return (await import('./locales/zh-TW.json')).default;
    case 'de':
      return (await import('./locales/de.json')).default;
    case 'ja':
      return (await import('./locales/ja.json')).default;
    case 'hi':
      return (await import('./locales/hi.json')).default;
    case 'fr':
      return (await import('./locales/fr.json')).default;
    case 'ru':
      return (await import('./locales/ru.json')).default;
    case 'it':
      return (await import('./locales/it.json')).default;
    case 'pt':
      return (await import('./locales/pt.json')).default;
    case 'ko':
      return (await import('./locales/ko.json')).default;
    case 'es':
      return (await import('./locales/es.json')).default;
    case 'tr':
      return (await import('./locales/tr.json')).default;
    case 'id':
      return (await import('./locales/id.json')).default;
    case 'nl':
      return (await import('./locales/nl.json')).default;
    case 'ar':
      return (await import('./locales/ar.json')).default;
    case 'vi':
      return (await import('./locales/vi.json')).default;
  }
}

export async function loadCompiledLocale(code: LocaleCode): Promise<CompiledLocaleDict> {
  const cached = dictCache.get(code);
  if (cached) return cached;
  const raw = await loadRawLocaleJson(code);
  const compiled = compileLocaleDictionary(raw);
  dictCache.set(code, compiled);
  return compiled;
}

let activeCompiled: CompiledLocaleDict | null = null;
let fallbackEnCompiled: CompiledLocaleDict | null = null;
let applyToken = 0;
let lastSyncedHostLocale: LocaleCode | null = null;

export const localeStore = writable<LocaleCode>(getSavedLocale() ?? detectNavigatorLocale());

export function getLocale(): LocaleCode {
  return get(localeStore);
}

export function applyDocumentDirection(code: LocaleCode): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (!root) return;
  root.lang = getLocaleMeta(code).bcp47;
  root.dir = isRtlLocale(code) ? 'rtl' : 'ltr';
  root.dataset.locale = code;
}

async function activateLocaleInternal(code: LocaleCode): Promise<void> {
  const seq = ++applyToken;
  localeStore.set(code);
  applyDocumentDirection(code);
  if (lastSyncedHostLocale !== code) {
    lastSyncedHostLocale = code;
    void syncAppLocale(code);
  }

  if (code === 'zh-CN') {
    activeCompiled = null;
    applyDomTranslation('zh-CN', null, null);
    return;
  }

  const [primary, enFallback] = await Promise.all([
    loadCompiledLocale(code),
    code === 'en' ? Promise.resolve(null) : loadCompiledLocale('en'),
  ]);
  if (seq !== applyToken) return;

  activeCompiled = primary;
  fallbackEnCompiled = code === 'en' ? primary : enFallback;
  applyDomTranslation(code, activeCompiled, fallbackEnCompiled);
}

export async function setLocale(
  rawCode: LocaleCode | string,
  options?: { persist?: boolean; broadcast?: boolean }
): Promise<LocaleCode> {
  const code = resolveLocale(rawCode);
  const persist = options?.persist ?? true;
  const broadcast = options?.broadcast ?? true;

  if (persist && typeof localStorage !== 'undefined') {
    try {
      localStorage.setItem(LOCALE_STORAGE_KEY, code);
    } catch {
      // Ignore storage quota / privacy mode failures
    }
  }

  await activateLocaleInternal(code);

  if (broadcast) {
    void broadcastLocaleChanged(code);
  }
  return code;
}

/**
 * Translate a source Chinese UI string (with optional `{0}`, `{1}` arguments) into the active locale.
 */
export function t(sourceZh: string, ...args: Array<string | number>): string {
  const current = getLocale();
  let template = sourceZh;
  if (current !== 'zh-CN' && activeCompiled) {
    template = translateStringWithCompiled(sourceZh, activeCompiled, fallbackEnCompiled);
  }
  if (args.length === 0) return template;
  return template.replace(/\{(\d+)\}/g, (_m, idxStr: string) => {
    const idx = Number(idxStr);
    return idx >= 0 && idx < args.length ? String(args[idx]) : `{${idxStr}}`;
  });
}

let initializedHost = false;

/**
 * Initialize PinShot Desktop i18n once per window:
 *   1. Resolve initial locale: saved user pref > host `get_initial_locale` (NSIS registry / OS) > navigator > `'en'`
 *   2. Activate DOM translation observer & direction (`ltr` / `rtl`)
 *   3. Sync live across all open windows via `storage` events
 */
export async function initLocaleFromHost(): Promise<LocaleCode> {
  if (!initializedHost) {
    initializedHost = true;
    initDomObserver();
    if (typeof window !== 'undefined') {
      window.addEventListener('storage', (ev) => {
        if (ev.key === LOCALE_STORAGE_KEY && ev.newValue) {
          const next = resolveLocale(ev.newValue);
          if (next !== getLocale()) {
            void activateLocaleInternal(next);
          }
        }
      });
    }
  }

  const saved = getSavedLocale();
  if (saved) {
    await activateLocaleInternal(saved);
    return saved;
  }

  const hostLocale = await getInitialLocale();
  const resolved = hostLocale ? resolveLocale(hostLocale) : detectNavigatorLocale();
  await activateLocaleInternal(resolved);
  return resolved;
}

/** Locale-aware Intl formatters (date, date-time, number, currency, file bytes). */
export function formatLocalizedDate(epochMs: number, locale: LocaleCode = getLocale()): string {
  if (!Number.isFinite(epochMs) || epochMs <= 0) return '—';
  try {
    return new Intl.DateTimeFormat(getLocaleMeta(locale).bcp47, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    }).format(new Date(epochMs));
  } catch {
    return new Date(epochMs).toISOString().slice(0, 10);
  }
}

export function formatLocalizedDateTime(epochMs: number, locale: LocaleCode = getLocale()): string {
  if (!Number.isFinite(epochMs) || epochMs <= 0) return '—';
  try {
    return new Intl.DateTimeFormat(getLocaleMeta(locale).bcp47, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    }).format(new Date(epochMs));
  } catch {
    return new Date(epochMs).toISOString().slice(0, 16).replace('T', ' ');
  }
}

export function formatLocalizedNumber(
  value: number,
  locale: LocaleCode = getLocale(),
  options?: Intl.NumberFormatOptions
): string {
  if (!Number.isFinite(value)) return '0';
  try {
    return new Intl.NumberFormat(getLocaleMeta(locale).bcp47, options).format(value);
  } catch {
    return String(value);
  }
}

export function formatLocalizedCurrency(
  amount: number,
  currency: string = 'CNY',
  locale: LocaleCode = getLocale()
): string {
  if (!Number.isFinite(amount)) return '—';
  try {
    return new Intl.NumberFormat(getLocaleMeta(locale).bcp47, {
      style: 'currency',
      currency,
      maximumFractionDigits: Number.isInteger(amount) ? 0 : 2,
    }).format(amount);
  } catch {
    return `${currency} ${amount}`;
  }
}

export function formatLocalizedBytes(bytes: number, locale: LocaleCode = getLocale()): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${formatLocalizedNumber(Math.round(bytes), locale)} B`;
  if (bytes < 1024 * 1024) {
    return `${formatLocalizedNumber(bytes / 1024, locale, { maximumFractionDigits: 1, minimumFractionDigits: 1 })} KB`;
  }
  if (bytes < 1024 * 1024 * 1024) {
    return `${formatLocalizedNumber(bytes / (1024 * 1024), locale, { maximumFractionDigits: 2, minimumFractionDigits: 2 })} MB`;
  }
  return `${formatLocalizedNumber(bytes / (1024 * 1024 * 1024), locale, { maximumFractionDigits: 2, minimumFractionDigits: 2 })} GB`;
}
