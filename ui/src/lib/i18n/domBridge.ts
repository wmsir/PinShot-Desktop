/**
 * PinShot Desktop — Lossless DOM & Attribute Translation Bridge
 *
 * Translates UI text nodes and `title` / `placeholder` / `aria-label` / `alt` attributes across all
 * 19 Tauri windows dynamically without restart, while preserving original source strings in WeakMaps
 * so switching between any pair of the 17 locales is 100% lossless and skips all user content areas.
 */

export interface CompiledLocalePattern {
  readonly re: RegExp;
  readonly groups: readonly number[];
  readonly out: string;
  /** Longest literal substring outside `{n}` placeholders for fast pre-filtering before RegExp evaluation. */
  readonly anchor: string;
}

export interface CompiledLocaleDict {
  readonly exact: Map<string, string>;
  readonly patterns: readonly CompiledLocalePattern[];
  readonly cache: Map<string, string | null>;
}

const MAX_LOOKUP_CACHE_SIZE = 2048;
const HAN_RE = /[\u3400-\u9fff]/;
const TRANSLATABLE_ATTRS = ['title', 'placeholder', 'aria-label', 'alt'] as const;

/** User-generated content & non-UI selectors skipped during DOM translation. */
const SKIP_SELECTOR = [
  '[data-i18n-skip]',
  "[contenteditable='true']",
  "[contenteditable='']",
  'textarea',
  'pre',
  'code',
  'svg',
  'script',
  'style',
  '.text-pin-body',
  '.ocr-raw-text',
  '.ocr-editor',
  '.clip-preview-text',
  '.teleprompter-script',
  '.diag-pre',
  '.mono-value',
  '.row-text',
  '.row-note',
  '.tag-src',
  '.cue-p',
  '.cue-s',
  '.sub-primary',
  '.sub-secondary',
  '.lyric-line',
  '.poster-title',
  '.vc-ctx',
  '.vc-mean',
  '.media-title-text',
  '.qd-title',
  '.bb-name',
  '.qr-val',
  '.qr-text',
  '.fb-ticket-title',
  '.fb-ticket-text',
  '.card-title',
  '.text-preview',
  '.note-badge',
  '.q-txt',
  '.ocr-snippet',
  '.shelf-title',
  '.win-main',
  '.pe-file-name',
  '.slot-name',
  '.last-step-chip',
  '.focus-title',
].join(',');

const textOriginals = new WeakMap<Text, { orig: string; shown: string }>();
const attrOriginals = new WeakMap<Element, Map<string, { orig: string; shown: string }>>();

let currentLangCode = 'zh-CN';
let activeDict: CompiledLocaleDict | null = null;
let fallbackDict: CompiledLocaleDict | null = null;
let observer: MutationObserver | null = null;
let observerAttached = false;
let hasTranslatedDom = false;
let dialogsPatched = false;
let originalDocumentTitle: string | null = null;

function escapeRegex(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function compileLocaleDictionary(raw: Record<string, string>): CompiledLocaleDict {
  const exact = new Map<string, string>();
  const patterns: CompiledLocalePattern[] = [];

  for (const [src, translated] of Object.entries(raw)) {
    if (!translated) continue;
    if (!/\{\d+\}/.test(src)) {
      exact.set(src, translated);
      continue;
    }
    const groups: number[] = [];
    let longestAnchor = '';
    const regexBody = src
      .split(/(\{\d+\})/)
      .map((part) => {
        const m = part.match(/^\{(\d+)\}$/);
        if (m) {
          groups.push(Number(m[1]));
          return '([\\s\\S]*?)';
        }
        if (part.length > longestAnchor.length) {
          longestAnchor = part;
        }
        return escapeRegex(part);
      })
      .join('');
    patterns.push({
      re: new RegExp(`^${regexBody}$`),
      groups,
      out: translated,
      anchor: longestAnchor,
    });
  }

  patterns.sort((a, b) => b.re.source.length - a.re.source.length);
  return { exact, patterns, cache: new Map() };
}

function lookupCompiled(
  dict: CompiledLocaleDict | null,
  fallback: CompiledLocaleDict | null,
  core: string,
  depth = 0
): string | null {
  if (!dict) return null;
  const hit = dict.exact.get(core);
  if (hit !== undefined) return hit;
  if (depth === 0 && dict.cache.has(core)) {
    return dict.cache.get(core) ?? null;
  }
  if (depth > 1) return null;
  let resolved: string | null = null;
  for (const pat of dict.patterns) {
    if (pat.anchor && !core.includes(pat.anchor)) continue;
    const m = core.match(pat.re);
    if (!m) continue;
    resolved = pat.out.replace(/\{(\d+)\}/g, (_match, nStr: string) => {
      const idx = pat.groups.indexOf(Number(nStr));
      const captured = idx >= 0 ? (m[idx + 1] ?? '') : '';
      if (HAN_RE.test(captured)) {
        const sub = lookupWithFallback(dict, fallback, captured.trim(), depth + 1);
        if (sub !== null) return sub;
      }
      return captured;
    });
    break;
  }
  if (depth === 0) {
    if (dict.cache.size >= MAX_LOOKUP_CACHE_SIZE) {
      dict.cache.clear();
    }
    dict.cache.set(core, resolved);
  }
  return resolved;
}

function lookupWithFallback(
  primary: CompiledLocaleDict | null,
  fallback: CompiledLocaleDict | null,
  core: string,
  depth = 0
): string | null {
  const p = lookupCompiled(primary, fallback, core, depth);
  if (p !== null) return p;
  if (fallback && fallback !== primary) {
    return lookupCompiled(fallback, null, core, depth);
  }
  return null;
}

export function translateStringWithCompiled(
  text: string,
  primary: CompiledLocaleDict | null,
  fallback: CompiledLocaleDict | null
): string {
  if (!text || !HAN_RE.test(text) || (!primary && !fallback)) return text;
  const lead = text.match(/^\s*/)?.[0] ?? '';
  const trail = text.match(/\s*$/)?.[0] ?? '';
  const core = text.trim();
  if (!core || core.length > 260) return text;
  const normalizedSpaces = core.replace(/\s+/g, ' ');
  const hit =
    lookupWithFallback(primary, fallback, core) ??
    (normalizedSpaces !== core ? lookupWithFallback(primary, fallback, normalizedSpaces) : null);
  return hit === null ? text : lead + hit + trail;
}

function isSkippedElement(el: Element | null): boolean {
  return !el || Boolean(el.closest(SKIP_SELECTOR));
}

function processTextNode(node: Text): void {
  if (!node.isConnected) return;
  const currentData = node.data;
  if (!currentData) return;
  const rec = textOriginals.get(node);
  if (rec && currentData === rec.shown) return;

  if (currentLangCode === 'zh-CN') {
    if (rec) textOriginals.delete(node);
    return;
  }

  // Fast-path skip for ASCII/numeric/timecode updates BEFORE expensive closest(SKIP_SELECTOR) walk.
  if (!HAN_RE.test(currentData) || isSkippedElement(node.parentElement)) return;
  const shown = translateStringWithCompiled(currentData, activeDict, fallbackDict);
  if (shown === currentData) return;
  textOriginals.set(node, { orig: currentData, shown });
  node.data = shown;
}

function processElementAttrs(el: Element): void {
  if (currentLangCode === 'zh-CN') return;
  const isField = el.tagName === 'TEXTAREA' || el.tagName === 'INPUT';
  const host = isField ? el.parentElement : el;
  if (host && isSkippedElement(host)) return;

  for (const attr of TRANSLATABLE_ATTRS) {
    const val = el.getAttribute(attr);
    if (!val) continue;
    let map = attrOriginals.get(el);
    const rec = map?.get(attr);
    if (rec && val === rec.shown) continue;
    if (!HAN_RE.test(val)) continue;
    const shown = translateStringWithCompiled(val, activeDict, fallbackDict);
    if (shown === val) continue;
    if (!map) {
      map = new Map();
      attrOriginals.set(el, map);
    }
    map.set(attr, { orig: val, shown });
    el.setAttribute(attr, shown);
  }
}

function walkAndTranslate(root: Node): void {
  if (!root.isConnected || typeof document === 'undefined') return;
  if (root.nodeType === Node.TEXT_NODE) {
    processTextNode(root as Text);
    return;
  }
  if (root.nodeType !== Node.ELEMENT_NODE && root.nodeType !== Node.DOCUMENT_FRAGMENT_NODE) return;

  if (root.nodeType === Node.ELEMENT_NODE) {
    const el = root as Element;
    processElementAttrs(el);
    if (el.matches?.(SKIP_SELECTOR) && el.tagName !== 'TEXTAREA') return;
  }

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      if (node.nodeType === Node.ELEMENT_NODE) {
        const el = node as Element;
        processElementAttrs(el);
        return el.matches(SKIP_SELECTOR) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });

  let next: Node | null;
  while ((next = walker.nextNode())) {
    processTextNode(next as Text);
  }
}

function restoreOriginals(root: Node): void {
  if (typeof document === 'undefined') return;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  let node: Node | null = root;
  while (node) {
    if (node.nodeType === Node.TEXT_NODE) {
      const txt = node as Text;
      const rec = textOriginals.get(txt);
      if (rec && txt.data === rec.shown) {
        txt.data = rec.orig;
      }
      textOriginals.delete(txt);
    } else if (node.nodeType === Node.ELEMENT_NODE) {
      const el = node as Element;
      const map = attrOriginals.get(el);
      map?.forEach((rec, attr) => {
        if (el.getAttribute(attr) === rec.shown) {
          el.setAttribute(attr, rec.orig);
        }
      });
      attrOriginals.delete(el);
    }
    node = walker.nextNode();
  }
}

function patchBrowserDialogs(): void {
  if (dialogsPatched || typeof window === 'undefined') return;
  dialogsPatched = true;
  if (typeof window.confirm === 'function') {
    const nativeConfirm = window.confirm.bind(window);
    window.confirm = (msg?: string) =>
      nativeConfirm(
        msg === undefined || currentLangCode === 'zh-CN'
          ? msg
          : translateStringWithCompiled(String(msg), activeDict, fallbackDict)
      );
  }
  if (typeof window.alert === 'function') {
    const nativeAlert = window.alert.bind(window);
    window.alert = (msg?: unknown) =>
      nativeAlert(
        msg === undefined || currentLangCode === 'zh-CN'
          ? msg
          : translateStringWithCompiled(String(msg), activeDict, fallbackDict)
      );
  }
}

function syncObserverAttachment(): void {
  if (!observer || typeof document === 'undefined' || !document.body) return;
  const shouldObserve = currentLangCode !== 'zh-CN' && activeDict !== null;
  if (shouldObserve && !observerAttached) {
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: [...TRANSLATABLE_ATTRS],
    });
    observerAttached = true;
  } else if (!shouldObserve && observerAttached) {
    observer.disconnect();
    observerAttached = false;
  }
}

export function initDomObserver(): void {
  if (observer || typeof document === 'undefined' || typeof MutationObserver === 'undefined') {
    return;
  }
  patchBrowserDialogs();

  const attach = () => {
    if (observer || !document.body) return;
    observer = new MutationObserver((records) => {
      if (currentLangCode === 'zh-CN' || !activeDict) return;
      for (const rec of records) {
        if (rec.type === 'characterData') {
          processTextNode(rec.target as Text);
        } else if (rec.type === 'attributes') {
          if (rec.target.nodeType === Node.ELEMENT_NODE) {
            processElementAttrs(rec.target as Element);
          }
        } else if (rec.type === 'childList') {
          for (const added of rec.addedNodes) {
            walkAndTranslate(added);
          }
        }
      }
    });
    syncObserverAttachment();
    if (currentLangCode !== 'zh-CN' && activeDict) {
      hasTranslatedDom = true;
      walkAndTranslate(document.body);
      observer.takeRecords();
    }
  };

  if (document.body) {
    attach();
  } else {
    document.addEventListener('DOMContentLoaded', attach, { once: true });
  }
}

export function applyDomTranslation(
  langCode: string,
  primary: CompiledLocaleDict | null,
  fallback: CompiledLocaleDict | null
): void {
  currentLangCode = langCode;
  activeDict = primary;
  fallbackDict = fallback;

  if (typeof document === 'undefined' || !document.body) return;
  if (originalDocumentTitle === null && document.title) {
    originalDocumentTitle = document.title;
  }
  if (hasTranslatedDom) {
    restoreOriginals(document.body);
  }
  if (langCode === 'zh-CN' || !primary) {
    hasTranslatedDom = false;
    if (originalDocumentTitle !== null && document.title !== originalDocumentTitle) {
      document.title = originalDocumentTitle;
    }
  } else {
    hasTranslatedDom = true;
    walkAndTranslate(document.body);
    const baseTitle = originalDocumentTitle ?? document.title;
    if (baseTitle && HAN_RE.test(baseTitle)) {
      document.title = translateStringWithCompiled(baseTitle, primary, fallback);
    }
  }
  syncObserverAttachment();
  // Discard synthetic mutation records caused by our own bulk translation pass.
  observer?.takeRecords();
}
