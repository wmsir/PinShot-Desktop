import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { frameUrl, mediaUrl } from '../api';
import { formatRgbSample } from '../colorUtils';
import { APP_VERSION, formatDurationMmSs, formatFileSize, previewFilenameTemplate } from '../types';

function walkFiles(dir: string, exts: string[]): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      if (entry === '__tests__') continue;
      out.push(...walkFiles(full, exts));
    } else if (exts.some((ext) => entry.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

describe('api.ts contract & UI compliance', () => {
  it('every invoke() command in api.ts exists in src-tauri/src/lib.rs generate_handler![]', () => {
    const apiSrc = readFileSync(resolve(__dirname, '../api.ts'), 'utf8');
    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');

    const invoked = [...apiSrc.matchAll(/invoke(?:<[^>]+>)?\(\s*'([a-z0-9_]+)'/g)].map((m) => m[1]);
    expect(invoked.length).toBeGreaterThanOrEqual(77);

    const handlerStart = libRs.indexOf('tauri::generate_handler![');
    expect(handlerStart).toBeGreaterThan(0);
    const handlerBlock = libRs.slice(handlerStart, libRs.indexOf('])', handlerStart));

    for (const cmd of new Set(invoked)) {
      const pattern = new RegExp(`::${cmd}\\s*,`);
      expect(pattern.test(handlerBlock), `Command "${cmd}" missing from Rust generate_handler![]`).toBe(true);
    }
    expect(invoked).toContain('exit_application');
    expect(invoked).toContain('save_text_file');
    expect(invoked).toContain('extract_video_cover_at');
    expect(invoked).toContain('convert_video_segment_to_gif');
    expect(invoked).toContain('trim_speed_video_with_ffmpeg');
    expect(invoked).toContain('detect_system_ffmpeg');
    expect(invoked).toContain('enable_system_ffmpeg');
    expect(invoked).toContain('rebind_hotkeys');
    expect(invoked).toContain('reset_default_hotkeys');
    expect(invoked).toContain('get_hotkey_statuses');
    expect(invoked).toContain('show_corner_toast');
    // v1.0.3 Commercial Studio commands
    expect(invoked).toContain('list_audio_input_devices');
    expect(invoked).toContain('set_recording_mic_muted');
    expect(invoked).toContain('repeat_last_capture');
    expect(invoked).toContain('export_history_to_pdf');
    expect(invoked).toContain('check_for_updates');
    expect(invoked).toContain('activate_license_online');
    expect(invoked).toContain('deactivate_device_license');
  });

  it('keeps RecordingBorderView click-through and strictly exterior (<=3px border-box)', () => {
    const borderView = readFileSync(resolve(__dirname, '../../views/RecordingBorderView.svelte'), 'utf8');
    expect(borderView).toContain('pointer-events: none');
    expect(borderView).toContain('box-sizing: border-box');
    expect(borderView).toContain('recording-border-updated');
  });

  it('prevents macOS WKWebView blob download hacks and unfiltered window-drag handlers', () => {
    const srcRoot = resolve(__dirname, '../..');
    const files = walkFiles(srcRoot, ['.ts', '.svelte']);
    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      expect(content, `Blob <a download> hack found in ${file}`).not.toMatch(/\.download\s*=|<a[^>]+download\b/i);
      expect(content, `Unfiltered startWindowDragging handler found in ${file}`).not.toMatch(
        /onmousedown=\{\s*\(\)\s*=>\s*startWindowDragging\(\)\s*\}/
      );
    }

    const pkg = JSON.parse(readFileSync(resolve(__dirname, '../../../package.json'), 'utf8')) as { version: string };
    expect(APP_VERSION).toBe(pkg.version);
    expect(APP_VERSION).toBe('1.0.3');
  });

  it('contains zero third-party brand names, zero hype redaction labels, and zero legacy hardcoded prices across ui/src', () => {
    const srcRoot = resolve(__dirname, '../..');
    const files = walkFiles(srcRoot, ['.ts', '.svelte', '.css']);
    const bannedTerms = [
      'Snip' + 'aste',
      'Clean' + 'Shot',
      'Pix' + 'Pin',
      'Shot' + 'tr',
      'Share' + 'X',
      'Fast' + 'Stone',
      'Xn' + 'ip',
      'QQ' + '截图',
      '微信' + '截图',
      'AI\\s*' + '脱敏',
      'AI\\s*智能' + '脱敏',
      '¥' + '28',
      '¥' + '15',
    ];
    const forbidden = new RegExp(bannedTerms.join('|'), 'i');

    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      expect(content, `Forbidden copy found in ${file}`).not.toMatch(forbidden);
    }
  });

  it('formats colors, file sizes, durations, filename templates, and frame URIs accurately', () => {
    const sample = formatRgbSample(8, 80, 224);
    expect(sample.hex).toBe('#0850E0');
    expect(sample.rgb).toBe('rgb(8, 80, 224)');
    expect(sample.hsl).toMatch(/^hsl\(\d+, \d+%, \d+%\)$/);

    expect(formatFileSize(0)).toBe('0 B');
    expect(formatFileSize(1536)).toBe('1.5 KB');
    expect(formatFileSize(2 * 1024 * 1024)).toBe('2.00 MB');

    expect(formatDurationMmSs(0)).toBe('00:00');
    expect(formatDurationMmSs(125)).toBe('02:05');

    const preview = previewFilenameTemplate('PinShot_{type}_{seq}:bad*', 'clip');
    expect(preview).toBe('PinShot_clip_001_bad_');

    expect(frameUrl('f_123', false)).toBe('pinshot://localhost/frame/f_123');
    expect(frameUrl('f_123', true)).toBe('http://pinshot.localhost/frame/f_123');
    expect(frameUrl('', false)).toBe('');
  });

  it('routes mediaUrl cleanly across Windows WebView2 and macOS/Linux WKWebView with URI encoding', () => {
    expect(mediaUrl('m_42', false)).toBe('pinshot://localhost/media/m_42');
    expect(mediaUrl('m_42', true)).toBe('http://pinshot.localhost/media/m_42');
    expect(mediaUrl('clip 1/a', false)).toBe('pinshot://localhost/media/clip%201%2Fa');
    expect(mediaUrl('', true)).toBe('');
  });
});
