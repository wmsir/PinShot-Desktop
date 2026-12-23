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
    },
  },
  {
    id: 'cinema_hdr',
    label: '影院 HDR 映射',
    desc: 'Reinhard HDR→SDR 软映射 + 温润胶片对比与自然锐化',
    params: {
      sharpen: 0.45,
      denoise: 0.1,
      brightness: 0.02,
      contrast: 1.1,
      saturation: 1.18,
      gamma: 1.08,
      temperature: 0.06,
      hdrToneMap: true,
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
    },
  },
  {
    id: 'night_boost',
    label: '暗部提亮夜视',
    desc: '柔和提亮暗场细节而不炸高光，专治权游/暗黑剧看不清',
    params: {
      sharpen: 0.35,
      denoise: 0.25,
      brightness: 0.08,
      contrast: 1.04,
      saturation: 1.08,
      gamma: 1.38,
      temperature: 0.04,
      hdrToneMap: true,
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
    splitCompare: false,
    splitRatio: 0.5,
  };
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
uniform float u_split_enabled;
uniform float u_split_ratio;

float luma(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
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

  // 3. Soft HDR->SDR Reinhard tone mapping + dark scene gamma lift
  if (u_hdr > 0.5) {
    vec3 lin = pow(max(c, vec3(0.0)), vec3(1.15));
    c = (lin * 1.32) / (vec3(1.0) + lin * 0.35);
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
      'u_split_enabled',
      'u_split_ratio',
    ]) {
      this.uniforms[name] = gl.getUniformLocation(prog, name);
    }
  }

  public renderFrame(video: HTMLVideoElement, params: VideoEnhanceParams, force = false): boolean {
    if (!this.gl || !this.program || !this.texture) return false;
    if (video.readyState < 2 || video.videoWidth <= 0 || video.videoHeight <= 0) return false;

    const paramsSig = `${params.enabled ? 1 : 0}|${params.sharpen}|${params.denoise}|${params.brightness}|${params.contrast}|${params.saturation}|${params.gamma}|${params.temperature}|${params.hdrToneMap ? 1 : 0}|${params.splitCompare ? 1 : 0}|${params.splitRatio}`;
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
    gl.uniform1f(this.uniforms.u_hdr, params.enabled && params.hdrToneMap ? 1 : 0);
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
