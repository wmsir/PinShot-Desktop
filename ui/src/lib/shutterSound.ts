/**
 * 瞬贴 PinShot — Zero-Asset Web Audio API Mechanical Shutter Sound Synthesizer
 *
 * Generates a subtle, crisp two-stage mechanical camera shutter click purely via
 * Web Audio API oscillators & short filtered noise burst (0 KB binary assets).
 * Strictly guarded with try/catch so headless browsers, Node/Vitest, or muted
 * OS audio sessions never throw.
 */

interface MinimalAudioContext {
  currentTime: number;
  sampleRate: number;
  destination: AudioNode;
  state?: string;
  resume?: () => Promise<void>;
  createBuffer: (channels: number, length: number, sampleRate: number) => AudioBuffer;
  createBufferSource: () => AudioBufferSourceNode;
  createBiquadFilter: () => BiquadFilterNode;
  createGain: () => GainNode;
  createOscillator: () => OscillatorNode;
}

let cachedContext: MinimalAudioContext | null = null;

function resolveAudioContext(): MinimalAudioContext | null {
  if (typeof globalThis === 'undefined') {
    return null;
  }
  if (cachedContext) {
    return cachedContext;
  }
  const win = globalThis as unknown as {
    AudioContext?: new () => MinimalAudioContext;
    webkitAudioContext?: new () => MinimalAudioContext;
  };
  const Ctor = win.AudioContext ?? win.webkitAudioContext;
  if (typeof Ctor !== 'function') {
    return null;
  }
  try {
    cachedContext = new Ctor();
    return cachedContext;
  } catch {
    return null;
  }
}

export function resetShutterAudioContextForTests(): void {
  cachedContext = null;
}

/**
 * Plays a short crisp mechanical shutter click when `enabled` is true.
 * Returns `true` if synthesis was scheduled, `false` if disabled or unavailable.
 */
export function playShutterClick(enabled: boolean = true): boolean {
  if (!enabled) {
    return false;
  }
  try {
    const ctx = resolveAudioContext();
    if (!ctx) {
      return false;
    }
    if (ctx.state === 'suspended' && typeof ctx.resume === 'function') {
      void ctx.resume().catch(() => {});
    }

    const now = ctx.currentTime;

    // Stage 1: Crisp mechanical leaf click (short high-Q bandpass noise burst)
    const sampleRate = Math.max(8000, ctx.sampleRate || 44100);
    const frameCount = Math.max(64, Math.floor(sampleRate * 0.032));
    const noiseBuffer = ctx.createBuffer(1, frameCount, sampleRate);
    const channel = noiseBuffer.getChannelData(0);
    for (let i = 0; i < frameCount; i++) {
      const env = Math.exp(-i / (frameCount * 0.22));
      channel[i] = (Math.random() * 2 - 1) * env;
    }

    const noise = ctx.createBufferSource();
    noise.buffer = noiseBuffer;

    const filter = ctx.createBiquadFilter();
    filter.type = 'bandpass';
    filter.frequency.setValueAtTime(2400, now);
    filter.Q.setValueAtTime(1.8, now);

    const noiseGain = ctx.createGain();
    noiseGain.gain.setValueAtTime(0.18, now);
    noiseGain.gain.exponentialRampToValueAtTime(0.001, now + 0.032);

    noise.connect(filter);
    filter.connect(noiseGain);
    noiseGain.connect(ctx.destination);
    noise.start(now);

    // Stage 2: Subtle tactile shutter settle tick (+18ms)
    const osc = ctx.createOscillator();
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(1150, now + 0.016);
    osc.frequency.exponentialRampToValueAtTime(260, now + 0.044);

    const oscGain = ctx.createGain();
    oscGain.gain.setValueAtTime(0.0001, now);
    oscGain.gain.setValueAtTime(0.09, now + 0.016);
    oscGain.gain.exponentialRampToValueAtTime(0.001, now + 0.045);

    osc.connect(oscGain);
    oscGain.connect(ctx.destination);
    osc.start(now + 0.015);
    osc.stop(now + 0.048);

    return true;
  } catch {
    return false;
  }
}
