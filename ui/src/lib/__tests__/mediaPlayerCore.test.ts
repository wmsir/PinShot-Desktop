import { describe, expect, it } from 'vitest';
import {
  VIDEO_ENHANCE_PRESETS,
  applyEnhancePreset,
  buildCssEnhanceFilter,
  clampPlaybackSpeed,
  classifyMediaGesture,
  computeFrameDurationMs,
  createDefaultEnhanceParams,
  evaluateAbLoopTick,
  findActiveCueAtMs,
  formatTimecodeWithFrames,
  mergeWhisperChunkCuesClient,
  stepFramePositionMs,
  stepPlaybackSpeed,
  tokenizeSubtitleSentence,
} from '../mediaPlayerCore';
import {
  ALL_FONT_FILE_EXTENSIONS,
  ALL_PLAYABLE_MEDIA_EXTENSIONS,
  ALL_SUBTITLE_FILE_EXTENSIONS,
  FEATURE_TIER_MATRIX,
} from '../types';

describe('mediaPlayerCore (v1.12.0 universal playback, AI subtitles, A-B study, geek gestures & GPU enhance)', () => {
  it('registers comprehensive video, audio, subtitle, and external font extensions', () => {
    for (const ext of ['mp4', 'mkv', 'rmvb', 'avi', 'flv', 'm2ts', 'flac', 'ape', 'dsf', 'wma', 'dts', 'opus']) {
      expect(ALL_PLAYABLE_MEDIA_EXTENSIONS).toContain(ext);
    }
    for (const ext of ['srt', 'vtt', 'ass', 'ssa', 'lrc']) {
      expect(ALL_SUBTITLE_FILE_EXTENSIONS).toContain(ext);
    }
    for (const ext of ['ttf', 'otf', 'woff2']) {
      expect(ALL_FONT_FILE_EXTENSIONS).toContain(ext);
    }
    const freePlay = FEATURE_TIER_MATRIX.find((f) => f.featureId === 'universal_media_playback');
    expect(freePlay?.isFree).toBe(true);
  });

  it('clamps continuous playback speed 0.1x-16x and steps exact video frames', () => {
    expect(clampPlaybackSpeed(0.01)).toBe(0.1);
    expect(clampPlaybackSpeed(25)).toBe(16);
    expect(stepPlaybackSpeed(1.0, 0.1)).toBe(1.1);
    expect(stepPlaybackSpeed(1.0, -0.1)).toBe(0.9);

    expect(Math.round(computeFrameDurationMs(25))).toBe(40);
    expect(stepFramePositionMs(1000, 10000, 25, 1)).toBe(1040);
    expect(stepFramePositionMs(1000, 10000, 25, -1)).toBe(960);
    expect(stepFramePositionMs(10, 10000, 25, -5)).toBe(0);
    expect(formatTimecodeWithFrames(65500, 24)).toContain('01:05.500 · F1572');
  });

  it('classifies left/right vertical and horizontal geek player gestures accurately', () => {
    expect(classifyMediaGesture(4, 3, 0.5)).toBe('none');
    expect(classifyMediaGesture(40, 5, 0.5, false)).toBe('seek');
    expect(classifyMediaGesture(40, 5, 0.5, true)).toBe('speed');
    expect(classifyMediaGesture(4, -35, 0.25)).toBe('brightness');
    expect(classifyMediaGesture(4, -35, 0.75)).toBe('volume');
  });

  it('tokenizes bilingual subtitle sentences into clickable study words and matches active cue with offset', () => {
    const tokens = tokenizeSubtitleSentence("We're synchronizing high-fidelity subtitles!");
    const words = tokens.filter((t) => t.clickable).map((t) => t.normalizedWord);
    expect(words).toEqual(["we're", 'synchronizing', 'high-fidelity', 'subtitles']);

    const cues = [
      { id: '1', startMs: 1000, endMs: 3000, primaryText: 'First line', secondaryText: '第一句', styleName: 'Default', alignment: 2, speaker: '' },
      { id: '2', startMs: 4000, endMs: 6500, primaryText: 'Second line', secondaryText: '第二句', styleName: 'Default', alignment: 2, speaker: '' },
    ];
    expect(findActiveCueAtMs(cues, 2000)?.id).toBe('1');
    expect(findActiveCueAtMs(cues, 3500)).toBeNull();
    expect(findActiveCueAtMs(cues, 4500, 500)?.id).toBe('2');
  });

  it('merges streaming Whisper chunks with overlap deduplication and drives A-B shadowing loop', () => {
    const base = [
      { id: 'a', startMs: 500, endMs: 2500, primaryText: 'Hello world', secondaryText: '你好世界', styleName: 'Whisper', alignment: 2, speaker: '' },
    ];
    const incoming = [
      { id: 'dup', startMs: 0, endMs: 1500, primaryText: 'hello world', secondaryText: '', styleName: 'Whisper', alignment: 2, speaker: '' },
      { id: 'b', startMs: 2000, endMs: 4500, primaryText: 'Next sentence', secondaryText: '下一句', styleName: 'Whisper', alignment: 2, speaker: '' },
    ];
    const merged = mergeWhisperChunkCuesClient(base, incoming, 1000);
    expect(merged).toHaveLength(2);
    expect(merged[1].startMs).toBe(3000);

    // Async real-time translation patch updates secondaryText in place without creating duplicates
    const patched = mergeWhisperChunkCuesClient(
      [
        { id: 'lrc_1200_0', startMs: 1200, endMs: 4200, primaryText: 'Catch my breath', secondaryText: '', styleName: 'LRC', alignment: 2, speaker: '' },
      ],
      [
        { id: 'lrc_1200_0', startMs: 1200, endMs: 4200, primaryText: 'Catch my breath', secondaryText: '屏住呼吸', styleName: 'LRC', alignment: 2, speaker: '' },
      ],
      0
    );
    expect(patched).toHaveLength(1);
    expect(patched[0].secondaryText).toBe('屏住呼吸');

    const loop = {
      enabled: true,
      startMs: 5000,
      endMs: 9000,
      shadowPauseMs: 1500,
      studySpeed: 0.75,
      repeatCount: 0,
      maxRepeats: 3,
    };
    expect(evaluateAbLoopTick(7500, loop).shouldSeekToStart).toBe(false);
    const hit = evaluateAbLoopTick(9050, loop);
    expect(hit.shouldSeekToStart).toBe(true);
    expect(hit.shouldShadowPause).toBe(true);
    expect(hit.nextRepeatCount).toBe(1);

    const done = evaluateAbLoopTick(9050, { ...loop, repeatCount: 2 });
    expect(done.completedMaxRepeats).toBe(true);
    expect(done.shouldSeekToStart).toBe(false);
  });

  it('applies GPU enhancement presets and builds CSS fallback filter cleanly', () => {
    expect(VIDEO_ENHANCE_PRESETS.length).toBeGreaterThanOrEqual(5);
    const def = createDefaultEnhanceParams();
    expect(def.enabled).toBe(false);
    expect(buildCssEnhanceFilter(def)).toBe('none');

    const crisp = applyEnhancePreset(def, 'lecture_crisp');
    expect(crisp.enabled).toBe(true);
    expect(crisp.sharpen).toBeGreaterThan(0.8);
    expect(buildCssEnhanceFilter(crisp)).toContain('contrast(');
  });
});
