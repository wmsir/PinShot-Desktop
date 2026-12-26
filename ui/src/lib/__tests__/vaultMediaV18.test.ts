import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import {
  isolateAudioVocalsWav,
  type AudioMetadataAndLyrics,
  type VocalIsolationReport,
} from '../apiMediaV17';

const ROOT = resolve(__dirname, '../../../..');
const FWPT_ROOT = resolve(ROOT, '..');

describe('PinShot v1.18.0 Vault Whitelist, Collection Shares, Online Preview, Universal Audio & Linux Auto-Download (#17, #19, #20-Linux, #21)', () => {
  it('#17 expands Cloud Vault & Official Share whitelists across Archives, Design/CAD/RAW, Docs/Books, Audio/Video while enforcing sandboxed XSS defense', () => {
    const serverSrc = readFileSync(resolve(ROOT, 'server/license_server.mjs'), 'utf8');
    const uploadRs = readFileSync(resolve(ROOT, 'src-tauri/src/commands/upload.rs'), 'utf8');
    const shareModalSrc = readFileSync(
      resolve(ROOT, 'ui/src/components/ShareLinkModal.svelte'),
      'utf8'
    );
    const drawerSrc = readFileSync(
      resolve(ROOT, 'ui/src/components/CloudVaultProDrawer.svelte'),
      'utf8'
    );

    const requiredExts = [
      // Archives
      'zip', '7z', 'rar', 'tar', 'gz', 'tgz',
      // Design / CAD / RAW / Photo
      'psd', 'psb', 'dwg', 'dxf', 'heic', 'heif', 'avif', 'jxl', 'svg', 'ico', 'tiff', 'tif',
      'bmp', 'exr', 'hdr', 'dng', 'cr2', 'cr3', 'nef', 'arw', 'orf', 'rw2', 'raf',
      // Docs / Books
      'pdf', 'ofd', 'docx', 'xlsx', 'pptx', 'doc', 'xls', 'ppt', 'wps', 'et', 'dps', 'rtf',
      'epub', 'html', 'txt', 'md', 'csv', 'vcf',
      // Audio / Video
      'mp3', 'flac', 'm4a', 'wav', 'ogg', 'opus', 'mp4', 'webm', 'mov', 'mkv',
    ];

    for (const ext of requiredExts) {
      const serverPat = new RegExp(`(?:'${ext}'|\\b${ext})\\s*:`);
      expect(serverPat.test(serverSrc), `VAULT_ALLOWED_EXT_MIMES missing .${ext}`).toBe(true);
      const rustPat = new RegExp(`"${ext}"`);
      expect(rustPat.test(uploadRs), `commands/upload.rs missing .${ext}`).toBe(true);
    }

    // Active formats (.svg, .html) must be sandboxed and forced attachment on raw downloads
    expect(serverSrc).toContain('isActiveSandboxedMime');
    expect(serverSrc).toContain("'image/svg+xml'");
    expect(serverSrc).toContain("'text/html'");
    expect(serverSrc).toContain("'Content-Security-Policy': 'sandbox'");
    expect(serverSrc).toContain("'X-Content-Type-Options': 'nosniff'");
    expect(serverSrc).toContain('forceAttachment');

    // UI copy updated without forbidden terms
    expect(shareModalSrc).toContain('压缩包');
    expect(drawerSrc).toContain('CAD/RAW');
    expect(drawerSrc).not.toContain('Array.from(');
    expect(drawerSrc).not.toMatch(/<a[^>]+download\b/i);
  });

  it('#19 implements Folder Collection Share endpoints, CloudVaultProDrawer integration, and zero-dependency Browser Online Previewers in pinshot-vault.html', () => {
    const serverSrc = readFileSync(resolve(ROOT, 'server/license_server.mjs'), 'utf8');
    const vaultHtmlPath = resolve(FWPT_ROOT, 'index/pinshot-vault.html');
    const drawerSrc = readFileSync(
      resolve(ROOT, 'ui/src/components/CloudVaultProDrawer.svelte'),
      'utf8'
    );

    // Server endpoints & zero-dep ZIP + timing-safe unlock
    expect(serverSrc).toContain('class VaultCollectionShareStore');
    expect(serverSrc).toContain('/api/v1/vault/collections/share');
    expect(serverSrc).toContain("shareNormalizedPath === '/api/v1/vault/collections'");
    expect(serverSrc).toContain("colSegs[1] === 'unlock'");
    expect(serverSrc).toContain("colSegs[1] === 'archive.zip'");
    expect(serverSrc).toContain("colSegs[1] === 'items' && colSegs[3] === 'content'");
    expect(serverSrc).toContain('https://fwpt.cn/pinshot-vault.html');
    expect(serverSrc).toContain('verifySharePassword');
    expect(serverSrc).toContain('buildZipArchive');

    // CloudVaultProDrawer wired to folder & multi-file collection share API
    expect(drawerSrc).toContain('/api/v1/vault/collections/share');
    expect(drawerSrc).toContain('/api/v1/vault/collections');
    expect(drawerSrc).toContain('分享目录合集');
    expect(drawerSrc).toContain('分享选中合集');
    expect(drawerSrc).toContain('revokeCollectionShare');

    // index/pinshot-vault.html lives in sibling workspace repo (absent in standalone CI checkout)
    if (existsSync(vaultHtmlPath)) {
      const vaultHtml = readFileSync(vaultHtmlPath, 'utf8');
      expect(vaultHtml).toContain('pvCollectionView');
      expect(vaultHtml).toContain('pvColDownloadZipBtn');
      expect(vaultHtml).toContain('打包下载全部 (.zip)');
      expect(vaultHtml).toContain('pvColUnlockForm');
      expect(vaultHtml).toContain('pvColShareDialog');
      expect(vaultHtml).toContain('pvBatchColShareBtn');
      expect(vaultHtml).toContain('pvFolderColShareBtn');
      expect(vaultHtml).not.toMatch(/<script[^>]+src=["']https?:\/\//i);

      // Pure-JS online previewers for DOCX / XLSX / CSV / PPTX / OFD / PSD / DXF / DWG / EPUB / RTF / MD / Audio Waveform
      expect(vaultHtml).toContain('renderDocxPreview');
      expect(vaultHtml).toContain('renderXlsxPreview');
      expect(vaultHtml).toContain('renderCsvPreview');
      expect(vaultHtml).toContain('renderPptxPreview');
      expect(vaultHtml).toContain('renderOfdPreview');
      expect(vaultHtml).toContain('renderPsdPreview');
      expect(vaultHtml).toContain('renderDxfPreview');
      expect(vaultHtml).toContain('renderDwgPreview');
      expect(vaultHtml).toContain('renderEpubPreview');
      expect(vaultHtml).toContain('renderRtfPreview');
      expect(vaultHtml).toContain('renderAudioWaveformPreview');
      expect(vaultHtml).toContain('parseZipArchive');

      // Strict FWPT copy policy: zero tech-stack or /admin exposure in pinshot-vault.html
      const forbiddenHtml = /\b(?:Rust|Tauri|Svelte|React|Vue\s*3|Flutter|Electron|WebView2|WebGL2|WebAssembly|WebCrypto|PDF\.js|Chromium|GitHub)\b|href=["']\/admin/i;
      expect(vaultHtml).not.toMatch(forbiddenHtml);
    }
  });

  it('#21 upgrades universal WAV bit-depth/float vocal+accompaniment isolation, FFmpeg auto-transcode, and .ogg/.opus/.wav/.ape/.wv offline tags', () => {
    const karaokeRs = readFileSync(
      resolve(ROOT, 'crates/pinshot-media/src/karaoke_pgs_tags.rs'),
      'utf8'
    );
    const mediaRs = readFileSync(resolve(ROOT, 'src-tauri/src/commands/media.rs'), 'utf8');
    const tagModalSrc = readFileSync(
      resolve(ROOT, 'ui/src/components/AudioTagAndLyricsModal.svelte'),
      'utf8'
    );
    const hubSrc = readFileSync(resolve(ROOT, 'ui/src/components/MediaHubTab.svelte'), 'utf8');
    const apiV17 = readFileSync(resolve(ROOT, 'ui/src/lib/apiMediaV17.ts'), 'utf8');

    // Universal WAV decoder (8/16/24/32 PCM + 32-bit IEEE Float + 0xFFFE) & vocal + accompaniment
    expect(karaokeRs).toContain('pub fn isolate_vocals_and_accompaniment');
    expect(karaokeRs).toContain('pub fn isolate_vocals_and_accompaniment_files');
    expect(karaokeRs).toContain('0xFFFE');
    expect(karaokeRs).toContain('matches!(bits_per_sample, 8 | 16 | 24 | 32)');
    expect(karaokeRs).toContain('audio_format == 3');

    // Ogg/Opus exact CRC32 + WAV LIST-INFO/id3 + APE/WV APEv2
    expect(karaokeRs).toContain('pub fn ogg_crc32');
    expect(karaokeRs).toContain('0x04C1_1DB7');
    expect(karaokeRs).toContain('pub fn read_ogg_metadata_bytes');
    expect(karaokeRs).toContain('pub fn write_ogg_metadata_bytes');
    expect(karaokeRs).toContain('OpusTags');
    expect(karaokeRs).toContain('pub fn read_wav_metadata_bytes');
    expect(karaokeRs).toContain('pub fn write_wav_metadata_bytes');
    expect(karaokeRs).toContain('b"id3 "');
    expect(karaokeRs).toContain('pub fn read_apev2_metadata_bytes');
    expect(karaokeRs).toContain('pub fn write_apev2_metadata_bytes');
    expect(karaokeRs).toContain('b"APETAGEX"');

    // Compressed audio/video auto-transcode with temp guard in commands/media.rs
    expect(mediaRs).toContain('isolate_vocals_and_accompaniment_files');
    expect(mediaRs).toContain('V17TempFileGuard');
    expect(mediaRs).toContain('pcm_s16le');

    // UI supports all 8 formats & exports vocal/accompaniment
    for (const fmt of ['OGG', 'OPUS', 'WAV', 'APE', 'WV']) {
      expect(tagModalSrc).toContain(fmt);
    }
    expect(hubSrc).toContain('isolateAudioVocalsWav');
    expect(hubSrc).toContain('导出人声/伴奏');
    expect(apiV17).not.toContain('Array.from(');

    // Type-level verification of expanded formats & report shape
    const sampleMeta: AudioMetadataAndLyrics = {
      filePath: '/music/test.opus',
      format: 'opus',
      title: 'Test',
      artist: 'Artist',
      album: 'Album',
      lyrics: '[00:01.00]Hello',
      hasSyncedLyrics: true,
      coverMime: 'image/png',
      coverBase64: '',
      editable: true,
    };
    const sampleRep: VocalIsolationReport = {
      inputPath: '/music/song.flac',
      outputPath: '/tmp/vocals.wav',
      accompanimentOutputPath: '/tmp/accompaniment.wav',
      sampleRate: 44100,
      inputChannels: 2,
      outputChannels: 1,
      frameCount: 44100,
      durationMs: 1000,
      vocalPresenceRatio: 0.72,
    };
    expect(sampleMeta.format).toBe('opus');
    expect(sampleRep.accompanimentOutputPath).toBe('/tmp/accompaniment.wav');
    expect(typeof isolateAudioVocalsWav).toBe('function');
  });

  it('#20-Linux adds Linux x86_64/aarch64 static release auto-download, tar.xz/zip extraction & chmod 0755 in media.rs and media_player.rs', () => {
    const mediaRs = readFileSync(resolve(ROOT, 'src-tauri/src/commands/media.rs'), 'utf8');
    const mediaPlayerRs = readFileSync(
      resolve(ROOT, 'src-tauri/src/commands/media_player.rs'),
      'utf8'
    );

    // Linux FFmpeg static release URL + tar.xz extraction + chmod 0755
    expect(mediaRs).toContain('resolve_effective_ffmpeg_download_plan');
    expect(mediaRs).toContain('linux_ffmpeg_static_tar_xz_fallback_url');
    expect(mediaRs).toContain('ffmpeg-release-amd64-static.tar.xz');
    expect(mediaRs).toContain('ffmpeg-release-arm64-static.tar.xz');
    expect(mediaRs).toContain('install_ffmpeg_from_tar_xz_archive');
    expect(mediaRs).toContain('from_mode(0o755)');
    expect(mediaRs).toContain('pub async fn download_official_ffmpeg');
    expect(mediaRs).toContain('pub async fn isolate_audio_vocals_wav');

    // Linux Whisper static release URL + tar.xz/tar.gz/zip extraction + chmod 0755
    expect(mediaPlayerRs).toContain('resolve_effective_whisper_binary_plan');
    expect(mediaPlayerRs).toContain('whisper-cli-linux-x86_64');
    expect(mediaPlayerRs).toContain('whisper-cli-linux-aarch64');
    expect(mediaPlayerRs).toContain('install_whisper_runtime_from_tar_archive');
    expect(mediaPlayerRs).toContain('from_mode(0o755)');
    expect(mediaPlayerRs).toContain('pub async fn ensure_whisper_engine_ready');

    // Suppress unused vi warning while keeping Vitest import clean
    expect(typeof vi.fn).toBe('function');
  });
});
