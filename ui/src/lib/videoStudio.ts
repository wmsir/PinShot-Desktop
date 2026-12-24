/**
 * 瞬贴 PinShot 演播室多轨视频编辑与实时预览合成引擎
 * 与 Rust 端 `crates/pinshot-core/src/video_studio.rs` 保持 1:1 数学与布局对齐。
 */

import type {
  CursorSample,
  StudioAnnotation,
  StudioBackgroundConfig,
  StudioBackgroundKind,
  StudioCaptionCue,
  StudioClipSegment,
  StudioExportResolution,
  StudioOverlayStamp,
  StudioZoomSegment,
  VideoStudioProject,
} from './types';

export interface StudioBgPreset {
  id: string;
  name: string;
  kind: StudioBackgroundKind;
  colorStart: string;
  colorEnd: string;
  angleDeg: number;
}

export const STUDIO_BACKGROUND_PRESETS: readonly StudioBgPreset[] = [
  {
    id: 'ocean_dusk',
    name: '海洋暮光',
    kind: 'gradient',
    colorStart: '#1E3A8A',
    colorEnd: '#0EA5E9',
    angleDeg: 135,
  },
  {
    id: 'aurora_violet',
    name: '极光紫蓝',
    kind: 'gradient',
    colorStart: '#6366F1',
    colorEnd: '#A855F7',
    angleDeg: 135,
  },
  {
    id: 'warm_sunset',
    name: '暖阳落日',
    kind: 'gradient',
    colorStart: '#F97316',
    colorEnd: '#EC4899',
    angleDeg: 130,
  },
  {
    id: 'emerald_mist',
    name: '森林翡翠',
    kind: 'gradient',
    colorStart: '#0F766E',
    colorEnd: '#22C55E',
    angleDeg: 140,
  },
  {
    id: 'obsidian_slate',
    name: '曜石暗夜',
    kind: 'gradient',
    colorStart: '#1E293B',
    colorEnd: '#0F172A',
    angleDeg: 150,
  },
  {
    id: 'sakura_glow',
    name: '樱花朝霞',
    kind: 'gradient',
    colorStart: '#F472B6',
    colorEnd: '#FB923C',
    angleDeg: 125,
  },
  {
    id: 'glacier_silver',
    name: '冰川极简',
    kind: 'gradient',
    colorStart: '#E2E8F0',
    colorEnd: '#94A3B8',
    angleDeg: 160,
  },
  {
    id: 'warm_paper',
    name: '暖米宣纸',
    kind: 'gradient',
    colorStart: '#FEF3C7',
    colorEnd: '#FDE68A',
    angleDeg: 145,
  },
  {
    id: 'deep_indigo',
    name: '深空靛蓝',
    kind: 'gradient',
    colorStart: '#0F172A',
    colorEnd: '#312E81',
    angleDeg: 135,
  },
  {
    id: 'coral_pulse',
    name: '珊瑚流光',
    kind: 'gradient',
    colorStart: '#EF4444',
    colorEnd: '#F59E0B',
    angleDeg: 135,
  },
  {
    id: 'pure_cinema',
    name: '纯黑剧场',
    kind: 'solid',
    colorStart: '#0B1120',
    colorEnd: '#0B1120',
    angleDeg: 135,
  },
  {
    id: 'clean_none',
    name: '无背景原画',
    kind: 'none',
    colorStart: '#0F172A',
    colorEnd: '#0F172A',
    angleDeg: 135,
  },
];

export interface StudioCameraState {
  zoom: number;
  centerX: number;
  centerY: number;
}

export interface StudioCursorState {
  x: number;
  y: number;
  visible: boolean;
  rippleProgress: number | null;
}

export interface StudioCanvasLayout {
  canvasWidth: number;
  canvasHeight: number;
  cardX: number;
  cardY: number;
  cardWidth: number;
  cardHeight: number;
  chromeHeight: number;
  videoX: number;
  videoY: number;
  videoWidth: number;
  videoHeight: number;
  cornerRadius: number;
}

interface MappedSegment {
  srcStartMs: number;
  srcEndMs: number;
  outStartMs: number;
  outEndMs: number;
  speed: number;
  muted: boolean;
}

export class StudioTimelineMapper {
  private readonly segments: MappedSegment[] = [];
  public readonly totalOutputMs: number;

  constructor(rawSegments: readonly StudioClipSegment[], sourceDurationMs: number) {
    const active = rawSegments
      .filter((s) => !s.deleted && s.endMs > s.startMs + 20)
      .map((s) => ({ ...s }));
    if (active.length === 0 && sourceDurationMs > 0) {
      active.push({
        id: 'seg_full',
        startMs: 0,
        endMs: sourceDurationMs,
        speed: 1,
        muted: false,
        deleted: false,
      });
    }
    active.sort((a, b) => a.startMs - b.startMs);

    let outCursor = 0;
    for (const seg of active) {
      const s0 = Math.min(Math.max(0, seg.startMs), sourceDurationMs);
      const s1 = Math.min(Math.max(0, seg.endMs), sourceDurationMs);
      if (s1 <= s0) continue;
      const speed = Number.isFinite(seg.speed) ? Math.min(8, Math.max(0.25, seg.speed)) : 1;
      const outSpan = Math.max(1, Math.round((s1 - s0) / speed));
      this.segments.push({
        srcStartMs: s0,
        srcEndMs: s1,
        outStartMs: outCursor,
        outEndMs: outCursor + outSpan,
        speed,
        muted: seg.muted,
      });
      outCursor += outSpan;
    }
    this.totalOutputMs = outCursor;
  }

  outputToSource(outMs: number): { srcMs: number; speed: number; muted: boolean } | null {
    for (const seg of this.segments) {
      if (outMs >= seg.outStartMs && outMs <= seg.outEndMs) {
        const relOut = outMs - seg.outStartMs;
        const srcMs = Math.min(seg.srcEndMs, seg.srcStartMs + Math.round(relOut * seg.speed));
        return { srcMs, speed: seg.speed, muted: seg.muted };
      }
    }
    return null;
  }

  sourceToOutput(srcMs: number): { outMs: number; speed: number; muted: boolean } | null {
    for (const seg of this.segments) {
      if (srcMs >= seg.srcStartMs && srcMs <= seg.srcEndMs) {
        const relSrc = srcMs - seg.srcStartMs;
        const outMs = Math.min(seg.outEndMs, seg.outStartMs + Math.round(relSrc / seg.speed));
        return { outMs, speed: seg.speed, muted: seg.muted };
      }
    }
    return null;
  }

  /** Finds the next kept source timestamp >= srcMs, skipping deleted cuts cleanly during playback. */
  nextActiveSourceMs(srcMs: number): { srcMs: number; speed: number; muted: boolean } | null {
    for (const seg of this.segments) {
      if (srcMs <= seg.srcEndMs) {
        return {
          srcMs: Math.max(srcMs, seg.srcStartMs),
          speed: seg.speed,
          muted: seg.muted,
        };
      }
    }
    return null;
  }
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function smootherstep(t: number): number {
  const x = clamp(t, 0, 1);
  return x * x * x * (x * (x * 6 - 15) + 10);
}

export function sampleSmoothCursorPos(
  samples: readonly CursorSample[],
  srcMs: number,
  smoothing: number
): { x: number; y: number; pressed: boolean } | null {
  if (samples.length === 0) return null;
  let lo = 0;
  let hi = samples.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (samples[mid].tMs <= srcMs) lo = mid + 1;
    else hi = mid;
  }
  const idx = lo;
  const windowMs = Math.round(clamp(smoothing, 0, 1) * 180);
  if (windowMs < 12) {
    if (idx === 0) {
      const s = samples[0];
      return { x: clamp(s.x, 0, 1), y: clamp(s.y, 0, 1), pressed: s.pressed };
    }
    if (idx >= samples.length) {
      const s = samples[samples.length - 1];
      return { x: clamp(s.x, 0, 1), y: clamp(s.y, 0, 1), pressed: s.pressed };
    }
    const a = samples[idx - 1];
    const b = samples[idx];
    const span = Math.max(1, b.tMs - a.tMs);
    const alpha = clamp((srcMs - a.tMs) / span, 0, 1);
    return {
      x: clamp(a.x + (b.x - a.x) * alpha, 0, 1),
      y: clamp(a.y + (b.y - a.y) * alpha, 0, 1),
      pressed: a.pressed,
    };
  }

  const minT = Math.max(0, srcMs - windowMs);
  const maxT = srcMs + Math.floor(windowMs / 3);
  let sLo = 0;
  let sHi = samples.length;
  while (sLo < sHi) {
    const mid = (sLo + sHi) >> 1;
    if (samples[mid].tMs < minT) sLo = mid + 1;
    else sHi = mid;
  }

  let wSum = 0;
  let xSum = 0;
  let ySum = 0;
  let anyPressed = false;
  const sigma = Math.max(12, windowMs * 0.45);
  for (let i = sLo; i < samples.length; i += 1) {
    const s = samples[i];
    if (s.tMs > maxT) break;
    const dt = (s.tMs - srcMs) / sigma;
    const w = Math.max(0.01, Math.exp(-0.5 * dt * dt));
    wSum += w;
    xSum += clamp(s.x, 0, 1) * w;
    ySum += clamp(s.y, 0, 1) * w;
    if (s.pressed && Math.abs(s.tMs - srcMs) <= 80) anyPressed = true;
  }
  if (wSum > 0) {
    return {
      x: clamp(xSum / wSum, 0, 1),
      y: clamp(ySum / wSum, 0, 1),
      pressed: anyPressed,
    };
  }
  const fb = samples[Math.min(idx, samples.length - 1)];
  return { x: clamp(fb.x, 0, 1), y: clamp(fb.y, 0, 1), pressed: fb.pressed };
}

export function evaluateCameraAtMs(project: VideoStudioProject, srcMs: number): StudioCameraState {
  for (const z of project.zoomSegments) {
    if (srcMs < z.startMs || srcMs > z.endMs || z.endMs <= z.startMs) continue;
    const targetZoom = clamp(z.scale, 1, 3.5);
    const span = z.endMs - z.startMs;
    const ease = Math.max(1, Math.min(Math.floor(span / 2), clamp(z.easingMs, 80, 900)));

    let weight = 1;
    if (srcMs < z.startMs + ease) {
      weight = smootherstep((srcMs - z.startMs) / ease);
    } else if (srcMs > z.endMs - ease) {
      weight = smootherstep((z.endMs - srcMs) / ease);
    }

    let fx = z.focusX;
    let fy = z.focusY;
    if (z.autoFollow) {
      const cur = sampleSmoothCursorPos(project.telemetry.cursorSamples, srcMs, 0.85);
      if (cur) {
        fx = cur.x;
        fy = cur.y;
      }
    }

    const zoom = 1 + (targetZoom - 1) * weight;
    const halfView = 0.5 / zoom;
    const cx = clamp(0.5 + (fx - 0.5) * weight, halfView, 1 - halfView);
    const cy = clamp(0.5 + (fy - 0.5) * weight, halfView, 1 - halfView);
    return { zoom, centerX: cx, centerY: cy };
  }
  return { zoom: 1, centerX: 0.5, centerY: 0.5 };
}

export function evaluateCursorAtMs(
  project: VideoStudioProject,
  srcMs: number
): StudioCursorState | null {
  if (!project.cursor.enabled) return null;
  const sampled = sampleSmoothCursorPos(
    project.telemetry.cursorSamples,
    srcMs,
    project.cursor.smoothing
  );
  if (!sampled) return null;

  let visible = true;
  if (project.cursor.hideWhenIdle && project.telemetry.cursorSamples.length >= 2) {
    const lookbackMs = 2200;
    const prev = sampleSmoothCursorPos(
      project.telemetry.cursorSamples,
      Math.max(0, srcMs - lookbackMs),
      0.2
    );
    if (prev) {
      const dist = Math.hypot(sampled.x - prev.x, sampled.y - prev.y);
      const recentClick = project.telemetry.clicks.some(
        (c) => c.tMs <= srcMs && srcMs - c.tMs <= lookbackMs
      );
      if (dist < 0.004 && !recentClick && srcMs > lookbackMs) {
        visible = false;
      }
    }
  }

  let rippleProgress: number | null = null;
  if (project.cursor.clickRipple) {
    for (let i = project.telemetry.clicks.length - 1; i >= 0; i -= 1) {
      const c = project.telemetry.clicks[i];
      if (c.tMs <= srcMs && srcMs - c.tMs <= 420) {
        rippleProgress = clamp((srcMs - c.tMs) / 420, 0, 1);
        break;
      }
    }
  }

  return { x: sampled.x, y: sampled.y, visible, rippleProgress };
}

export function computeStudioCanvasLayout(
  srcW: number,
  srcH: number,
  bg: StudioBackgroundConfig,
  resolution: StudioExportResolution
): StudioCanvasLayout {
  const sw = Math.max(16, Math.round(srcW));
  const sh = Math.max(16, Math.round(srcH));
  let targetW = 1920;
  let targetH = 1080;

  if (bg.aspectRatio === 'auto') {
    const maxLong =
      resolution === 'source'
        ? Math.min(3840, Math.max(sw, sh))
        : resolution === '720p'
          ? 1280
          : resolution === '4k'
            ? 3840
            : 1920;
    const pad = bg.kind === 'none' ? 0 : Math.min(180, bg.paddingPx);
    const rawW = sw + pad * 2;
    const rawH = sh + pad * 2;
    const longSide = Math.max(1, Math.max(rawW, rawH));
    const scale = Math.min(1, maxLong / longSide);
    targetW = Math.max(64, Math.round(rawW * scale)) & ~1;
    targetH = Math.max(64, Math.round(rawH * scale)) & ~1;
  } else {
    const ratios: Record<string, [number, number]> = {
      '16_9': [16, 9],
      '9_16': [9, 16],
      '4_3': [4, 3],
      '1_1': [1, 1],
      '4_5': [4, 5],
    };
    const [rw, rh] = ratios[bg.aspectRatio] ?? [16, 9];
    const base =
      resolution === '720p'
        ? 720
        : resolution === '4k'
          ? 2160
          : resolution === 'source'
            ? clamp(sh, 720, 2160)
            : 1080;
    const cw = rw >= rh ? Math.round(base * (rw / rh)) : Math.round(base);
    const ch = rw >= rh ? Math.round(base) : Math.round(base * (rh / rw));
    targetW = clamp(cw, 64, 3840) & ~1;
    targetH = clamp(ch, 64, 3840) & ~1;
  }

  const padPx =
    bg.kind === 'none'
      ? 0
      : Math.min(
          Math.floor(targetW / 4),
          Math.floor(targetH / 4),
          Math.round((Math.min(180, bg.paddingPx) * Math.min(targetW, targetH)) / 1080)
        );
  const chromeH =
    bg.showWindowChrome && bg.kind !== 'none'
      ? clamp(Math.round(targetH * 0.032), 20, 44)
      : 0;

  const availW = Math.max(16, targetW - padPx * 2);
  const availH = Math.max(16, targetH - padPx * 2 - chromeH);
  const fitScale = Math.min(availW / sw, availH / sh);
  const videoW = clamp(Math.round(sw * fitScale), 16, availW);
  const videoH = clamp(Math.round(sh * fitScale), 16, availH);
  const cardW = videoW;
  const cardH = videoH + chromeH;
  const cardX = Math.floor((targetW - cardW) / 2);
  const cardY = Math.floor((targetH - cardH) / 2);
  const cornerRadius =
    bg.kind === 'none'
      ? 0
      : Math.min(
          Math.floor(cardW / 4),
          Math.floor(cardH / 4),
          Math.round((Math.min(48, bg.cornerRadiusPx) * Math.min(targetW, targetH)) / 1080)
        );

  return {
    canvasWidth: targetW,
    canvasHeight: targetH,
    cardX,
    cardY,
    cardWidth: cardW,
    cardHeight: cardH,
    chromeHeight: chromeH,
    videoX: cardX,
    videoY: cardY + chromeH,
    videoWidth: videoW,
    videoHeight: videoH,
    cornerRadius,
  };
}

/** Splits the clip segment containing `splitMs` into two adjacent segments cleanly. */
export function splitClipSegmentsAtMs(
  segments: readonly StudioClipSegment[],
  splitMs: number,
  minSpanMs = 250
): StudioClipSegment[] {
  const out: StudioClipSegment[] = [];
  for (const seg of segments) {
    if (!seg.deleted && splitMs > seg.startMs + minSpanMs && splitMs < seg.endMs - minSpanMs) {
      out.push({
        ...seg,
        id: `${seg.id}_a_${Math.round(splitMs)}`,
        endMs: Math.round(splitMs),
      });
      out.push({
        ...seg,
        id: `${seg.id}_b_${Math.round(splitMs)}`,
        startMs: Math.round(splitMs),
      });
    } else {
      out.push({ ...seg });
    }
  }
  return out;
}

export function formatMsPrecise(ms: number): string {
  const safe = Math.max(0, ms);
  const totalSec = safe / 1000;
  const mins = Math.floor(totalSec / 60);
  const rem = totalSec - mins * 60;
  return `${String(mins).padStart(2, '0')}:${rem.toFixed(1).padStart(4, '0')}`;
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const rad = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

function drawCaptionOnContext(
  ctx: CanvasRenderingContext2D,
  cue: StudioCaptionCue,
  project: VideoStudioProject,
  canvasW: number,
  canvasH: number,
  referenceFrameHeight = canvasH
): void {
  const text = cue.text.trim();
  if (!text) return;
  const cap = project.captions;
  const scale = Math.max(0.55, referenceFrameHeight / 720);
  const fontPx = Math.round(clamp(cap.fontSizePx, 14, 72) * scale);
  ctx.save();
  ctx.font = `700 ${fontPx}px "PingFang SC", "Microsoft YaHei", "Noto Sans SC", system-ui, sans-serif`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';

  const lines = text.split('\n').slice(0, 3);
  const lineH = Math.round(fontPx * 1.32);
  const maxLineW = Math.max(...lines.map((l) => ctx.measureText(l).width), 40);
  const padX = Math.round(fontPx * 0.7);
  const padY = Math.round(fontPx * 0.36);
  const boxW = Math.min(canvasW - 32, maxLineW + padX * 2);
  const boxH = lines.length * lineH + padY * 2;
  const cx = canvasW / 2;
  const cy = clamp(cap.positionY, 0.12, 0.94) * canvasH;
  const bx = cx - boxW / 2;
  const by = cy - boxH / 2;

  if (cap.style === 'pill' || cap.style === 'karaoke') {
    ctx.fillStyle = cap.style === 'karaoke' ? 'rgba(37, 99, 235, 0.90)' : `${cap.bgColor}D9`;
    drawRoundedRectPath(ctx, bx, by, boxW, boxH, Math.round(fontPx * 0.45));
    ctx.fill();
  }

  for (let i = 0; i < lines.length; i += 1) {
    const ly = by + padY + lineH * (i + 0.5);
    if (cap.style === 'bold_outline' || cap.style === 'minimal') {
      ctx.lineWidth = cap.style === 'bold_outline' ? Math.max(4, fontPx * 0.18) : Math.max(2, fontPx * 0.1);
      ctx.strokeStyle = 'rgba(15, 23, 42, 0.92)';
      ctx.lineJoin = 'round';
      ctx.strokeText(lines[i], cx, ly, boxW - 12);
    }
    ctx.fillStyle = cap.textColor || '#FFFFFF';
    ctx.fillText(lines[i], cx, ly, boxW - 12);
  }
  ctx.restore();
}

/**
 * Renders the full 60fps Studio preview (background + shadow + rounded chrome + zoomed video +
 * timed annotations/blur + smooth vector cursor/ripple + captions) onto a Canvas 2D context.
 */
export function renderStudioPreviewFrame(
  ctx: CanvasRenderingContext2D,
  mediaSource: HTMLVideoElement | HTMLImageElement | null,
  srcW: number,
  srcH: number,
  project: VideoStudioProject,
  srcMs: number,
  previewResolution: StudioExportResolution = '720p'
): StudioCanvasLayout {
  const layout = computeStudioCanvasLayout(srcW, srcH, project.background, previewResolution);
  const { canvasWidth: cw, canvasHeight: ch } = layout;
  if (ctx.canvas.width !== cw || ctx.canvas.height !== ch) {
    ctx.canvas.width = cw;
    ctx.canvas.height = ch;
  }

  // 1. Background
  const bg = project.background;
  if (bg.kind === 'none') {
    ctx.fillStyle = '#0F172A';
    ctx.fillRect(0, 0, cw, ch);
  } else if (bg.kind === 'solid') {
    ctx.fillStyle = bg.colorStart || '#0F172A';
    ctx.fillRect(0, 0, cw, ch);
  } else {
    const rad = ((bg.angleDeg ?? 135) * Math.PI) / 180;
    const dx = Math.cos(rad);
    const dy = Math.sin(rad);
    const grad = ctx.createLinearGradient(
      cw * (0.5 - dx * 0.5),
      ch * (0.5 - dy * 0.5),
      cw * (0.5 + dx * 0.5),
      ch * (0.5 + dy * 0.5)
    );
    grad.addColorStop(0, bg.colorStart || '#1E3A8A');
    grad.addColorStop(1, bg.colorEnd || '#0EA5E9');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, cw, ch);
  }

  // 2. Drop shadow + rounded card clip
  ctx.save();
  if (bg.kind !== 'none' && bg.shadowStrength > 0.01) {
    ctx.shadowColor = `rgba(2, 6, 23, ${clamp(bg.shadowStrength * 0.72, 0, 0.85)})`;
    ctx.shadowBlur = Math.round(Math.min(cw, ch) * 0.045);
    ctx.shadowOffsetY = Math.round(Math.min(cw, ch) * 0.016);
    ctx.fillStyle = '#0F172A';
    drawRoundedRectPath(ctx, layout.cardX, layout.cardY, layout.cardWidth, layout.cardHeight, layout.cornerRadius);
    ctx.fill();
  }
  ctx.restore();

  ctx.save();
  drawRoundedRectPath(ctx, layout.cardX, layout.cardY, layout.cardWidth, layout.cardHeight, layout.cornerRadius);
  ctx.clip();

  // Optional macOS window chrome header
  if (layout.chromeHeight > 0) {
    ctx.fillStyle = '#1E293B';
    ctx.fillRect(layout.cardX, layout.cardY, layout.cardWidth, layout.chromeHeight);
    const dotR = clamp(layout.chromeHeight * 0.21, 3.5, 6.5);
    const dotY = layout.cardY + layout.chromeHeight * 0.5;
    const dotColors = ['#EF4444', '#F59E0B', '#22C55E'];
    for (let i = 0; i < dotColors.length; i += 1) {
      ctx.beginPath();
      ctx.arc(layout.cardX + dotR * 2.8 + i * dotR * 3.1, dotY, dotR, 0, Math.PI * 2);
      ctx.fillStyle = dotColors[i];
      ctx.fill();
    }
  }

  // 3. Zoomed source video viewport
  const cam = evaluateCameraAtMs(project, srcMs);
  const viewW = 1 / Math.max(1, cam.zoom);
  const viewH = 1 / Math.max(1, cam.zoom);
  const cropX0 = clamp(cam.centerX - viewW * 0.5, 0, 1 - viewW);
  const cropY0 = clamp(cam.centerY - viewH * 0.5, 0, 1 - viewH);

  ctx.fillStyle = '#020617';
  ctx.fillRect(layout.videoX, layout.videoY, layout.videoWidth, layout.videoHeight);
  if (mediaSource && srcW > 0 && srcH > 0) {
    try {
      ctx.drawImage(
        mediaSource,
        cropX0 * srcW,
        cropY0 * srcH,
        viewW * srcW,
        viewH * srcH,
        layout.videoX,
        layout.videoY,
        layout.videoWidth,
        layout.videoHeight
      );
    } catch {
      // Ignore transient video decode frames
    }
  }

  const mapNorm = (nx: number, ny: number): [number, number] => [
    layout.videoX + ((nx - cropX0) / viewW) * layout.videoWidth,
    layout.videoY + ((ny - cropY0) / viewH) * layout.videoHeight,
  ];

  // 4. Timed annotations (arrow, rect, ellipse, highlight, mosaic blur, step badge, text)
  const scaleRef = Math.max(0.65, layout.videoWidth / 1280);
  for (const ann of project.annotations) {
    if (srcMs < ann.startMs || srcMs > ann.endMs) continue;
    const [ax1, ay1] = mapNorm(ann.x, ann.y);
    const [ax2, ay2] = mapNorm(ann.x2, ann.y2);
    const sw = clamp(ann.strokeWidth * scaleRef, 2, 24);
    ctx.save();
    if (ann.kind === 'blur') {
      const rx = Math.round(Math.min(ax1, ax2));
      const ry = Math.round(Math.min(ay1, ay2));
      const rw = Math.max(8, Math.round(Math.abs(ax2 - ax1)));
      const rh = Math.max(8, Math.round(Math.abs(ay2 - ay1)));
      ctx.fillStyle = 'rgba(15, 23, 42, 0.72)';
      ctx.fillRect(rx, ry, rw, rh);
      ctx.strokeStyle = 'rgba(148, 163, 184, 0.5)';
      ctx.setLineDash([5, 4]);
      ctx.lineWidth = 1.5;
      ctx.strokeRect(rx, ry, rw, rh);
    } else if (ann.kind === 'highlight') {
      ctx.fillStyle = `${ann.color || '#FACC15'}58`;
      ctx.fillRect(
        Math.min(ax1, ax2),
        Math.min(ay1, ay2),
        Math.abs(ax2 - ax1),
        Math.abs(ay2 - ay1)
      );
    } else if (ann.kind === 'rect') {
      ctx.strokeStyle = ann.color || '#EF4444';
      ctx.lineWidth = sw;
      ctx.strokeRect(
        Math.min(ax1, ax2),
        Math.min(ay1, ay2),
        Math.abs(ax2 - ax1),
        Math.abs(ay2 - ay1)
      );
    } else if (ann.kind === 'ellipse') {
      ctx.strokeStyle = ann.color || '#EF4444';
      ctx.lineWidth = sw;
      ctx.beginPath();
      ctx.ellipse(
        (ax1 + ax2) / 2,
        (ay1 + ay2) / 2,
        Math.max(6, Math.abs(ax2 - ax1) / 2),
        Math.max(6, Math.abs(ay2 - ay1) / 2),
        0,
        0,
        Math.PI * 2
      );
      ctx.stroke();
    } else if (ann.kind === 'arrow') {
      ctx.strokeStyle = ann.color || '#EF4444';
      ctx.lineWidth = sw;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(ax1, ay1);
      ctx.lineTo(ax2, ay2);
      ctx.stroke();
      const ang = Math.atan2(ay2 - ay1, ax2 - ax1);
      const headLen = clamp(sw * 4.2, 12, 34);
      ctx.beginPath();
      ctx.moveTo(ax2, ay2);
      ctx.lineTo(ax2 - headLen * Math.cos(ang - 0.52), ay2 - headLen * Math.sin(ang - 0.52));
      ctx.moveTo(ax2, ay2);
      ctx.lineTo(ax2 - headLen * Math.cos(ang + 0.52), ay2 - headLen * Math.sin(ang + 0.52));
      ctx.stroke();
    } else if (ann.kind === 'step_badge') {
      const rad = clamp(18 * scaleRef, 12, 30);
      ctx.beginPath();
      ctx.arc(ax1, ay1, rad + 2.5, 0, Math.PI * 2);
      ctx.fillStyle = '#FFFFFF';
      ctx.fill();
      ctx.beginPath();
      ctx.arc(ax1, ay1, rad, 0, Math.PI * 2);
      ctx.fillStyle = ann.color || '#EF4444';
      ctx.fill();
      ctx.fillStyle = '#FFFFFF';
      ctx.font = `800 ${Math.round(rad * 1.15)}px system-ui, sans-serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(ann.stepNumber || 1), ax1, ay1 + 0.5);
    } else if (ann.kind === 'text' && ann.text.trim()) {
      const fontSize = Math.round(clamp(24 * scaleRef, 14, 42));
      ctx.font = `700 ${fontSize}px "PingFang SC", "Microsoft YaHei", system-ui, sans-serif`;
      const tw = ctx.measureText(ann.text).width;
      const pad = Math.round(fontSize * 0.42);
      ctx.fillStyle = 'rgba(15, 23, 42, 0.84)';
      drawRoundedRectPath(ctx, ax1 - pad, ay1 - fontSize / 2 - pad * 0.6, tw + pad * 2, fontSize + pad * 1.2, 8);
      ctx.fill();
      ctx.fillStyle = ann.color || '#FFFFFF';
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      ctx.fillText(ann.text, ax1, ay1);
    }
    ctx.restore();
  }

  // 5. Smooth custom cursor + click ripple
  const cur = evaluateCursorAtMs(project, srcMs);
  if (cur && cur.visible) {
    const [cx, cy] = mapNorm(cur.x, cur.y);
    const baseScale = clamp(project.cursor.scale, 0.8, 3) * Math.max(0.65, layout.videoWidth / 1280);
    ctx.save();
    if (cur.rippleProgress !== null) {
      const r = (8 + 30 * smootherstep(cur.rippleProgress)) * baseScale;
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.strokeStyle = project.cursor.rippleColor || '#38BDF8';
      ctx.globalAlpha = clamp(1 - cur.rippleProgress, 0, 1) * 0.85;
      ctx.lineWidth = 3.2 * baseScale;
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
    if (project.cursor.style === 'ring') {
      ctx.beginPath();
      ctx.arc(cx, cy, 13 * baseScale, 0, Math.PI * 2);
      ctx.strokeStyle = project.cursor.rippleColor || '#38BDF8';
      ctx.lineWidth = 2.8 * baseScale;
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx, cy, 3.2 * baseScale, 0, Math.PI * 2);
      ctx.fillStyle = '#FFFFFF';
      ctx.fill();
    } else {
      if (project.cursor.style === 'spotlight') {
        ctx.beginPath();
        ctx.arc(cx, cy, 24 * baseScale, 0, Math.PI * 2);
        ctx.fillStyle = 'rgba(250, 204, 21, 0.30)';
        ctx.fill();
      }
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(cx, cy + 18.5 * baseScale);
      ctx.lineTo(cx + 4.6 * baseScale, cy + 14.3 * baseScale);
      ctx.lineTo(cx + 7.8 * baseScale, cy + 21.0 * baseScale);
      ctx.lineTo(cx + 10.6 * baseScale, cy + 19.7 * baseScale);
      ctx.lineTo(cx + 7.4 * baseScale, cy + 13.0 * baseScale);
      ctx.lineTo(cx + 13.2 * baseScale, cy + 13.0 * baseScale);
      ctx.closePath();
      ctx.lineWidth = Math.max(2, 2.4 * baseScale);
      ctx.strokeStyle = '#FFFFFF';
      ctx.lineJoin = 'round';
      ctx.stroke();
      ctx.fillStyle = '#0F172A';
      ctx.fill();
    }
    ctx.restore();
  }

  ctx.restore(); // end rounded card clip

  // 6. Active caption cues on top of full Studio canvas
  if (project.captions.enabled) {
    for (const cue of project.captions.cues) {
      if (srcMs >= cue.startMs && srcMs <= cue.endMs) {
        drawCaptionOnContext(ctx, cue, project, cw, ch);
      }
    }
  }

  return layout;
}

/**
 * Pre-renders crisp CJK captions, text callouts, and step-badge digits into transparent PNG stamps
 * at the exact target export resolution so the zero-FFmpeg Rust compositor burns them cleanly.
 */
export function renderStudioOverlayStampsForExport(
  project: VideoStudioProject,
  resolution: StudioExportResolution
): StudioOverlayStamp[] {
  if (typeof document === 'undefined') return [];
  const layout = computeStudioCanvasLayout(
    project.sourceWidth,
    project.sourceHeight,
    project.background,
    resolution
  );
  const cw = layout.canvasWidth;
  const ch = layout.canvasHeight;
  const stamps: StudioOverlayStamp[] = [];

  const renderCanvasStamp = (
    id: string,
    startMs: number,
    endMs: number,
    drawFn: (ctx: CanvasRenderingContext2D, w: number, h: number) => void,
    w: number,
    h: number,
    x: number,
    y: number
  ): void => {
    const canvas = document.createElement('canvas');
    try {
      canvas.width = Math.max(2, Math.round(w));
      canvas.height = Math.max(2, Math.round(h));
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      drawFn(ctx, canvas.width, canvas.height);
      const dataUrl = canvas.toDataURL('image/png');
      const b64 = dataUrl.split(',')[1] || '';
      if (b64) {
        stamps.push({
          id,
          startMs,
          endMs,
          x: Math.round(x),
          y: Math.round(y),
          width: canvas.width,
          height: canvas.height,
          pngBase64: b64,
        });
      }
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  };

  // Caption cues rendered in a horizontal strip centered at positionY
  if (project.captions.enabled) {
    const stripH = clamp(Math.round(ch * 0.28), 96, Math.max(360, Math.round(ch * 0.36)));
    const centerY = clamp(project.captions.positionY, 0.12, 0.94) * ch;
    const stripY = Math.round(clamp(centerY - stripH / 2, 0, Math.max(0, ch - stripH)));
    for (const cue of project.captions.cues) {
      if (!cue.text.trim() || cue.endMs <= cue.startMs) continue;
      renderCanvasStamp(
        `cap_${cue.id}`,
        cue.startMs,
        cue.endMs,
        (ctx, w, h) => {
          const fakeProject: VideoStudioProject = {
            ...project,
            captions: {
              ...project.captions,
              positionY: 0.5,
            },
          };
          drawCaptionOnContext(ctx, cue, fakeProject, w, h, ch);
        },
        cw,
        stripH,
        0,
        stripY
      );
    }
  }

  // Text annotations & StepBadge numbers
  const scaleRef = Math.max(0.75, layout.videoWidth / 1280);
  for (const ann of project.annotations) {
    if (ann.endMs <= ann.startMs) continue;
    const ax = layout.videoX + ann.x * layout.videoWidth;
    const ay = layout.videoY + ann.y * layout.videoHeight;
    if (ann.kind === 'text' && ann.text.trim()) {
      const fontSize = Math.round(clamp(24 * scaleRef, 16, 48));
      const pad = Math.round(fontSize * 0.45);
      const estW = clamp(Math.round(ann.text.length * fontSize * 0.9 + pad * 3), 120, cw);
      const estH = fontSize + pad * 2;
      renderCanvasStamp(
        `txt_${ann.id}`,
        ann.startMs,
        ann.endMs,
        (ctx, w, h) => {
          ctx.font = `700 ${fontSize}px "PingFang SC", "Microsoft YaHei", system-ui, sans-serif`;
          const tw = Math.min(w - pad * 2, ctx.measureText(ann.text).width);
          ctx.fillStyle = 'rgba(15, 23, 42, 0.86)';
          drawRoundedRectPath(ctx, 2, 2, tw + pad * 2, h - 4, 8);
          ctx.fill();
          ctx.fillStyle = ann.color || '#FFFFFF';
          ctx.textAlign = 'left';
          ctx.textBaseline = 'middle';
          ctx.fillText(ann.text, pad + 2, h / 2, w - pad * 2);
        },
        estW,
        estH,
        ax - pad,
        ay - estH / 2
      );
    } else if (ann.kind === 'step_badge') {
      const rad = Math.round(clamp(18 * scaleRef, 12, 32));
      const box = (rad + 6) * 2;
      renderCanvasStamp(
        `step_${ann.id}`,
        ann.startMs,
        ann.endMs,
        (ctx, w, h) => {
          ctx.fillStyle = '#FFFFFF';
          ctx.font = `800 ${Math.round(rad * 1.15)}px system-ui, sans-serif`;
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(String(ann.stepNumber || 1), w / 2, h / 2 + 0.5);
        },
        box,
        box,
        ax - box / 2,
        ay - box / 2
      );
    }
  }

  return stamps;
}

export function createDefaultStudioAnnotation(
  kind: StudioAnnotation['kind'],
  atMs: number,
  durationMs: number,
  stepNumber: number
): StudioAnnotation {
  const startMs = Math.max(0, Math.round(atMs));
  const endMs = Math.min(Math.max(durationMs, startMs + 500), startMs + 2500);
  return {
    id: `ann_${Date.now()}_${Math.floor(Math.random() * 1000)}`,
    kind,
    startMs,
    endMs,
    x: 0.32,
    y: 0.34,
    x2: kind === 'step_badge' || kind === 'text' ? 0.32 : 0.62,
    y2: kind === 'step_badge' || kind === 'text' ? 0.34 : 0.56,
    color: kind === 'highlight' ? '#FACC15' : kind === 'text' ? '#FFFFFF' : '#EF4444',
    strokeWidth: 4,
    text: kind === 'text' ? '重点说明' : '',
    stepNumber,
  };
}

export function createDefaultStudioZoom(
  atMs: number,
  durationMs: number,
  scale = 1.85
): StudioZoomSegment {
  const startMs = Math.max(0, Math.round(atMs));
  const endMs = Math.min(Math.max(durationMs, startMs + 600), startMs + 2200);
  return {
    id: `zoom_${Date.now()}_${Math.floor(Math.random() * 1000)}`,
    startMs,
    endMs,
    scale,
    focusX: 0.5,
    focusY: 0.5,
    autoFollow: true,
    easingMs: 360,
  };
}
