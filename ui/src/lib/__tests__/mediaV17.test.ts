import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { encodeBytesToBase64 } from '../apiMediaV17';
import {
  VIDEO_ENHANCE_PRESETS,
  applySubtitleOffsetToCues,
  computeKaraokeSweepState,
  computeVocalModeMixGains,
  createDefaultEnhanceParams,
  evaluateHdr10AcesPixel,
  evaluateHlgFilmicPixel,
  findActiveBitmapCueAtMs,
  hdrModeToUniformValue,
  loadTrackLyricsOffsetMs,
  parseEnhancedLrcDocument,
  parseEnhancedLrcLine,
  resolveEffectiveHdrMode,
  saveTrackLyricsOffsetMs,
} from '../mediaPlayerCore';

describe('PinShot v1.17.0 Media Karaoke, Audio Tags, PGS/VobSub & HDR10/HLG (Items 20-22)', () => {
  it('computes real-time vocal mode mix gains for normal, K-song cancel, and vocal boost', () => {
    expect(computeVocalModeMixGains('normal')).toEqual({ dry: 1, karaoke: 0, vocal: 0 });
    expect(computeVocalModeMixGains('karaoke_cancel')).toEqual({ dry: 0, karaoke: 1, vocal: 0 });
    expect(computeVocalModeMixGains('vocal_boost')).toEqual({ dry: 0, karaoke: 0, vocal: 1 });
  });

  it('parses Enhanced LRC syllable timestamps and computes progressive karaoke sweep state', () => {
    const raw = '<00:12.00>夜<00:12.50>色<00:13.00>温<00:13.50>柔';
    const timing = parseEnhancedLrcLine(raw, 12000, 14000, 'k1');
    expect(timing.enhanced).toBe(true);
    expect(timing.plainText).toBe('夜色温柔');
    expect(timing.syllables).toHaveLength(4);
    expect(timing.syllables[0]).toEqual({ text: '夜', startMs: 12000, endMs: 12500 });
    expect(timing.syllables[3]).toEqual({ text: '柔', startMs: 13500, endMs: 14000 });

    const mid = computeKaraokeSweepState(timing, 12750, 0);
    expect(mid.syllableProgress[0]).toBe(1);
    expect(mid.syllableProgress[1]).toBeCloseTo(0.5, 2);
    expect(mid.syllableProgress[2]).toBe(0);
    expect(mid.activeSyllableIndex).toBe(1);

    // Positive +500ms offset delays lyrics by 500ms -> at 12750ms effective target is 12250ms
    const shifted = computeKaraokeSweepState(timing, 12750, 500);
    expect(shifted.syllableProgress[0]).toBeCloseTo(0.5, 2);
    expect(shifted.syllableProgress[1]).toBe(0);
  });

  it('interpolates regular LRC/SRT lines with punctuation and character weights', () => {
    const timing = parseEnhancedLrcLine('Hello, 世界！', 1000, 3000, 'reg1');
    expect(timing.enhanced).toBe(false);
    expect(timing.plainText).toBe('Hello, 世界！');
    expect(timing.syllables.length).toBeGreaterThanOrEqual(5);
    expect(timing.syllables[0].startMs).toBe(1000);
    expect(timing.syllables[timing.syllables.length - 1].endMs).toBe(3000);

    const doc = parseEnhancedLrcDocument(
      '[00:01.00]<00:01.00>星<00:01.40>光\n[00:03.20]落满人间'
    );
    expect(doc.cues).toHaveLength(2);
    expect(doc.cues[0].primaryText).toBe('星光');
    expect(doc.karaokeMap.get(doc.cues[0].id)?.enhanced).toBe(true);
    expect(doc.karaokeMap.get(doc.cues[1].id)?.enhanced).toBe(false);
  });

  it('bakes calibrated lyrics offsets into exported cues and clamps negative timestamps safely', () => {
    const base = [
      {
        id: 'c1',
        startMs: 300,
        endMs: 1800,
        primaryText: 'Line one',
        secondaryText: '第一句',
        styleName: 'LRC',
        alignment: 2,
        speaker: '',
      },
      {
        id: 'c2',
        startMs: 2500,
        endMs: 5000,
        primaryText: 'Line two',
        secondaryText: '第二句',
        styleName: 'LRC',
        alignment: 2,
        speaker: '',
      },
    ];
    const delayed = applySubtitleOffsetToCues(base, 400);
    expect(delayed[0].startMs).toBe(700);
    expect(delayed[0].endMs).toBe(2200);
    expect(delayed[1].startMs).toBe(2900);

    const advanced = applySubtitleOffsetToCues(base, -500);
    expect(advanced[0].startMs).toBe(0);
    expect(advanced[0].endMs).toBe(1300);
    expect(advanced[1].startMs).toBe(2000);

    // Safe no-window fallback for localStorage offset helpers
    saveTrackLyricsOffsetMs('/music/demo.flac', 200);
    expect(typeof loadTrackLyricsOffsetMs('/music/demo.flac')).toBe('number');
  });

  it('matches active bitmap subtitle cues with offset calibration and encodes Base64 without Array.from', () => {
    const cues = [
      { id: 'pgs_1', startMs: 1000, endMs: 3500 },
      { id: 'pgs_2', startMs: 5000, endMs: 8200 },
    ];
    expect(findActiveBitmapCueAtMs(cues, 900)).toBeNull();
    expect(findActiveBitmapCueAtMs(cues, 2200)?.id).toBe('pgs_1');
    expect(findActiveBitmapCueAtMs(cues, 4000)).toBeNull();
    expect(findActiveBitmapCueAtMs(cues, 5400, 300)?.id).toBe('pgs_2');

    const encoded = encodeBytesToBase64(new Uint8Array([72, 105, 33]));
    expect(encoded).toBe('SGkh');
  });

  it('maps HDR10 PQ (ACES) and HLG (Hable Filmic) monotonically into valid sRGB [0,1] gamut', () => {
    const def = createDefaultEnhanceParams();
    expect(resolveEffectiveHdrMode(def)).toBe('off');
    expect(hdrModeToUniformValue('off')).toBe(0);
    expect(hdrModeToUniformValue('hdr10_aces')).toBe(1);
    expect(hdrModeToUniformValue('hlg_filmic')).toBe(2);

    const cinema = VIDEO_ENHANCE_PRESETS.find((p) => p.id === 'cinema_hdr');
    const night = VIDEO_ENHANCE_PRESETS.find((p) => p.id === 'night_boost');
    expect(cinema?.params.hdrToSdrMode).toBe('hdr10_aces');
    expect(night?.params.hdrToSdrMode).toBe('hlg_filmic');

    // Black stays black, gray stays neutral, luminance rises monotonically, all outputs clamped [0,1]
    const pqBlack = evaluateHdr10AcesPixel(0, 0, 0);
    const pqMid = evaluateHdr10AcesPixel(0.5, 0.5, 0.5);
    const pqBright = evaluateHdr10AcesPixel(0.8, 0.8, 0.8);
    expect(pqBlack[0]).toBeCloseTo(0, 4);
    expect(pqMid[0]).toBeGreaterThan(pqBlack[0]);
    expect(pqBright[0]).toBeGreaterThan(pqMid[0]);
    expect(Math.abs(pqMid[0] - pqMid[1])).toBeLessThan(0.01);
    expect(Math.abs(pqMid[1] - pqMid[2])).toBeLessThan(0.01);
    for (const ch of pqBright) {
      expect(ch).toBeGreaterThanOrEqual(0);
      expect(ch).toBeLessThanOrEqual(1);
    }

    const hlgDark = evaluateHlgFilmicPixel(0.15, 0.15, 0.15);
    const hlgMid = evaluateHlgFilmicPixel(0.55, 0.55, 0.55);
    const hlgPeak = evaluateHlgFilmicPixel(0.95, 0.95, 0.95);
    expect(hlgMid[0]).toBeGreaterThan(hlgDark[0]);
    expect(hlgPeak[0]).toBeGreaterThan(hlgMid[0]);
    for (const ch of hlgPeak) {
      expect(ch).toBeGreaterThanOrEqual(0);
      expect(ch).toBeLessThanOrEqual(1);
    }
  });

  it('enforces 1:1 command parity between apiMediaV17.ts and commands/media.rs with zero Array.from', () => {
    const apiV17 = readFileSync(resolve(__dirname, '../apiMediaV17.ts'), 'utf8');
    const mediaRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/media.rs'),
      'utf8'
    );
    const karaokeRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-media/src/karaoke_pgs_tags.rs'),
      'utf8'
    );
    const mediaLibRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-media/src/lib.rs'),
      'utf8'
    );
    const hubSrc = readFileSync(resolve(__dirname, '../../components/MediaHubTab.svelte'), 'utf8');
    const modalSrc = readFileSync(
      resolve(__dirname, '../../components/AudioTagAndLyricsModal.svelte'),
      'utf8'
    );

    expect(apiV17).not.toContain('Array.from(');
    const invoked = [...apiV17.matchAll(/invoke(?:<[^>]+>)?\(\s*'([a-z0-9_]+)'/g)].map(
      (m) => m[1]
    );
    expect(invoked).toEqual([
      'isolate_audio_vocals_wav',
      'start_whisper_vocal_isolated_transcribe',
      'read_audio_metadata_and_lyrics',
      'write_audio_metadata_and_lyrics',
      'auto_match_companion_lyrics',
      'parse_bitmap_subtitles_file',
      'ocr_bitmap_subtitles_to_srt',
    ]);

    for (const cmd of invoked) {
      const defRe = new RegExp(`#\\[tauri::command\\][\\s\\S]{0,120}pub\\s+(?:async\\s+)?fn\\s+${cmd}\\b`);
      expect(defRe.test(mediaRs), `Command "${cmd}" missing from commands/media.rs`).toBe(true);
    }

    expect(mediaLibRs).toContain('pub mod karaoke_pgs_tags;');
    expect(karaokeRs).toContain('pub fn isolate_vocals_pcm16_wav');
    expect(karaokeRs).toContain('pub fn read_audio_metadata_and_lyrics');
    expect(karaokeRs).toContain('pub fn write_audio_metadata_and_lyrics');
    expect(karaokeRs).toContain('pub fn parse_pgs_sup_subtitles');
    expect(karaokeRs).toContain('pub fn parse_vobsub_subtitles');

    // UI wiring assertions for Items 20-22
    expect(hubSrc).toContain('人声提纯识词');
    expect(hubSrc).toContain('K歌伴奏消音');
    expect(hubSrc).toContain('人声清唱增强');
    expect(hubSrc).toContain('background-clip: text');
    expect(hubSrc).toContain('-0.5s');
    expect(hubSrc).toContain('-0.1s');
    expect(hubSrc).toContain('归零');
    expect(hubSrc).toContain('+0.1s');
    expect(hubSrc).toContain('+0.5s');
    expect(hubSrc).toContain('图形字幕转双语文字字幕');
    expect(hubSrc).toContain('HDR 色彩还原');
    expect(hubSrc).toContain('AudioTagAndLyricsModal');
    expect(modalSrc).toContain('writeAudioMetadataAndLyrics');
  });
});
