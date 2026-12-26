/**
 * 瞬贴 PinShot Desktop — v1.17.0 全能影音扩展客户端
 * 覆盖：人声提纯识词、音频内嵌歌词/标签/封面读写、本地伴生歌词匹配、蓝光 PGS/DVD 图形字幕解析与离线 OCR 转文字字幕。
 * 严格对齐 src-tauri/src/commands/media.rs 新增命令（1:1 映射，零 Array.from 调用）。
 */

import { invoke } from '@tauri-apps/api/core';
import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from './api';
import type { BilingualSubtitleCue } from './types';

// ============================================================================
// Item 20: Vocal Isolation Pre-Filter & Vocal-Isolated Speech-to-Lyrics
// ============================================================================

export interface VocalIsolationReport {
  inputPath: string;
  outputPath: string;
  accompanimentOutputPath?: string;
  sampleRate: number;
  inputChannels: number;
  outputChannels: number;
  frameCount: number;
  durationMs: number;
  vocalPresenceRatio: number;
}

export interface VocalIsolationOptions {
  accompanimentOutputPath?: string | null;
  mode?: 'vocals' | 'accompaniment' | 'both';
}

export interface VocalIsolatedTranscribeParams {
  ticketId: string;
  sessionId: string;
  language?: string;
  startSec?: number;
  durationTotalSec?: number;
  chunkSec?: number;
  autoTranslate?: boolean;
  targetLang?: string;
  chineseScript?: string;
  enableVocalIsolation?: boolean;
}

export async function isolateAudioVocalsWav(
  inputPath: string,
  outputPath?: string | null,
  options?: VocalIsolationOptions
): Promise<VocalIsolationReport> {
  return invoke<VocalIsolationReport>('isolate_audio_vocals_wav', {
    inputPath,
    outputPath: outputPath ?? null,
    accompanimentOutputPath: options?.accompanimentOutputPath ?? null,
    mode: options?.mode ?? null,
  });
}

export async function startWhisperVocalIsolatedTranscribe(
  params: VocalIsolatedTranscribeParams
): Promise<void> {
  await invoke<void>('start_whisper_vocal_isolated_transcribe', {
    ticketId: params.ticketId,
    sessionId: params.sessionId,
    language: params.language ?? 'auto',
    startSec: params.startSec ?? 0,
    durationTotalSec: params.durationTotalSec ?? 600,
    chunkSec: params.chunkSec ?? 16,
    autoTranslate: params.autoTranslate ?? true,
    targetLang: params.targetLang ?? 'zh-CN',
    chineseScript: params.chineseScript ?? 'zh-CN',
    enableVocalIsolation: params.enableVocalIsolation ?? true,
  });
}

// ============================================================================
// Item 21: Audio Tags, Cover Art, Embedded Lyrics & Companion Lyrics Matcher
// ============================================================================

export interface AudioMetadataAndLyrics {
  filePath: string;
  format:
    | 'mp3'
    | 'flac'
    | 'm4a'
    | 'ogg'
    | 'opus'
    | 'wav'
    | 'ape'
    | 'wv'
    | 'unknown'
    | string;
  title: string;
  artist: string;
  album: string;
  lyrics: string;
  hasSyncedLyrics: boolean;
  coverMime: string;
  coverBase64: string;
  editable: boolean;
}

export interface AudioMetadataUpdate {
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  lyrics?: string | null;
  coverMime?: string | null;
  coverBase64?: string | null;
  clearCover: boolean;
}

export interface CompanionLyricsMatch {
  path: string;
  format: string;
  sourceKind: 'embedded' | 'same_dir' | 'lyrics_cache' | string;
  score: number;
  content: string;
  cues: BilingualSubtitleCue[];
}

export async function readAudioMetadataAndLyrics(
  filePath: string
): Promise<AudioMetadataAndLyrics | null> {
  if (!isTauriRuntime() || !filePath.trim()) return null;
  return invoke<AudioMetadataAndLyrics>('read_audio_metadata_and_lyrics', { filePath });
}

export async function writeAudioMetadataAndLyrics(
  filePath: string,
  update: AudioMetadataUpdate
): Promise<AudioMetadataAndLyrics> {
  return invoke<AudioMetadataAndLyrics>('write_audio_metadata_and_lyrics', {
    filePath,
    update,
  });
}

export async function autoMatchCompanionLyrics(params: {
  filePath: string;
  titleHint?: string;
  artistHint?: string;
  durationMs?: number;
}): Promise<CompanionLyricsMatch | null> {
  if (!isTauriRuntime() || !params.filePath.trim()) return null;
  return invoke<CompanionLyricsMatch | null>('auto_match_companion_lyrics', {
    filePath: params.filePath,
    titleHint: params.titleHint ?? null,
    artistHint: params.artistHint ?? null,
    durationMs: params.durationMs ?? null,
  });
}

// ============================================================================
// Item 22: Blu-ray PGS (.sup) & DVD VobSub (.idx/.sub) Bitmap Subtitles & OCR
// ============================================================================

export interface BitmapSubtitleCuePayload {
  id: string;
  startMs: number;
  endMs: number;
  x: number;
  y: number;
  width: number;
  height: number;
  canvasWidth: number;
  canvasHeight: number;
  pngBase64: string;
}

export interface BitmapSubtitleDocument {
  format: 'pgs' | 'vobsub' | string;
  filePath: string;
  canvasWidth: number;
  canvasHeight: number;
  totalCues: number;
  cues: BitmapSubtitleCuePayload[];
}

export interface BitmapOcrSubtitleResult {
  format: string;
  cueCount: number;
  cues: BilingualSubtitleCue[];
  srtText: string;
  savedPath: string;
}

export async function parseBitmapSubtitlesFile(
  filePath: string,
  subPath?: string | null
): Promise<BitmapSubtitleDocument> {
  return invoke<BitmapSubtitleDocument>('parse_bitmap_subtitles_file', {
    filePath,
    subPath: subPath ?? null,
  });
}

export async function ocrBitmapSubtitlesToSrt(params: {
  filePath: string;
  subPath?: string | null;
  autoTranslate?: boolean;
  targetLang?: string;
  outputPath?: string | null;
  outputFormat?: 'srt' | 'ass';
}): Promise<BitmapOcrSubtitleResult> {
  return invoke<BitmapOcrSubtitleResult>('ocr_bitmap_subtitles_to_srt', {
    filePath: params.filePath,
    subPath: params.subPath ?? null,
    autoTranslate: params.autoTranslate ?? true,
    targetLang: params.targetLang ?? 'zh-CN',
    outputPath: params.outputPath ?? null,
    outputFormat: params.outputFormat ?? 'srt',
  });
}

// ============================================================================
// File Picker Helpers (zero invoke, pure OS dialog)
// ============================================================================

export async function pickLocalBitmapSubtitleFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await openFileDialog({
    title: '选择蓝光 PGS (.sup) 或 DVD VobSub (.idx/.sub) 图形字幕',
    multiple: false,
    filters: [{ name: '图形字幕文件', extensions: ['sup', 'idx', 'sub'] }],
  });
  return typeof picked === 'string' && picked.trim().length > 0 ? picked : null;
}

export function encodeBytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, Math.min(bytes.length, i + chunkSize));
    const chars: string[] = [];
    for (const byte of [...slice]) {
      chars.push(String.fromCharCode(byte));
    }
    binary += chars.join('');
  }
  return btoa(binary);
}
