import { afterEach, describe, expect, it, vi } from 'vitest';
import { playShutterClick, resetShutterAudioContextForTests } from '../shutterSound';

describe('shutterSound', () => {
  afterEach(() => {
    resetShutterAudioContextForTests();
    vi.unstubAllGlobals();
  });

  it('gracefully returns false when disabled or when Web Audio API is unavailable', () => {
    expect(playShutterClick(false)).toBe(false);
    vi.stubGlobal('AudioContext', undefined);
    vi.stubGlobal('webkitAudioContext', undefined);
    expect(playShutterClick(true)).toBe(false);
  });

  it('synthesizes two-stage shutter click via Web Audio API when AudioContext is available', () => {
    const startNoise = vi.fn();
    const startOsc = vi.fn();
    const stopOsc = vi.fn();
    const makeParam = () => ({
      setValueAtTime: vi.fn(),
      exponentialRampToValueAtTime: vi.fn(),
    });

    class MockAudioContext {
      currentTime = 1.0;
      sampleRate = 44100;
      state = 'running';
      destination = {} as AudioNode;
      createBuffer(_c: number, len: number) {
        const data = new Float32Array(len);
        return { getChannelData: () => data } as unknown as AudioBuffer;
      }
      createBufferSource() {
        return {
          buffer: null,
          connect: vi.fn(),
          start: startNoise,
        } as unknown as AudioBufferSourceNode;
      }
      createBiquadFilter() {
        return {
          type: 'bandpass',
          frequency: makeParam(),
          Q: makeParam(),
          connect: vi.fn(),
        } as unknown as BiquadFilterNode;
      }
      createGain() {
        return {
          gain: makeParam(),
          connect: vi.fn(),
        } as unknown as GainNode;
      }
      createOscillator() {
        return {
          type: 'triangle',
          frequency: makeParam(),
          connect: vi.fn(),
          start: startOsc,
          stop: stopOsc,
        } as unknown as OscillatorNode;
      }
    }

    vi.stubGlobal('AudioContext', MockAudioContext);
    expect(playShutterClick(true)).toBe(true);
    expect(startNoise).toHaveBeenCalledTimes(1);
    expect(startOsc).toHaveBeenCalledTimes(1);
    expect(stopOsc).toHaveBeenCalledTimes(1);
  });

  it('catches AudioContext constructor failures cleanly without throwing', () => {
    class FailingAudioContext {
      constructor() {
        throw new Error('audio device restricted');
      }
    }
    vi.stubGlobal('AudioContext', FailingAudioContext);
    expect(() => playShutterClick(true)).not.toThrow();
    expect(playShutterClick(true)).toBe(false);
  });
});
