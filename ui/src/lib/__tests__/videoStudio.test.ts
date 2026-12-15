import { describe, expect, it } from 'vitest';
import {
  STUDIO_BACKGROUND_PRESETS,
  StudioTimelineMapper,
  computeStudioCanvasLayout,
  evaluateCameraAtMs,
  evaluateCursorAtMs,
  formatMsPrecise,
  splitClipSegmentsAtMs,
} from '../videoStudio';
import type { StudioBackgroundConfig, VideoStudioProject } from '../types';

function makeProject(): VideoStudioProject {
  return {
    version: 1,
    videoPath: '/tmp/demo.mp4',
    sourceWidth: 1920,
    sourceHeight: 1080,
    durationMs: 10_000,
    background: {
      kind: 'gradient',
      presetId: 'ocean_dusk',
      colorStart: '#1E3A8A',
      colorEnd: '#0EA5E9',
      angleDeg: 135,
      paddingPx: 56,
      cornerRadiusPx: 18,
      shadowStrength: 0.45,
      aspectRatio: 'auto',
      showWindowChrome: false,
    },
    cursor: {
      enabled: true,
      scale: 1.4,
      style: 'arrow',
      smoothing: 0.5,
      clickRipple: true,
      rippleColor: '#38BDF8',
      hideWhenIdle: false,
    },
    segments: [
      { id: 's1', startMs: 0, endMs: 3000, speed: 1, muted: false, deleted: false },
      { id: 's2', startMs: 3000, endMs: 5000, speed: 1, muted: false, deleted: true },
      { id: 's3', startMs: 5000, endMs: 9000, speed: 2, muted: true, deleted: false },
    ],
    zoomSegments: [
      {
        id: 'z1',
        startMs: 1000,
        endMs: 3000,
        scale: 2.0,
        focusX: 0.75,
        focusY: 0.25,
        autoFollow: false,
        easingMs: 400,
      },
    ],
    annotations: [],
    captions: {
      enabled: true,
      style: 'pill',
      fontSizePx: 28,
      textColor: '#FFFFFF',
      bgColor: '#0F172A',
      positionY: 0.88,
      cues: [],
    },
    audio: {
      muted: false,
      gain: 1,
      voiceEq: 'clear_voice',
      normalize: true,
    },
    markers: [],
    telemetry: {
      version: 1,
      videoWidth: 1920,
      videoHeight: 1080,
      durationMs: 10_000,
      fps: 30,
      cursorSamples: [
        { tMs: 0, x: 0.2, y: 0.2, pressed: false },
        { tMs: 1500, x: 0.6, y: 0.5, pressed: true },
        { tMs: 3000, x: 0.8, y: 0.7, pressed: false },
      ],
      clicks: [{ tMs: 1500, x: 0.6, y: 0.5, button: 'left' }],
      markers: [],
    },
  };
}

describe('videoStudio core engine parity', () => {
  it('provides 12 curated Studio background presets with unique ids', () => {
    expect(STUDIO_BACKGROUND_PRESETS.length).toBe(12);
    const ids = new Set(STUDIO_BACKGROUND_PRESETS.map((p) => p.id));
    expect(ids.size).toBe(12);
  });

  it('maps multi-segment cuts and speeds identically to Rust TimelineMapper', () => {
    const project = makeProject();
    const mapper = new StudioTimelineMapper(project.segments, project.durationMs);
    expect(mapper.totalOutputMs).toBe(5000);
    expect(mapper.sourceToOutput(4000)).toBeNull();
    expect(mapper.sourceToOutput(7000)).toEqual({ outMs: 4000, speed: 2, muted: true });
    expect(mapper.outputToSource(4000)).toEqual({ srcMs: 7000, speed: 2, muted: true });
    expect(mapper.nextActiveSourceMs(3500)).toEqual({ srcMs: 5000, speed: 2, muted: true });
  });

  it('splits clip segments cleanly and enforces minimum segment span', () => {
    const base = [{ id: 'seg_1', startMs: 0, endMs: 4000, speed: 1, muted: false, deleted: false }];
    const split = splitClipSegmentsAtMs(base, 1500);
    expect(split).toHaveLength(2);
    expect(split[0].endMs).toBe(1500);
    expect(split[1].startMs).toBe(1500);
    // Too close to edge -> no split
    expect(splitClipSegmentsAtMs(base, 100)).toHaveLength(1);
  });

  it('evaluates smooth camera zoom & cursor ripple phase accurately', () => {
    const project = makeProject();
    expect(evaluateCameraAtMs(project, 500).zoom).toBe(1);
    const midCam = evaluateCameraAtMs(project, 2000);
    expect(midCam.zoom).toBeCloseTo(2.0, 2);
    expect(midCam.centerX).toBeCloseTo(0.75, 2);
    expect(midCam.centerY).toBeCloseTo(0.25, 2);

    const curAtClick = evaluateCursorAtMs(project, 1650);
    expect(curAtClick).not.toBeNull();
    expect(curAtClick?.visible).toBe(true);
    expect(curAtClick?.rippleProgress).not.toBeNull();
    expect((curAtClick?.rippleProgress ?? 0) > 0 && (curAtClick?.rippleProgress ?? 1) < 1).toBe(
      true
    );
  });

  it('computes even-dimensioned H.264-compatible canvas layouts for all aspect ratios', () => {
    const bg: StudioBackgroundConfig = makeProject().background;
    for (const ratio of ['auto', '16_9', '9_16', '4_3', '1_1', '4_5'] as const) {
      const layout = computeStudioCanvasLayout(1920, 1080, { ...bg, aspectRatio: ratio }, '1080p');
      expect(layout.canvasWidth % 2).toBe(0);
      expect(layout.canvasHeight % 2).toBe(0);
      expect(layout.videoWidth).toBeGreaterThanOrEqual(16);
      expect(layout.videoHeight).toBeGreaterThanOrEqual(16);
    }
    expect(formatMsPrecise(65400)).toBe('01:05.4');
  });
});
