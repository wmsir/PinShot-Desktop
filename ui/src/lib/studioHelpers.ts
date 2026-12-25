/**
 * Pure desktop studio helpers for v1.0.3:
 * - Per-tool annotation style memory (color + strokeWidth per tool)
 * - 5-bar real-time audio VU meter mapping
 * - Repeat-last-region validation & badge formatting
 * - Update-check banner formatting
 */

import {
  normalizeTextBackgroundColor,
  type AnnotationToolId,
} from './annotationEngine';
import type { RectArea } from './types';

export interface ToolStyleValue {
  color: string;
  strokeWidth: number;
  backgroundColor?: string;
}

export interface SavedCaptureRegion {
  displayId: number;
  region: RectArea;
}

export interface UpdateSummaryInput {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  notes: string;
}

export interface VuBarState {
  index: number;
  active: boolean;
  zone: 'low' | 'mid' | 'peak';
  heightPct: number;
}

export interface RecorderVuInput {
  micLevel: number;
  systemLevel: number;
  micMuted: boolean;
  recordMicrophone: boolean;
  recordSystemAudio: boolean;
  active: boolean;
}

export interface ResolvedRecorderVuSignal {
  level: number;
  allMuted: boolean;
}

/**
 * Resolves the effective audio VU meter level and overall muted state across independent
 * system-audio and microphone tracks so default system-audio-only recordings animate smoothly
 * even when the microphone track is off or muted (`micMuted: true`).
 */
export function resolveRecorderVuSignal(input: RecorderVuInput): ResolvedRecorderVuSignal {
  const allMuted = !input.recordSystemAudio && (!input.recordMicrophone || input.micMuted);
  if (!input.active || allMuted) {
    return { level: 0, allMuted };
  }
  const safeMic = Number.isFinite(input.micLevel) ? Math.max(0, Math.min(1, input.micLevel)) : 0;
  const safeSys = Number.isFinite(input.systemLevel) ? Math.max(0, Math.min(1, input.systemLevel)) : 0;
  const micActive = input.recordMicrophone && !input.micMuted ? safeMic : 0;
  const sysActive = input.recordSystemAudio ? safeSys : 0;
  return {
    level: Math.max(micActive, sysActive),
    allMuted: false,
  };
}

export const DEFAULT_TOOL_STYLES: Readonly<Record<string, ToolStyleValue>> = {
  select: { color: '#EF4444', strokeWidth: 4 },
  rect: { color: '#EF4444', strokeWidth: 3 },
  ellipse: { color: '#EF4444', strokeWidth: 3 },
  arrow: { color: '#EF4444', strokeWidth: 3 },
  curvedArrow: { color: '#EF4444', strokeWidth: 3 },
  line: { color: '#EF4444', strokeWidth: 3 },
  pen: { color: '#EF4444', strokeWidth: 4 },
  highlight: { color: '#FACC15', strokeWidth: 16 },
  stepNumber: { color: '#EF4444', strokeWidth: 4 },
  text: { color: '#EF4444', strokeWidth: 4, backgroundColor: 'transparent' },
  callout: { color: '#EF4444', strokeWidth: 4, backgroundColor: '#FFFFFF' },
  sticker: { color: '#F59E0B', strokeWidth: 4 },
  imageOverlay: { color: '#FFFFFF', strokeWidth: 3 },
  mosaic: { color: '#111827', strokeWidth: 6 },
  blur: { color: '#111827', strokeWidth: 6 },
  redact: { color: '#111827', strokeWidth: 4 },
  spotlight: { color: '#FFFFFF', strokeWidth: 2 },
  ruler: { color: '#0EA5E9', strokeWidth: 2 },
  loupe: { color: '#0EA5E9', strokeWidth: 3 },
  eraser: { color: '#FFFFFF', strokeWidth: 4 },
};

function clampStrokeWidth(width: number): number {
  if (!Number.isFinite(width)) return 4;
  return Math.max(1, Math.min(32, Math.round(width)));
}

export function resolveToolStyle(
  tool: AnnotationToolId,
  savedStyles?: Record<string, ToolStyleValue> | null
): ToolStyleValue {
  const fallback = DEFAULT_TOOL_STYLES[tool] ?? { color: '#EF4444', strokeWidth: 4 };
  const custom = savedStyles?.[tool];
  if (!custom) {
    return { ...fallback };
  }
  const color =
    typeof custom.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(custom.color.trim())
      ? custom.color.trim().toUpperCase()
      : fallback.color;
  const resolved: ToolStyleValue = {
    color,
    strokeWidth: clampStrokeWidth(custom.strokeWidth),
  };
  if (tool === 'text' || custom.backgroundColor !== undefined || fallback.backgroundColor !== undefined) {
    resolved.backgroundColor = normalizeTextBackgroundColor(
      custom.backgroundColor ?? fallback.backgroundColor
    );
  }
  return resolved;
}

export function updateToolStyleMap(
  savedStyles: Record<string, ToolStyleValue> | null | undefined,
  tool: AnnotationToolId,
  patch: Partial<ToolStyleValue>
): Record<string, ToolStyleValue> {
  const next: Record<string, ToolStyleValue> = {};
  if (savedStyles) {
    for (const [k, v] of Object.entries(savedStyles)) {
      next[k] = {
        color: v.color,
        strokeWidth: v.strokeWidth,
        ...(v.backgroundColor !== undefined
          ? { backgroundColor: normalizeTextBackgroundColor(v.backgroundColor) }
          : {}),
      };
    }
  }
  const current = resolveToolStyle(tool, next);
  const updated: ToolStyleValue = {
    color:
      typeof patch.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(patch.color.trim())
        ? patch.color.trim().toUpperCase()
        : current.color,
    strokeWidth:
      patch.strokeWidth !== undefined ? clampStrokeWidth(patch.strokeWidth) : current.strokeWidth,
  };
  if (
    tool === 'text' ||
    patch.backgroundColor !== undefined ||
    current.backgroundColor !== undefined
  ) {
    updated.backgroundColor = normalizeTextBackgroundColor(
      patch.backgroundColor !== undefined ? patch.backgroundColor : current.backgroundColor
    );
  }
  next[tool] = updated;
  return next;
}

/**
 * Maps a linear RMS/peak audio level (`0.0..=1.0`) into `barCount` discrete VU bars
 * with a gentle perceptual curve so speech visibly animates bars 1..4 while loud peaks hit bar 5.
 * When `muted` is true (or level is non-finite/near-zero), all bars render flat & inactive.
 */
export function computeVuMeterBars(
  level: number,
  muted: boolean,
  barCount: number = 5
): VuBarState[] {
  const count = Math.max(3, Math.min(12, Math.floor(barCount)));
  const clamped = !muted && Number.isFinite(level) ? Math.max(0, Math.min(1, level)) : 0;
  // Perceptual gamma lift so normal conversational speech (~0.12-0.45 RMS) moves bars smoothly
  const perceptual = clamped > 0.008 ? Math.pow(clamped, 0.62) : 0;

  const bars: VuBarState[] = [];
  for (let i = 0; i < count; i++) {
    const threshold = (i + 0.45) / count;
    const active = perceptual >= threshold;
    const zone: 'low' | 'mid' | 'peak' =
      i >= count - 1 ? 'peak' : i >= Math.floor(count * 0.6) ? 'mid' : 'low';
    const baseHeight = Math.round(((i + 1) / count) * 85 + 15);
    bars.push({
      index: i,
      active,
      zone,
      heightPct: active ? baseHeight : 22,
    });
  }
  return bars;
}

export function canRepeatLastCapture(saved?: SavedCaptureRegion | null): boolean {
  if (!saved || !saved.region) return false;
  return (
    Number.isFinite(saved.region.width) &&
    Number.isFinite(saved.region.height) &&
    saved.region.width >= 8 &&
    saved.region.height >= 8
  );
}

export function formatLastCaptureBadge(saved?: SavedCaptureRegion | null): string {
  if (!canRepeatLastCapture(saved) || !saved) return '';
  return `${Math.round(saved.region.width)}×${Math.round(saved.region.height)}`;
}

export function formatUpdateSummary(result: UpdateSummaryInput): string {
  if (result.hasUpdate && result.latestVersion.trim().length > 0) {
    return `发现新版本 v${result.latestVersion.replace(/^v/i, '')}`;
  }
  return `已是最新版本 v${result.currentVersion.replace(/^v/i, '')}`;
}

/**
 * Returns true when a keyboard event originated from a form control or contentEditable element
 * so global overlay/window shortcuts do not hijack text typing, IME input, or slider controls.
 */
export function isEditableEventTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const el = target as {
    tagName?: unknown;
    isContentEditable?: unknown;
    getAttribute?: (name: string) => string | null;
  };
  if (el.isContentEditable === true) return true;
  if (typeof el.getAttribute === 'function') {
    const ce = el.getAttribute('contenteditable');
    if (ce === '' || ce === 'true' || ce === 'plaintext-only') return true;
  }
  const tag = typeof el.tagName === 'string' ? el.tagName.toUpperCase() : '';
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
}
