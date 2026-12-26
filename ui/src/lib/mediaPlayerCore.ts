/**
 * PinShot Universal Media Player Pure Core + WebGL2 GPU Video Enhancement Shader Engine:
 * - Precision speed control (0.1x - 16.0x), frame-by-frame stepping, and geek touch/pointer gestures
 * - A-B intensive listening loop controller (with shadowing pause & slow-speed study)
 * - Interactive subtitle tokenizer for click-to-lookup vocabulary study
 * - Real WebGL2 GLSL ES 3.00 fragment shader (CAS sharpening, lightweight denoise, HDR tone mapping,
 *   shadow/gamma lift, color temperature, and live split-screen A/B comparison)
 * - Dynamic FontFace loader for external .ttf / .otf / .woff2 subtitle fonts
 */

import type { BilingualSubtitleCue } from './types';

export const MIN_PLAYBACK_SPEED = 0.1;
export const MAX_PLAYBACK_SPEED = 16.0;
export const SPEED_PRESETS: readonly number[] = [0.5, 0.75, 0.85, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];

export interface AbLoopState {
  enabled: boolean;
  startMs: number | null;
  endMs: number | null;
  shadowPauseMs: number;
  studySpeed: number;
  repeatCount: number;
  maxRepeats: number; // 0 = infinite
}

export type SubtitleDisplayMode = 'bilingual' | 'primary' | 'secondary' | 'blind_mask' | 'off';

export type HdrToSdrMode = 'off' | 'hdr10_aces' | 'hlg_filmic';

export type VocalAudioMode = 'normal' | 'karaoke_cancel' | 'vocal_boost';

export interface VideoEnhanceParams {
  enabled: boolean;
  presetId: string;
  sharpen: number; // 0.0 - 1.5
  denoise: number; // 0.0 - 1.0
  brightness: number; // -0.5 - 0.5
  contrast: number; // 0.5 - 1.8
  saturation: number; // 0.0 - 2.0
  gamma: number; // 0.5 - 2.0 (>1 lifts dark scenes)
  temperature: number; // -0.5 (cool) - 0.5 (warm)
  hdrToneMap: boolean;
  hdrToSdrMode?: HdrToSdrMode;
  splitCompare: boolean;
  splitRatio: number; // 0.0 - 1.0
}

export interface VideoEnhancePreset {
  id: string;
  label: string;
  desc: string;
  params: Omit<VideoEnhanceParams, 'enabled' | 'presetId' | 'splitCompare' | 'splitRatio'>;
}

export const VIDEO_ENHANCE_PRESETS: readonly VideoEnhancePreset[] = [
  {
    id: 'original',
    label: '原画直出',
    desc: '关闭所有画面滤镜，保持原始色域与细节',
    params: {
      sharpen: 0,
      denoise: 0,
      brightness: 0,
      contrast: 1.0,
      saturation: 1.0,
      gamma: 1.0,
      temperature: 0,
      hdrToneMap: false,
      hdrToSdrMode: 'off',
    },
  },
  {
    id: 'lecture_crisp',
    label: '网课文字超清',
    desc: '强化 CAS 边缘锐化与对比度，PPT 代码与板书清晰锐利',
    params: {
      sharpen: 0.95,
      denoise: 0.15,
      brightness: 0.03,
      contrast: 1.12,
      saturation: 1.05,
      gamma: 1.05,
      temperature: -0.02,
      hdrToneMap: false,
      hdrToSdrMode: 'off',
    },
  },
  {
    id: 'cinema_hdr',
    label: '影院 HDR 映射',
    desc: 'HDR10 PQ 逆转换 + BT.2020→BT.709 广色域还原 + ACES 电影色调映射',
    params: {
      sharpen: 0.45,
      denoise: 0.1,
      brightness: 0.02,
      contrast: 1.08,
      saturation: 1.12,
      gamma: 1.04,
      temperature: 0.04,
      hdrToneMap: true,
      hdrToSdrMode: 'hdr10_aces',
    },
  },
  {
    id: 'anime_vivid',
    label: '动漫通透锐化',
    desc: '线条自适应锐化 + 轻量去色块噪点 + 鲜明色彩',
    params: {
      sharpen: 0.85,
      denoise: 0.35,
      brightness: 0.02,
      contrast: 1.08,
      saturation: 1.24,
      gamma: 1.02,
      temperature: 0.02,
      hdrToneMap: false,
      hdrToSdrMode: 'off',
    },
  },
  {
    id: 'night_boost',
    label: '暗部提亮夜视',
    desc: 'HLG 柔光映射 + 暗场细节提亮，高光不过曝',
    params: {
      sharpen: 0.35,
      denoise: 0.25,
      brightness: 0.06,
      contrast: 1.04,
      saturation: 1.08,
      gamma: 1.32,
      temperature: 0.04,
      hdrToneMap: true,
      hdrToSdrMode: 'hlg_filmic',
    },
  },
];

export function createDefaultEnhanceParams(): VideoEnhanceParams {
  return {
    enabled: false,
    presetId: 'original',
    sharpen: 0,
    denoise: 0,
    brightness: 0,
    contrast: 1.0,
    saturation: 1.0,
    gamma: 1.0,
    temperature: 0,
    hdrToneMap: false,
    hdrToSdrMode: 'off',
    splitCompare: false,
    splitRatio: 0.5,
  };
}

export function resolveEffectiveHdrMode(params: VideoEnhanceParams): HdrToSdrMode {
  if (params.hdrToSdrMode === 'hdr10_aces' || params.hdrToSdrMode === 'hlg_filmic') {
    return params.hdrToSdrMode;
  }
  if (params.hdrToSdrMode === 'off') {
    return 'off';
  }
  return params.hdrToneMap ? 'hdr10_aces' : 'off';
}

export function hdrModeToUniformValue(mode: HdrToSdrMode): number {
  if (mode === 'hdr10_aces') return 1;
  if (mode === 'hlg_filmic') return 2;
  return 0;
}

// ============================================================================
// Pure Mathematical Reference for HDR10 (PQ + ACES) & HLG (OETF^-1 + Hable)
// ============================================================================

function clamp01(v: number): number {
  if (!Number.isFinite(v)) return 0;
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

function pqEotfChannel(pq: number): number {
  const m1 = 0.1593017578125;
  const m2 = 78.84375;
  const c1 = 0.8359375;
  const c2 = 18.8515625;
  const c3 = 18.6875;
  const p = Math.pow(Math.max(clamp01(pq), 0), 1 / m2);
  const num = Math.max(p - c1, 0);
  const den = Math.max(c2 - c3 * p, 1e-6);
  // Scale 10,000-nit absolute luminance to SDR reference white (~203 nits)
  return Math.pow(num / den, 1 / m1) * (10000 / 203);
}

function hlgInverseOetfChannel(v: number): number {
  const a = 0.17883277;
  const b = 0.28466892;
  const c = 0.55991073;
  const x = clamp01(v);
  if (x <= 0.5) {
    return (x * x) / 3;
  }
  return (Math.exp((x - c) / a) + b) / 12;
}

function bt2020ToBt709Rgb(r: number, g: number, b: number): [number, number, number] {
  const nr = Math.max(0, 1.660491 * r - 0.587641 * g - 0.072848 * b);
  const ng = Math.max(0, -0.12455 * r + 1.1329 * g - 0.008349 * b);
  const nb = Math.max(0, -0.018151 * r - 0.100579 * g + 1.118729 * b);
  return [nr, ng, nb];
}

function acesFilmicChannel(x: number): number {
  const v = Math.max(0, x);
  return clamp01((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14));
}

function hableCurveChannel(x: number): number {
  const a = 0.15;
  const b = 0.5;
  const c = 0.1;
  const d = 0.2;
  const e = 0.02;
  const f = 0.3;
  return ((x * (a * x + c * b) + d * e) / (x * (a * x + b) + d * f)) - e / f;
}

function linearToSrgbChannel(lin: number): number {
  const c = clamp01(lin);
  return c <= 0.0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
}

/** Reference HDR10 PQ -> BT.2020->BT.709 -> ACES Filmic -> sRGB pixel transform. */
export function evaluateHdr10AcesPixel(
  r: number,
  g: number,
  b: number
): [number, number, number] {
  const lr = pqEotfChannel(r);
  const lg = pqEotfChannel(g);
  const lb = pqEotfChannel(b);
  const [r709, g709, b709] = bt2020ToBt709Rgb(lr, lg, lb);
  return [
    linearToSrgbChannel(acesFilmicChannel(r709 * 0.65)),
    linearToSrgbChannel(acesFilmicChannel(g709 * 0.65)),
    linearToSrgbChannel(acesFilmicChannel(b709 * 0.65)),
  ];
}

/** Reference HLG inverse OETF -> BT.2020->BT.709 -> Hable Filmic -> sRGB pixel transform. */
export function evaluateHlgFilmicPixel(
  r: number,
  g: number,
  b: number
): [number, number, number] {
  const lr = hlgInverseOetfChannel(r);
  const lg = hlgInverseOetfChannel(g);
  const lb = hlgInverseOetfChannel(b);
  const ys = Math.max(1e-5, 0.2627 * lr + 0.678 * lg + 0.0593 * lb);
  const ootf = Math.pow(ys, 0.2) * 3.2;
  const [r709, g709, b709] = bt2020ToBt709Rgb(lr * ootf, lg * ootf, lb * ootf);
  const whiteScale = 1 / hableCurveChannel(11.2);
  return [
    linearToSrgbChannel(clamp01(hableCurveChannel(r709 * 1.35) * whiteScale)),
    linearToSrgbChannel(clamp01(hableCurveChannel(g709 * 1.35) * whiteScale)),
    linearToSrgbChannel(clamp01(hableCurveChannel(b709 * 1.35) * whiteScale)),
  ];
}

// ============================================================================
// Item 20: Real-Time WebAudio Vocal-Cancel & Vocal-Boost DSP Processor
// ============================================================================

export function computeVocalModeMixGains(mode: VocalAudioMode): {
  dry: number;
  karaoke: number;
  vocal: number;
} {
  if (mode === 'karaoke_cancel') {
    return { dry: 0, karaoke: 1, vocal: 0 };
  }
  if (mode === 'vocal_boost') {
    return { dry: 0, karaoke: 0, vocal: 1 };
  }
  return { dry: 1, karaoke: 0, vocal: 0 };
}

/**
 * Real-time stereo WebAudio vocal processor placed between EQ and master GainNode:
 * - `'normal'`: bit-transparent stereo bypass
 * - `'karaoke_cancel'`: stereo center-channel subtraction (L - R) with low-bass (<140Hz) preservation
 * - `'vocal_boost'`: stereo Mid (L + R) isolation + 180Hz HPF + 3.6kHz vocal presence peaking boost
 */
export class WebAudioVocalProcessor {
  public readonly input: GainNode;
  public readonly output: GainNode;
  private mode: VocalAudioMode = 'normal';
  private readonly dryGain: GainNode;
  private readonly karaokeGain: GainNode;
  private readonly vocalGain: GainNode;
  private readonly nodes: AudioNode[] = [];

  constructor(private readonly ctx: AudioContext) {
    this.input = ctx.createGain();
    this.output = ctx.createGain();

    // Path 1: Dry stereo bypass
    this.dryGain = ctx.createGain();
    this.dryGain.gain.value = 1;
    this.input.connect(this.dryGain);
    this.dryGain.connect(this.output);

    // Path 2: K-song vocal cancel (L - R center removal + 140Hz bass anchor)
    const splitter = ctx.createChannelSplitter(2);
    const invRight = ctx.createGain();
    invRight.gain.value = -1;
    const sideSum = ctx.createGain();
    sideSum.gain.value = 0.85;
    const invSide = ctx.createGain();
    invSide.gain.value = -1;

    const bassLowpass = ctx.createBiquadFilter();
    bassLowpass.type = 'lowpass';
    bassLowpass.frequency.value = 140;
    bassLowpass.Q.value = 0.707;
    const bassGain = ctx.createGain();
    bassGain.gain.value = 0.55;

    const karaokeMerger = ctx.createChannelMerger(2);
    this.karaokeGain = ctx.createGain();
    this.karaokeGain.gain.value = 0;

    this.input.connect(splitter);
    splitter.connect(sideSum, 0);
    splitter.connect(invRight, 1);
    invRight.connect(sideSum);
    sideSum.connect(karaokeMerger, 0, 0);
    sideSum.connect(invSide);
    invSide.connect(karaokeMerger, 0, 1);

    this.input.connect(bassLowpass);
    bassLowpass.connect(bassGain);
    bassGain.connect(karaokeMerger, 0, 0);
    bassGain.connect(karaokeMerger, 0, 1);

    karaokeMerger.connect(this.karaokeGain);
    this.karaokeGain.connect(this.output);

    // Path 3: Vocal boost (Mid (L+R)/2 + 180Hz HPF + 3.6kHz presence + 7.8kHz LPF)
    const midLeft = ctx.createGain();
    midLeft.gain.value = 0.5;
    const midRight = ctx.createGain();
    midRight.gain.value = 0.5;
    const midSum = ctx.createGain();
    const hp180 = ctx.createBiquadFilter();
    hp180.type = 'highpass';
    hp180.frequency.value = 180;
    hp180.Q.value = 0.707;
    const presenceEq = ctx.createBiquadFilter();
    presenceEq.type = 'peaking';
    presenceEq.frequency.value = 3600;
    presenceEq.Q.value = 1.1;
    presenceEq.gain.value = 5.5;
    const lp7800 = ctx.createBiquadFilter();
    lp7800.type = 'lowpass';
    lp7800.frequency.value = 7800;
    lp7800.Q.value = 0.707;
    const vocalMerger = ctx.createChannelMerger(2);
    this.vocalGain = ctx.createGain();
    this.vocalGain.gain.value = 0;

    splitter.connect(midLeft, 0);
    splitter.connect(midRight, 1);
    midLeft.connect(midSum);
    midRight.connect(midSum);
    midSum.connect(hp180);
    hp180.connect(presenceEq);
    presenceEq.connect(lp7800);
    lp7800.connect(vocalMerger, 0, 0);
    lp7800.connect(vocalMerger, 0, 1);
    vocalMerger.connect(this.vocalGain);
    this.vocalGain.connect(this.output);

    this.nodes.push(
      this.input,
      this.output,
      this.dryGain,
      splitter,
      invRight,
      sideSum,
      invSide,
      bassLowpass,
      bassGain,
      karaokeMerger,
      this.karaokeGain,
      midLeft,
      midRight,
      midSum,
      hp180,
      presenceEq,
      lp7800,
      vocalMerger,
      this.vocalGain
    );
  }

  public getMode(): VocalAudioMode {
    return this.mode;
  }

  public setMode(next: VocalAudioMode): void {
    this.mode = next;
    const gains = computeVocalModeMixGains(next);
    const now = this.ctx.currentTime;
    this.dryGain.gain.setTargetAtTime(gains.dry, now, 0.025);
    this.karaokeGain.gain.setTargetAtTime(gains.karaoke, now, 0.025);
    this.vocalGain.gain.setTargetAtTime(gains.vocal, now, 0.025);
  }

  public dispose(): void {
    for (const node of this.nodes) {
      try {
        node.disconnect();
      } catch {
        // Ignore already-disconnected nodes
      }
    }
  }
}

// ============================================================================
// Item 20 & 21: Word/Syllable Karaoke Timing Engine & Per-Track Offset Calibration
// ============================================================================

export interface KaraokeSyllable {
  text: string;
  startMs: number;
  endMs: number;
}

export interface KaraokeLineTiming {
  cueId: string;
  startMs: number;
  endMs: number;
  plainText: string;
  enhanced: boolean;
  syllables: KaraokeSyllable[];
}

export interface KaraokeSweepState {
  lineProgress: number; // 0..1
  syllableProgress: number[]; // per syllable 0..1
  activeSyllableIndex: number;
}

function parseInlineLrcTagMs(mm: string, ss: string, frac?: string): number {
  const m = Number.parseInt(mm, 10) || 0;
  const s = Number.parseInt(ss, 10) || 0;
  let ms = 0;
  if (frac) {
    if (frac.length === 1) ms = Number.parseInt(frac, 10) * 100;
    else if (frac.length === 2) ms = Number.parseInt(frac, 10) * 10;
    else ms = Number.parseInt(frac.slice(0, 3), 10);
  }
  return (m * 60 + s) * 1000 + ms;
}

function segmentKaraokeWeightedUnits(text: string): Array<{ text: string; weight: number }> {
  const units: Array<{ text: string; weight: number }> = [];
  const re =
    /([\u4E00-\u9FFF\u3040-\u30FF\uAC00-\uD7AF])|([A-Za-z0-9]+(?:'[A-Za-z]+)?)|(\s+)|([^\sA-Za-z0-9\u4E00-\u9FFF\u3040-\u30FF\uAC00-\uD7AF]+)/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text)) !== null) {
    if (match[1]) {
      units.push({ text: match[1], weight: 1.0 });
    } else if (match[2]) {
      units.push({ text: match[2], weight: Math.max(0.8, match[2].length * 0.36) });
    } else if (match[3]) {
      units.push({ text: match[3], weight: 0.15 });
    } else if (match[4]) {
      const p = match[4];
      const weight = /[。.!！?？…]/.test(p) ? 0.95 : /[，,、;；:：]/.test(p) ? 0.65 : 0.3;
      units.push({ text: p, weight });
    }
  }
  return units;
}

/**
 * Parses either an Enhanced LRC line (`<00:12.34>字<00:12.68>词`) or a regular LRC/SRT line
 * (via punctuation/character-weighted interpolation) into syllable-accurate karaoke timing.
 */
export function parseEnhancedLrcLine(
  rawText: string,
  lineStartMs: number,
  lineEndMs: number,
  cueId = 'line'
): KaraokeLineTiming {
  const safeStart = Math.max(0, Math.round(lineStartMs));
  const safeEnd = Math.max(safeStart + 200, Math.round(lineEndMs));
  const cleaned = rawText.replace(/^(?:\[\d{1,3}:\d{2}(?:[.:]\d{1,3})?\])+/, '').trim();

  const tagRe = /<(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?>/g;
  const matches: Array<{ idx: number; endIdx: number; ms: number }> = [];
  let m: RegExpExecArray | null;
  while ((m = tagRe.exec(cleaned)) !== null) {
    matches.push({
      idx: m.index,
      endIdx: m.index + m[0].length,
      ms: parseInlineLrcTagMs(m[1], m[2], m[3]),
    });
  }

  if (matches.length > 0) {
    const syllables: KaraokeSyllable[] = [];
    if (matches[0].idx > 0) {
      const lead = cleaned.slice(0, matches[0].idx);
      if (lead) {
        syllables.push({
          text: lead,
          startMs: safeStart,
          endMs: Math.max(safeStart + 40, matches[0].ms),
        });
      }
    }
    for (let i = 0; i < matches.length; i++) {
      const cur = matches[i];
      const nextIdx = i + 1 < matches.length ? matches[i + 1].idx : cleaned.length;
      const segText = cleaned.slice(cur.endIdx, nextIdx);
      const segEnd =
        i + 1 < matches.length
          ? Math.max(cur.ms + 40, matches[i + 1].ms)
          : Math.max(cur.ms + 120, safeEnd);
      if (segText) {
        syllables.push({ text: segText, startMs: cur.ms, endMs: segEnd });
      }
    }
    const plainText = syllables.map((s) => s.text).join('');
    const effStart = syllables[0]?.startMs ?? safeStart;
    const effEnd = Math.max(safeEnd, syllables[syllables.length - 1]?.endMs ?? safeEnd);
    return {
      cueId,
      startMs: effStart,
      endMs: effEnd,
      plainText,
      enhanced: true,
      syllables,
    };
  }

  const units = segmentKaraokeWeightedUnits(cleaned);
  if (units.length === 0) {
    return {
      cueId,
      startMs: safeStart,
      endMs: safeEnd,
      plainText: cleaned,
      enhanced: false,
      syllables: [],
    };
  }
  const totalWeight = units.reduce((acc, u) => acc + u.weight, 0) || 1;
  const span = safeEnd - safeStart;
  let cursor = 0;
  const syllables: KaraokeSyllable[] = units.map((u, idx) => {
    const sMs = Math.round(safeStart + (cursor / totalWeight) * span);
    cursor += u.weight;
    const eMs =
      idx === units.length - 1
        ? safeEnd
        : Math.max(sMs + 30, Math.round(safeStart + (cursor / totalWeight) * span));
    return { text: u.text, startMs: sMs, endMs: eMs };
  });

  return {
    cueId,
    startMs: safeStart,
    endMs: safeEnd,
    plainText: cleaned,
    enhanced: false,
    syllables,
  };
}

/** Parses an entire LRC or Enhanced LRC document into cues + per-cue syllable karaoke timing map. */
export function parseEnhancedLrcDocument(rawLrc: string): {
  cues: BilingualSubtitleCue[];
  karaokeMap: Map<string, KaraokeLineTiming>;
} {
  const lines = rawLrc.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');
  const rawEntries: Array<{ startMs: number; text: string }> = [];
  const lineTagRe = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const stamps: number[] = [];
    let lastEnd = 0;
    let m: RegExpExecArray | null;
    lineTagRe.lastIndex = 0;
    while ((m = lineTagRe.exec(trimmed)) !== null) {
      stamps.push(parseInlineLrcTagMs(m[1], m[2], m[3]));
      lastEnd = m.index + m[0].length;
    }
    if (stamps.length === 0) continue;
    const body = trimmed.slice(lastEnd).trim();
    if (!body) continue;
    for (const st of stamps) {
      rawEntries.push({ startMs: st, text: body });
    }
  }

  rawEntries.sort((a, b) => a.startMs - b.startMs);
  const cues: BilingualSubtitleCue[] = [];
  const karaokeMap = new Map<string, KaraokeLineTiming>();

  for (let i = 0; i < rawEntries.length; i++) {
    const cur = rawEntries[i];
    const nextStart = i + 1 < rawEntries.length ? rawEntries[i + 1].startMs : cur.startMs + 4200;
    const endMs = Math.max(cur.startMs + 400, Math.min(cur.startMs + 10_000, nextStart));
    const cueId = `klrc_${cur.startMs}_${i}`;
    const timing = parseEnhancedLrcLine(cur.text, cur.startMs, endMs, cueId);
    karaokeMap.set(cueId, timing);
    cues.push({
      id: cueId,
      startMs: cur.startMs,
      endMs: timing.endMs,
      primaryText: timing.plainText,
      secondaryText: '',
      styleName: timing.enhanced ? 'Karaoke' : 'LRC',
      alignment: 2,
      speaker: '',
    });
  }

  return { cues, karaokeMap };
}

/** Computes progressive 0..1 karaoke sweep progress for a line and every syllable at `positionMs`. */
export function computeKaraokeSweepState(
  timing: KaraokeLineTiming,
  positionMs: number,
  offsetMs = 0
): KaraokeSweepState {
  const target = positionMs - offsetMs;
  const span = Math.max(1, timing.endMs - timing.startMs);
  const lineProgress = clamp01((target - timing.startMs) / span);
  const syllableProgress: number[] = [];
  let activeSyllableIndex = -1;

  for (let i = 0; i < timing.syllables.length; i++) {
    const syl = timing.syllables[i];
    const sSpan = Math.max(1, syl.endMs - syl.startMs);
    const p = clamp01((target - syl.startMs) / sSpan);
    syllableProgress.push(p);
    if (p > 0 && p < 1) {
      activeSyllableIndex = i;
    } else if (p >= 1) {
      activeSyllableIndex = i;
    }
  }

  return { lineProgress, syllableProgress, activeSyllableIndex };
}

/** Shifts all subtitle cues by `offsetMs` (clamped >= 0) so calibrated timing bakes into exports. */
export function applySubtitleOffsetToCues(
  cues: readonly BilingualSubtitleCue[],
  offsetMs: number
): BilingualSubtitleCue[] {
  if (!Number.isFinite(offsetMs) || offsetMs === 0) {
    return cues.map((c) => ({ ...c }));
  }
  const shift = Math.round(offsetMs);
  return cues.map((c) => {
    const startMs = Math.max(0, c.startMs + shift);
    const endMs = Math.max(startMs + 100, c.endMs + shift);
    return { ...c, startMs, endMs };
  });
}

const LYRICS_OFFSET_STORAGE_KEY = 'pinshot_lyrics_offsets_v1';

export function loadTrackLyricsOffsetMs(trackKey: string): number {
  const key = trackKey.trim();
  if (!key || typeof window === 'undefined' || !window.localStorage) return 0;
  try {
    const raw = window.localStorage.getItem(LYRICS_OFFSET_STORAGE_KEY);
    if (!raw) return 0;
    const map = JSON.parse(raw) as Record<string, number>;
    const val = map[key];
    return typeof val === 'number' && Number.isFinite(val)
      ? Math.max(-30_000, Math.min(30_000, Math.round(val)))
      : 0;
  } catch {
    return 0;
  }
}

export function saveTrackLyricsOffsetMs(trackKey: string, offsetMs: number): void {
  const key = trackKey.trim();
  if (!key || typeof window === 'undefined' || !window.localStorage) return;
  try {
    const raw = window.localStorage.getItem(LYRICS_OFFSET_STORAGE_KEY);
    const map: Record<string, number> = raw ? (JSON.parse(raw) as Record<string, number>) : {};
    const clamped = Math.max(-30_000, Math.min(30_000, Math.round(offsetMs)));
    if (clamped === 0) {
      delete map[key];
    } else {
      map[key] = clamped;
    }
    const keys = Object.keys(map);
    if (keys.length > 300) {
      for (const oldKey of keys.slice(0, keys.length - 300)) {
        delete map[oldKey];
      }
    }
    window.localStorage.setItem(LYRICS_OFFSET_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota errors
  }
}

/** Finds the active bitmap subtitle cue (PGS/VobSub) at `positionMs` respecting `offsetMs`. */
export function findActiveBitmapCueAtMs<T extends { startMs: number; endMs: number }>(
  cues: readonly T[],
  positionMs: number,
  offsetMs = 0
): T | null {
  const target = positionMs - offsetMs;
  if (cues.length === 0 || !Number.isFinite(target)) return null;
  let lo = 0;
  let hi = cues.length - 1;
  let rightmost = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid].startMs <= target) {
      rightmost = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  if (rightmost < 0) return null;
  for (let i = rightmost; i >= Math.max(0, rightmost - 16); i--) {
    const c = cues[i];
    if (target >= c.startMs && target <= c.endMs) {
      return c;
    }
  }
  return null;
}

export function applyEnhancePreset(
  current: VideoEnhanceParams,
  presetId: string
): VideoEnhanceParams {
  const found = VIDEO_ENHANCE_PRESETS.find((p) => p.id === presetId);
  if (!found) return current;
  return {
    ...current,
    ...found.params,
    presetId: found.id,
    enabled: found.id !== 'original',
  };
}

export function clampPlaybackSpeed(speed: number): number {
  if (!Number.isFinite(speed)) return 1.0;
  return Math.round(Math.min(MAX_PLAYBACK_SPEED, Math.max(MIN_PLAYBACK_SPEED, speed)) * 100) / 100;
}

export function stepPlaybackSpeed(current: number, delta: number): number {
  return clampPlaybackSpeed(current + delta);
}

/** Computes exact millisecond duration of one video frame (defaults to 24fps when unknown). */
export function computeFrameDurationMs(fps: number): number {
  const safeFps = Number.isFinite(fps) && fps >= 5 && fps <= 240 ? fps : 24;
  return 1000 / safeFps;
}

/** Computes next clamped millisecond position when stepping forward/backward by `frames`. */
export function stepFramePositionMs(
  currentMs: number,
  durationMs: number,
  fps: number,
  frames: number
): number {
  const stepMs = computeFrameDurationMs(fps) * frames;
  const maxMs = Math.max(0, Number.isFinite(durationMs) ? durationMs : 0);
  const next = (Number.isFinite(currentMs) ? currentMs : 0) + stepMs;
  return Math.max(0, Math.min(maxMs, Math.round(next)));
}

/** Formats timecode with exact frame index (`HH:MM:SS.mmm · F1234`). */
export function formatTimecodeWithFrames(ms: number, fps = 24): string {
  const safeMs = Math.max(0, Math.floor(Number.isFinite(ms) ? ms : 0));
  const totalSec = Math.floor(safeMs / 1000);
  const remMs = safeMs % 1000;
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  const frameNum = Math.floor((safeMs / 1000) * (fps > 0 ? fps : 24));
  const hh = h > 0 ? `${String(h).padStart(2, '0')}:` : '';
  return `${hh}${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}.${String(remMs).padStart(3, '0')} · F${frameNum}`;
}

export type GestureIntent = 'none' | 'seek' | 'volume' | 'brightness' | 'speed';

/**
 * Classifies pointer/touch drag gesture inside the player viewport:
 * - Horizontal drag -> precision seek (or fine speed when Shift is held)
 * - Left vertical drag -> brightness / shadow lift
 * - Right vertical drag -> volume boost (0% - 200%)
 */
export function classifyMediaGesture(
  dx: number,
  dy: number,
  startXRatio: number,
  shiftHeld = false
): GestureIntent {
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (Math.max(absX, absY) < 10) return 'none';
  if (absX >= absY * 1.15) {
    return shiftHeld ? 'speed' : 'seek';
  }
  return startXRatio < 0.5 ? 'brightness' : 'volume';
}

export interface SubtitleWordToken {
  text: string;
  clickable: boolean;
  normalizedWord: string;
}

/**
 * Splits a subtitle line into clickable study words and non-clickable whitespace/punctuation tokens
 * so users can tap any English/Latin word for instant offline dictionary lookup.
 */
export function tokenizeSubtitleSentence(sentence: string): SubtitleWordToken[] {
  if (!sentence) return [];
  const tokens: SubtitleWordToken[] = [];
  const re = /([A-Za-z][A-Za-z'-]*[A-Za-z]|[A-Za-z])|([^A-Za-z]+)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(sentence)) !== null) {
    if (m[1]) {
      tokens.push({
        text: m[1],
        clickable: true,
        normalizedWord: m[1].toLowerCase().replace(/^'+|'+$/g, ''),
      });
    } else if (m[2]) {
      tokens.push({
        text: m[2],
        clickable: false,
        normalizedWord: '',
      });
    }
  }
  return tokens;
}

/**
 * Finds the active subtitle cue at `positionMs` (supporting subtitle time offset and
 * overlapping ASS/SSA dialogue/sign intervals without dropping active cues).
 */
export function findActiveCueAtMs(
  cues: readonly BilingualSubtitleCue[],
  positionMs: number,
  offsetMs = 0
): BilingualSubtitleCue | null {
  const target = positionMs - offsetMs;
  if (cues.length === 0 || !Number.isFinite(target)) return null;
  // Binary search for the rightmost cue with `startMs <= target`
  let lo = 0;
  let hi = cues.length - 1;
  let rightmost = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid].startMs <= target) {
      rightmost = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  if (rightmost < 0) return null;
  // Scan backward across any overlapping cues (bounded lookback for O(log N) amortized speed)
  const lookbackFloor = Math.max(0, rightmost - 32);
  for (let i = rightmost; i >= lookbackFloor; i--) {
    const c = cues[i];
    if (target >= c.startMs && target <= c.endMs) {
      return c;
    }
  }
  return null;
}

/**
 * Merges streaming Whisper / synced-lyrics cues into existing cue array with overlap boundary
 * dedup AND in-place async translation patching (when a translation arrives for an already
 * emitted cue ID or timestamp).
 */
export function mergeWhisperChunkCuesClient(
  existing: readonly BilingualSubtitleCue[],
  incoming: readonly BilingualSubtitleCue[],
  chunkOffsetMs: number
): BilingualSubtitleCue[] {
  if (incoming.length === 0) return existing.slice();
  // Shallow-copy array (preserving object references of untouched cues for O(1) Svelte keyed diff)
  const out = existing.slice();
  const idIndex = new Map<string, number>();
  for (let i = 0; i < out.length; i++) {
    if (out[i].id) idIndex.set(out[i].id, i);
  }
  let needsSort = false;
  let maxStartMs = out.length > 0 ? out[out.length - 1].startMs : -1;

  for (const cue of incoming) {
    const text = cue.primaryText.trim();
    if (!text) continue;
    const secondary = cue.secondaryText.trim();
    const startMs = cue.startMs + chunkOffsetMs;
    const endMs = Math.max(startMs + 250, cue.endMs + chunkOffsetMs);

    // 1. O(1) exact ID match (streaming async translation patch or re-emitted cue)
    const byId = cue.id ? idIndex.get(cue.id) : undefined;
    if (byId !== undefined) {
      if (secondary && out[byId].secondaryText !== secondary) {
        out[byId] = { ...out[byId], secondaryText: secondary };
      }
      continue;
    }

    // 2. Overlap / near-timestamp text match (scan backward near startMs window)
    const lowerText = text.toLowerCase();
    let dupIdx = -1;
    for (let i = out.length - 1; i >= 0; i--) {
      const prev = out[i];
      if (Math.abs(prev.startMs - startMs) <= 1200) {
        if (prev.primaryText.trim().toLowerCase() === lowerText) {
          dupIdx = i;
          break;
        }
      } else if (!needsSort && prev.startMs < startMs - 1200) {
        break;
      }
    }
    if (dupIdx >= 0) {
      if (secondary && !out[dupIdx].secondaryText.trim()) {
        out[dupIdx] = { ...out[dupIdx], secondaryText: secondary };
      }
      continue;
    }

    const stableId =
      chunkOffsetMs === 0 && cue.id ? cue.id : `wh_${startMs}_${out.length + 1}`;
    if (startMs < maxStartMs) {
      needsSort = true;
    } else {
      maxStartMs = startMs;
    }
    const nextIdx = out.length;
    out.push({
      ...cue,
      id: stableId,
      startMs,
      endMs,
      primaryText: text,
      secondaryText: secondary,
    });
    idIndex.set(stableId, nextIdx);
  }
  if (needsSort) {
    out.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);
  }
  return out;
}

export interface AbLoopTickDecision {
  shouldSeekToStart: boolean;
  shouldShadowPause: boolean;
  shadowPauseMs: number;
  nextRepeatCount: number;
  completedMaxRepeats: boolean;
}

/** Evaluates whether playback reached the B boundary of an A-B intensive listening loop. */
export function evaluateAbLoopTick(
  positionMs: number,
  loop: AbLoopState
): AbLoopTickDecision {
  if (!loop.enabled || loop.startMs === null || loop.endMs === null || loop.endMs <= loop.startMs + 100) {
    return {
      shouldSeekToStart: false,
      shouldShadowPause: false,
      shadowPauseMs: 0,
      nextRepeatCount: loop.repeatCount,
      completedMaxRepeats: false,
    };
  }
  if (positionMs < loop.endMs) {
    return {
      shouldSeekToStart: false,
      shouldShadowPause: false,
      shadowPauseMs: 0,
      nextRepeatCount: loop.repeatCount,
      completedMaxRepeats: false,
    };
  }
  const nextCount = loop.repeatCount + 1;
  if (loop.maxRepeats > 0 && nextCount >= loop.maxRepeats) {
    return {
      shouldSeekToStart: false,
      shouldShadowPause: false,
      shadowPauseMs: 0,
      nextRepeatCount: nextCount,
      completedMaxRepeats: true,
    };
  }
  return {
    shouldSeekToStart: true,
    shouldShadowPause: loop.shadowPauseMs > 0,
    shadowPauseMs: loop.shadowPauseMs,
    nextRepeatCount: nextCount,
    completedMaxRepeats: false,
  };
}

/** Builds a CSS filter fallback string when WebGL2 is unavailable. */
export function buildCssEnhanceFilter(params: VideoEnhanceParams): string {
  if (!params.enabled) return 'none';
  const bright = Math.max(0.4, 1 + params.brightness + (params.gamma - 1) * 0.25);
  const contrast = Math.max(0.5, params.contrast + params.sharpen * 0.06);
  const sat = Math.max(0, params.saturation);
  const hue = Math.round(params.temperature * 16);
  return `brightness(${bright.toFixed(2)}) contrast(${contrast.toFixed(2)}) saturate(${sat.toFixed(2)}) hue-rotate(${hue}deg)`;
}

export function sanitizeCssFontFamily(raw: string): string {
  const clean = raw.replace(/["';\\{}()<>]/g, '').trim().slice(0, 64);
  return clean || 'ExternalSubFont';
}

const loadedExternalFontKeys = new Set<string>();

function isSafeLoopbackFontUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'http:' && parsed.hostname === '127.0.0.1';
  } catch {
    return false;
  }
}

/** Dynamically registers an external `.ttf/.otf/.woff2` font file into browser `document.fonts`. */
export async function loadExternalFontFace(familyName: string, fontUrl: string): Promise<boolean> {
  if (typeof window === 'undefined' || typeof FontFace === 'undefined' || !fontUrl) {
    return false;
  }
  if (!isSafeLoopbackFontUrl(fontUrl)) {
    return false;
  }
  try {
    const safeFamily = sanitizeCssFontFamily(familyName);
    const cacheKey = `${safeFamily}::${fontUrl}`;
    if (loadedExternalFontKeys.has(cacheKey)) {
      return true;
    }
    const face = new FontFace(safeFamily, `url("${encodeURI(fontUrl)}")`);
    const loaded = await face.load();
    document.fonts.add(loaded);
    loadedExternalFontKeys.add(cacheKey);
    return true;
  } catch {
    return false;
  }
}

// ============================================================================
// WebGL2 Real-Time GPU Video Enhancement Renderer (CAS Sharpen + Denoise + HDR)
// ============================================================================

const VERT_SRC = `#version 300 es
in vec2 a_pos;
out vec2 v_uv;
void main() {
  v_uv = a_pos * 0.5 + 0.5;
  v_uv.y = 1.0 - v_uv.y;
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

const FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_uv;
out vec4 outColor;

uniform sampler2D u_tex;
uniform vec2 u_texel;
uniform float u_sharpen;
uniform float u_denoise;
uniform float u_brightness;
uniform float u_contrast;
uniform float u_saturation;
uniform float u_gamma;
uniform float u_temperature;
uniform float u_hdr;
uniform float u_hdr_mode;
uniform float u_split_enabled;
uniform float u_split_ratio;

float luma(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Inverse SMPTE ST 2084 PQ EOTF -> linear luminance scaled to SDR reference white
vec3 pqEotf(vec3 pq) {
  const float m1 = 0.1593017578125;
  const float m2 = 78.84375;
  const float c1 = 0.8359375;
  const float c2 = 18.8515625;
  const float c3 = 18.6875;
  vec3 p = pow(max(pq, vec3(0.0)), vec3(1.0 / m2));
  vec3 num = max(p - vec3(c1), vec3(0.0));
  vec3 den = max(vec3(c2) - vec3(c3) * p, vec3(0.00001));
  return pow(num / den, vec3(1.0 / m1)) * (10000.0 / 203.0);
}

// Inverse ARIB STD-B67 / Rec.2100 HLG OETF
vec3 hlgInverseOetf(vec3 hlg) {
  const float a = 0.17883277;
  const float b = 0.28466892;
  const float c = 0.55991073;
  vec3 low = (hlg * hlg) / 3.0;
  vec3 high = (exp((hlg - vec3(c)) / a) + vec3(b)) / 12.0;
  return mix(low, high, step(vec3(0.5), hlg));
}

// ITU-R BT.2020 -> BT.709 linear gamut conversion matrix (column-major)
vec3 bt2020ToBt709(vec3 col) {
  const mat3 M = mat3(
    1.660491, -0.124550, -0.018151,
   -0.587641,  1.132900, -0.100579,
   -0.072848, -0.008349,  1.118729
  );
  return max(M * col, vec3(0.0));
}

// ACES Filmic tone mapping curve (Narkowicz fit)
vec3 acesFilmic(vec3 x) {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

// Hable Filmic tone mapping curve
vec3 hableCurve(vec3 x) {
  return ((x * (0.15 * x + 0.05) + 0.004) / (x * (0.15 * x + 0.50) + 0.06)) - 0.02 / 0.30;
}

vec3 linearToSrgb(vec3 lin) {
  vec3 c = clamp(lin, 0.0, 1.0);
  vec3 lo = c * 12.92;
  vec3 hi = 1.055 * pow(max(c, vec3(0.00001)), vec3(1.0 / 2.4)) - 0.055;
  return mix(lo, hi, step(vec3(0.0031308), c));
}

void main() {
  vec3 c = texture(u_tex, v_uv).rgb;

  // Left half displays original untouched video when Split Compare is active
  if (u_split_enabled > 0.5 && v_uv.x < u_split_ratio) {
    outColor = vec4(c, 1.0);
    return;
  }

  vec3 n = texture(u_tex, v_uv + vec2(0.0, -u_texel.y)).rgb;
  vec3 s = texture(u_tex, v_uv + vec2(0.0,  u_texel.y)).rgb;
  vec3 w = texture(u_tex, v_uv + vec2(-u_texel.x, 0.0)).rgb;
  vec3 e = texture(u_tex, v_uv + vec2( u_texel.x, 0.0)).rgb;

  // 1. Lightweight edge-preserving bilateral-inspired denoise
  if (u_denoise > 0.005) {
    float lc = luma(c);
    float wn = exp(-abs(luma(n) - lc) * 18.0);
    float ws = exp(-abs(luma(s) - lc) * 18.0);
    float ww = exp(-abs(luma(w) - lc) * 18.0);
    float we = exp(-abs(luma(e) - lc) * 18.0);
    vec3 avg = (c * 2.0 + n * wn + s * ws + w * ww + e * we) / (2.0 + wn + ws + ww + we);
    c = mix(c, avg, clamp(u_denoise * 0.7, 0.0, 0.75));
  }

  // 2. Contrast-Adaptive Sharpening (CAS-inspired 5-tap kernel)
  if (u_sharpen > 0.005) {
    vec3 mn = min(c, min(min(n, s), min(w, e)));
    vec3 mx = max(c, max(max(n, s), max(w, e)));
    vec3 amp = clamp(min(mn, 1.0 - mx) / max(mx, vec3(0.001)), 0.0, 1.0);
    float weight = -0.14 * u_sharpen;
    vec3 blurred = (n + s + w + e) * 0.25;
    vec3 detail = c - blurred;
    c = clamp(c + detail * (u_sharpen * 0.85) * (0.45 + 0.55 * amp) + (blurred - c) * weight * 0.2, 0.0, 1.0);
  }

  // 3. HDR10 (PQ + BT.2020->BT.709 + ACES Filmic) & HLG (OETF^-1 + BT.2020->BT.709 + Hable Filmic)
  if (u_hdr_mode > 1.5) {
    vec3 lin = hlgInverseOetf(c);
    float ys = max(0.00001, dot(lin, vec3(0.2627, 0.6780, 0.0593)));
    float ootf = pow(ys, 0.2) * 3.2;
    vec3 rgb709 = bt2020ToBt709(lin * ootf);
    vec3 whiteScale = vec3(1.0) / hableCurve(vec3(11.2));
    c = linearToSrgb(clamp(hableCurve(rgb709 * 1.35) * whiteScale, 0.0, 1.0));
  } else if (u_hdr_mode > 0.5 || u_hdr > 0.5) {
    vec3 lin = pqEotf(c);
    vec3 rgb709 = bt2020ToBt709(lin);
    c = linearToSrgb(acesFilmic(rgb709 * 0.65));
  }
  if (abs(u_gamma - 1.0) > 0.005) {
    c = pow(max(c, vec3(0.0001)), vec3(1.0 / max(u_gamma, 0.25)));
  }

  // 4. Brightness, contrast, saturation & warm/cool color temperature
  c = (c - 0.5) * u_contrast + 0.5 + u_brightness;
  float g = luma(c);
  c = mix(vec3(g), c, u_saturation);
  c.r += u_temperature * 0.08;
  c.b -= u_temperature * 0.08;

  // Crisp vertical divider line in split compare mode
  if (u_split_enabled > 0.5 && abs(v_uv.x - u_split_ratio) < 0.002) {
    c = vec3(0.35, 0.82, 1.0);
  }

  outColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}`;

export class WebGlVideoEnhancer {
  private gl: WebGL2RenderingContext | null = null;
  private program: WebGLProgram | null = null;
  private texture: WebGLTexture | null = null;
  private buffer: WebGLBuffer | null = null;
  private uniforms: Record<string, WebGLUniformLocation | null> = {};
  private lastVideoTime = -1;
  private lastParamsSig = '';
  private lastVideoW = 0;
  private lastVideoH = 0;

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.init();
  }

  public isReady(): boolean {
    return this.gl !== null && this.program !== null && this.texture !== null;
  }

  private init(): void {
    const gl = this.canvas.getContext('webgl2', {
      alpha: false,
      antialias: false,
      desynchronized: true,
      powerPreference: 'high-performance',
    });
    if (!gl) return;

    const compile = (type: number, src: string): WebGLShader | null => {
      const sh = gl.createShader(type);
      if (!sh) return null;
      gl.shaderSource(sh, src);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
        gl.deleteShader(sh);
        return null;
      }
      return sh;
    };

    const vs = compile(gl.VERTEX_SHADER, VERT_SRC);
    const fs = compile(gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) {
      if (vs) gl.deleteShader(vs);
      if (fs) gl.deleteShader(fs);
      return;
    }

    const prog = gl.createProgram();
    if (!prog) {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      return;
    }
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    // Shaders are no longer needed once linked into the program
    gl.detachShader(prog, vs);
    gl.detachShader(prog, fs);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      gl.deleteProgram(prog);
      return;
    }

    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]),
      gl.STATIC_DRAW
    );
    const posLoc = gl.getAttribLocation(prog, 'a_pos');
    gl.enableVertexAttribArray(posLoc);
    gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);

    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);

    this.gl = gl;
    this.program = prog;
    this.texture = tex;
    this.buffer = buf;
    for (const name of [
      'u_tex',
      'u_texel',
      'u_sharpen',
      'u_denoise',
      'u_brightness',
      'u_contrast',
      'u_saturation',
      'u_gamma',
      'u_temperature',
      'u_hdr',
      'u_hdr_mode',
      'u_split_enabled',
      'u_split_ratio',
    ]) {
      this.uniforms[name] = gl.getUniformLocation(prog, name);
    }
  }

  public renderFrame(video: HTMLVideoElement, params: VideoEnhanceParams, force = false): boolean {
    if (!this.gl || !this.program || !this.texture) return false;
    if (video.readyState < 2 || video.videoWidth <= 0 || video.videoHeight <= 0) return false;

    const effectiveHdrMode = resolveEffectiveHdrMode(params);
    const hdrModeNum = hdrModeToUniformValue(effectiveHdrMode);
    const paramsSig = `${params.enabled ? 1 : 0}|${params.sharpen}|${params.denoise}|${params.brightness}|${params.contrast}|${params.saturation}|${params.gamma}|${params.temperature}|${hdrModeNum}|${params.splitCompare ? 1 : 0}|${params.splitRatio}`;
    // Skip redundant 60fps GPU texture uploads when video frame timestamp & shader uniforms are unchanged
    if (
      !force &&
      video.currentTime === this.lastVideoTime &&
      paramsSig === this.lastParamsSig &&
      video.videoWidth === this.lastVideoW &&
      video.videoHeight === this.lastVideoH
    ) {
      return true;
    }
    this.lastVideoTime = video.currentTime;
    this.lastParamsSig = paramsSig;
    this.lastVideoW = video.videoWidth;
    this.lastVideoH = video.videoHeight;

    const gl = this.gl;
    if (this.canvas.width !== video.videoWidth || this.canvas.height !== video.videoHeight) {
      this.canvas.width = video.videoWidth;
      this.canvas.height = video.videoHeight;
      gl.viewport(0, 0, video.videoWidth, video.videoHeight);
    }

    gl.useProgram(this.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    try {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, video);
    } catch {
      return false;
    }

    gl.uniform1i(this.uniforms.u_tex, 0);
    gl.uniform2f(this.uniforms.u_texel, 1 / video.videoWidth, 1 / video.videoHeight);
    gl.uniform1f(this.uniforms.u_sharpen, params.enabled ? params.sharpen : 0);
    gl.uniform1f(this.uniforms.u_denoise, params.enabled ? params.denoise : 0);
    gl.uniform1f(this.uniforms.u_brightness, params.enabled ? params.brightness : 0);
    gl.uniform1f(this.uniforms.u_contrast, params.enabled ? params.contrast : 1);
    gl.uniform1f(this.uniforms.u_saturation, params.enabled ? params.saturation : 1);
    gl.uniform1f(this.uniforms.u_gamma, params.enabled ? params.gamma : 1);
    gl.uniform1f(this.uniforms.u_temperature, params.enabled ? params.temperature : 0);
    gl.uniform1f(this.uniforms.u_hdr, params.enabled && hdrModeNum > 0 ? 1 : 0);
    gl.uniform1f(this.uniforms.u_hdr_mode, params.enabled ? hdrModeNum : 0);
    gl.uniform1f(this.uniforms.u_split_enabled, params.enabled && params.splitCompare ? 1 : 0);
    gl.uniform1f(this.uniforms.u_split_ratio, params.splitRatio);

    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    return true;
  }

  public dispose(): void {
    if (this.gl) {
      if (this.texture) this.gl.deleteTexture(this.texture);
      if (this.buffer) this.gl.deleteBuffer(this.buffer);
      if (this.program) this.gl.deleteProgram(this.program);
      this.gl.getExtension('WEBGL_lose_context')?.loseContext();
    }
    this.gl = null;
    this.program = null;
    this.texture = null;
    this.buffer = null;
  }
}
