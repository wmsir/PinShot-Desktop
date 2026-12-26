/**
 * 瞬贴 PinShot 桌面版 — 深度看图工作室接口与辅助工具
 * 包含压缩包直读看图、多图合成动图、九宫格切图与杂志画报、幻灯片本地配乐、
 * PSD 逐层显隐与单层导出、以及专业长尾格式预览解码封装。
 */

import { invoke } from '@tauri-apps/api/core';
import { open as openFileDialog, save as saveFileDialog } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from './api';
import { SUPPORTED_PHOTO_EXTENSIONS } from './types';

export const ARCHIVE_PHOTO_EXTENSIONS = ['zip', 'cbz', '7z', 'rar', 'cbr'] as const;

export const LONGTAIL_PRO_PHOTO_EXTENSIONS = [
  'cdr',
  'exr',
  'jxl',
  'psd',
  'psb',
  'tga',
  'dds',
  'hdr',
  'qoi',
  'pnm',
  'ppm',
  'pgm',
  'pbm',
  'pam',
  'heic',
  'heif',
  'hif',
  'avif',
  'dng',
  'cr2',
  'cr3',
  'nef',
  'nrw',
  'arw',
  'raf',
  'orf',
  'rw2',
  'pef',
  'srw',
  'dwg',
  'dxf',
  'eps',
  'ai',
] as const;

export const SLIDESHOW_AUDIO_EXTENSIONS = [
  'mp3',
  'wav',
  'flac',
  'm4a',
  'ogg',
  'aac',
  'opus',
] as const;

export interface ArchivePhotoEntry {
  index: number;
  entryPath: string;
  displayPath: string;
  folderPath: string;
  fileName: string;
  formatLabel: string;
  compressedBytes: number;
  uncompressedBytes: number;
}

export interface ArchiveInspectResult {
  archivePath: string;
  archiveName: string;
  archiveFormat: string;
  totalImages: number;
  folders: string[];
  entries: ArchivePhotoEntry[];
}

export interface ArchiveEntryDecodeResponse {
  frameId: string;
  archivePath: string;
  entryPath: string;
  fileName: string;
  formatLabel: string;
  width: number;
  height: number;
  originalWidth: number;
  originalHeight: number;
  dataUrl: string;
}

export type GifPlaybackMode = 'normal' | 'pingpong' | 'reverse';

export interface ComposeAnimatedGifRequest {
  sourcePaths: string[];
  fps: number;
  maxEdge: number;
  playbackMode?: GifPlaybackMode;
  pingPong?: boolean;
  reverse?: boolean;
  fitMode?: 'contain' | 'cover';
  backgroundHex?: string;
  targetPath: string;
}

export interface ComposeAnimatedGifResult {
  savedPath: string;
  width: number;
  height: number;
  frameCount: number;
  fps: number;
  fileSizeBytes: number;
  previewDataUrl: string;
}

export interface SliceSocialGridRequest {
  sourcePath?: string | null;
  frameId?: string | null;
  rows: number;
  cols: number;
  squareCells?: boolean;
  outputFormat?: 'png' | 'jpg';
  quality?: number;
  filePrefix?: string | null;
  targetDir: string;
}

export interface SliceSocialGridResult {
  targetDir: string;
  rows: number;
  cols: number;
  cellWidth: number;
  cellHeight: number;
  savedPaths: string[];
  previewTiles: string[];
}

export type MagazineTemplateId =
  | 'editorial_cover'
  | 'polaroid_diary'
  | 'cinema_triptych'
  | 'minimal_gallery'
  | 'travel_grid_6'
  | 'lookbook_duo';

export interface MagazineTemplateSpec {
  id: MagazineTemplateId;
  name: string;
  badge: string;
  desc: string;
  recommendedCount: number;
  aspectRatio: number; // width / height
  backdropHex: string;
}

export const MAGAZINE_COLLAGE_TEMPLATES: readonly MagazineTemplateSpec[] = [
  {
    id: 'editorial_cover',
    name: '旬刊封面',
    badge: '1主+2副',
    desc: '经典杂志刊头排版，左侧大图搭配右侧双副图与日期刊号',
    recommendedCount: 3,
    aspectRatio: 0.75,
    backdropHex: '#FAF7F2',
  },
  {
    id: 'polaroid_diary',
    name: '胶片手账',
    badge: '4格拍立得',
    desc: '暖米色纸纹底衬 + 拍立得白边相纸留白与柔和立体投影',
    recommendedCount: 4,
    aspectRatio: 0.75,
    backdropHex: '#F3EFE6',
  },
  {
    id: 'cinema_triptych',
    name: '宽银幕三联',
    badge: '电影感三联',
    desc: '深邃暗夜画廊底衬 + 三帧宽画幅电影分镜故事序列',
    recommendedCount: 3,
    aspectRatio: 0.8,
    backdropHex: '#0E1118',
  },
  {
    id: 'minimal_gallery',
    name: '美术馆留白',
    badge: '1横+3方',
    desc: '纯净美术馆展陈比例，主视觉横幅配三枚细节方格与细分割线',
    recommendedCount: 4,
    aspectRatio: 1.0,
    backdropHex: '#FFFFFF',
  },
  {
    id: 'travel_grid_6',
    name: '旅途六格志',
    badge: '6图叙事',
    desc: '双主图 + 三中景 + 全景收尾，适合旅行与活动长篇记录',
    recommendedCount: 6,
    aspectRatio: 0.75,
    backdropHex: '#FAF7F2',
  },
  {
    id: 'lookbook_duo',
    name: '时尚双页画报',
    badge: '跨页双拼',
    desc: '左页无边距满幅视觉冲击 + 右页精装框景与刊物寄语',
    recommendedCount: 2,
    aspectRatio: 4 / 3,
    backdropHex: '#F5F3EF',
  },
];

export interface ComposeMagazineCollageRequest {
  sourcePaths: string[];
  frameId?: string | null;
  templateId: MagazineTemplateId;
  titleText?: string;
  subtitleText?: string;
  canvasWidth?: number;
  targetPath?: string | null;
  quality?: number;
}

export interface ComposeMagazineCollageResult {
  frameId: string;
  pngDataUrl: string;
  width: number;
  height: number;
  savedPath: string | null;
}

export interface AudioBgmDataResponse {
  fileName: string;
  mimeType: string;
  sizeBytes: number;
  dataUrl: string;
}

export interface PsdLayerItem {
  index: number;
  name: string;
  width: number;
  height: number;
  opacity: number;
  visible: boolean;
}

export interface PsdCompositeResponse {
  frameId: string;
  pngDataUrl: string;
  width: number;
  height: number;
  docWidth: number;
  docHeight: number;
  layers: PsdLayerItem[];
}

export interface PsdLayerExportResult {
  savedPath: string;
  layerIndex: number;
  layerName: string;
  width: number;
  height: number;
  bytesWritten: number;
}

export interface ProFormatPreviewResponse {
  frameId: string;
  pngDataUrl: string;
  fileName: string;
  formatLabel: string;
  width: number;
  height: number;
  originalWidth: number;
  originalHeight: number;
  fileSizeBytes: number;
  psdLayers: PsdLayerItem[];
}

export type SlideshowUltimateTransitionId =
  | 'fade'
  | 'slide'
  | 'zoom'
  | 'blinds'
  | 'flip3d';

export const SLIDESHOW_ULTIMATE_TRANSITIONS: ReadonlyArray<{
  id: SlideshowUltimateTransitionId;
  label: string;
}> = [
  { id: 'fade', label: '淡入淡出' },
  { id: 'slide', label: '左右推拉' },
  { id: 'zoom', label: '柔和推镜' },
  { id: 'blinds', label: '百叶窗' },
  { id: 'flip3d', label: '立体翻转' },
];

export interface SlideshowUltimatePrefs {
  transition: SlideshowUltimateTransitionId;
  bgmVolume: number; // 0..1
  bgmMuted: boolean;
  lastBgmPath: string;
  lastBgmName: string;
}

const SLIDESHOW_ULTIMATE_KEY = 'pinshot.photoViewer.slideshowUltimate.v1';

export function loadSlideshowUltimatePrefs(): SlideshowUltimatePrefs {
  const defaults: SlideshowUltimatePrefs = {
    transition: 'fade',
    bgmVolume: 0.65,
    bgmMuted: false,
    lastBgmPath: '',
    lastBgmName: '',
  };
  if (typeof localStorage === 'undefined') return defaults;
  try {
    const raw = localStorage.getItem(SLIDESHOW_ULTIMATE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<SlideshowUltimatePrefs>;
    const validTr = SLIDESHOW_ULTIMATE_TRANSITIONS.some((t) => t.id === parsed.transition);
    return {
      transition: validTr
        ? (parsed.transition as SlideshowUltimateTransitionId)
        : defaults.transition,
      bgmVolume:
        typeof parsed.bgmVolume === 'number' && Number.isFinite(parsed.bgmVolume)
          ? Math.min(1, Math.max(0, parsed.bgmVolume))
          : defaults.bgmVolume,
      bgmMuted: Boolean(parsed.bgmMuted),
      lastBgmPath: typeof parsed.lastBgmPath === 'string' ? parsed.lastBgmPath : '',
      lastBgmName: typeof parsed.lastBgmName === 'string' ? parsed.lastBgmName : '',
    };
  } catch {
    return defaults;
  }
}

export function saveSlideshowUltimatePrefs(prefs: SlideshowUltimatePrefs): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(SLIDESHOW_ULTIMATE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota errors
  }
}

export function getLowerExtension(filePath: string | null | undefined): string {
  if (!filePath) return '';
  const clean = filePath.trim().replace(/[?#].*$/, '');
  const slash = Math.max(clean.lastIndexOf('/'), clean.lastIndexOf('\\'));
  const name = slash >= 0 ? clean.slice(slash + 1) : clean;
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

export function isArchivePhotoPath(filePath: string | null | undefined): boolean {
  const ext = getLowerExtension(filePath);
  return (ARCHIVE_PHOTO_EXTENSIONS as readonly string[]).includes(ext);
}

export function isPsdPhotoPath(
  filePath: string | null | undefined,
  formatLabel?: string | null
): boolean {
  const ext = getLowerExtension(filePath);
  if (ext === 'psd' || ext === 'psb') return true;
  const fmt = (formatLabel ?? '').trim().toUpperCase();
  return fmt === 'PSD' || fmt === 'PSB';
}

export function isLongTailProPhotoPath(filePath: string | null | undefined): boolean {
  const ext = getLowerExtension(filePath);
  return (LONGTAIL_PRO_PHOTO_EXTENSIONS as readonly string[]).includes(ext);
}

// ============================================================================
// IPC Command Wrappers (1:1 parity with src-tauri/src/commands/photo_pro.rs)
// ============================================================================

export async function photoInspectArchive(archivePath: string): Promise<ArchiveInspectResult> {
  return invoke<ArchiveInspectResult>('photo_inspect_archive', { archivePath });
}

export async function photoDecodeArchiveEntry(
  archivePath: string,
  entryPath: string,
  maxEdge = 2560
): Promise<ArchiveEntryDecodeResponse> {
  return invoke<ArchiveEntryDecodeResponse>('photo_decode_archive_entry', {
    archivePath,
    entryPath,
    maxEdge,
  });
}

export async function photoComposeAnimatedGif(
  request: ComposeAnimatedGifRequest
): Promise<ComposeAnimatedGifResult> {
  return invoke<ComposeAnimatedGifResult>('photo_compose_animated_gif', { request });
}

export async function photoSliceSocialGrid(
  request: SliceSocialGridRequest
): Promise<SliceSocialGridResult> {
  return invoke<SliceSocialGridResult>('photo_slice_social_grid', { request });
}

export async function photoComposeMagazineCollage(
  request: ComposeMagazineCollageRequest
): Promise<ComposeMagazineCollageResult> {
  return invoke<ComposeMagazineCollageResult>('photo_compose_magazine_collage', { request });
}

export async function photoReadAudioDataUrl(audioPath: string): Promise<AudioBgmDataResponse> {
  return invoke<AudioBgmDataResponse>('photo_read_audio_data_url', { audioPath });
}

export async function photoRenderPsdLayers(
  filePath: string,
  visibleIndices?: number[] | null,
  maxEdge = 2560
): Promise<PsdCompositeResponse> {
  return invoke<PsdCompositeResponse>('photo_render_psd_layers', {
    filePath,
    visibleIndices: visibleIndices ?? null,
    maxEdge,
  });
}

export async function photoExportPsdLayerPng(
  filePath: string,
  layerIndex: number,
  targetPath: string
): Promise<PsdLayerExportResult> {
  return invoke<PsdLayerExportResult>('photo_export_psd_layer_png', {
    filePath,
    layerIndex,
    targetPath,
  });
}

export async function photoDecodeProFormatPreview(
  filePath: string,
  maxEdge = 3200
): Promise<ProFormatPreviewResponse> {
  return invoke<ProFormatPreviewResponse>('photo_decode_pro_format_preview', {
    filePath,
    maxEdge,
  });
}

// ============================================================================
// File Picker & Blob Helpers
// ============================================================================

export async function pickPhotoOrArchivePath(
  title = '选择照片、文档或漫画压缩包'
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const allExts = [
    ...new Set([
      ...SUPPORTED_PHOTO_EXTENSIONS,
      ...LONGTAIL_PRO_PHOTO_EXTENSIONS,
      ...ARCHIVE_PHOTO_EXTENSIONS,
      'pdf',
      'ofd',
    ]),
  ];
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title,
    filters: [
      {
        name: '全部支持的照片、专业图像、漫画图包与文档',
        extensions: allExts,
      },
      {
        name: '压缩包直读看图 (ZIP / CBZ / 7Z / RAR / CBR)',
        extensions: [...ARCHIVE_PHOTO_EXTENSIONS],
      },
      {
        name: '专业图像与工程设计 (PSD / PSB / CDR / EXR / JXL / TGA / DDS / HDR / DWG / DXF)',
        extensions: ['psd', 'psb', 'cdr', 'exr', 'jxl', 'tga', 'dds', 'hdr', 'dwg', 'dxf', 'dng', 'cr2', 'nef', 'arw'],
      },
      {
        name: '常用照片与电子文档 (JPG / PNG / HEIC / AVIF / WebP / GIF / TIFF / PDF / OFD)',
        extensions: ['jpg', 'jpeg', 'png', 'heic', 'heif', 'avif', 'webp', 'gif', 'bmp', 'tif', 'tiff', 'pdf', 'ofd'],
      },
    ],
  });
  return typeof selected === 'string' && selected.length > 0 ? selected : null;
}

export async function pickArchiveFilePath(
  title = '选择要直读浏览的图片或漫画压缩包'
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title,
    filters: [
      {
        name: '图片与漫画压缩包 (ZIP / CBZ / 7Z / RAR / CBR)',
        extensions: [...ARCHIVE_PHOTO_EXTENSIONS],
      },
    ],
  });
  return typeof selected === 'string' && selected.length > 0 ? selected : null;
}

export async function pickMultiplePhotoPaths(
  title = '选择多张照片（可按住 Ctrl / Shift 多选）'
): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const exts = [
    ...new Set([...SUPPORTED_PHOTO_EXTENSIONS, ...LONGTAIL_PRO_PHOTO_EXTENSIONS]),
  ];
  const selected = await openFileDialog({
    multiple: true,
    directory: false,
    title,
    filters: [{ name: '照片与图像文件', extensions: exts }],
  });
  if (Array.isArray(selected)) {
    return selected.filter((p): p is string => typeof p === 'string' && p.length > 0);
  }
  return [];
}

export async function pickSlideshowAudioPath(
  title = '选择幻灯片本地背景音乐'
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openFileDialog({
    multiple: false,
    directory: false,
    title,
    filters: [
      {
        name: '音频文件 (MP3 / WAV / FLAC / M4A / OGG)',
        extensions: [...SLIDESHOW_AUDIO_EXTENSIONS],
      },
    ],
  });
  return typeof selected === 'string' && selected.length > 0 ? selected : null;
}

export async function pickGifSavePath(defaultName = 'PinShot_Animated.gif'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const picked = await saveFileDialog({
    defaultPath: defaultName,
    filters: [{ name: 'GIF 动图文件', extensions: ['gif'] }],
  });
  return typeof picked === 'string' && picked.length > 0 ? picked : null;
}

export function dataUrlToObjectUrl(dataUrl: string): string {
  const comma = dataUrl.indexOf(',');
  if (comma < 0) return dataUrl;
  const meta = dataUrl.slice(0, comma);
  const b64 = dataUrl.slice(comma + 1);
  const mimeMatch = /^data:([^;]+)/i.exec(meta);
  const mime = mimeMatch ? mimeMatch[1] : 'application/octet-stream';
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: mime });
  return URL.createObjectURL(blob);
}

// ============================================================================
// High-DPI Magazine Poster Canvas Renderer (Live 60fps Preview & Export)
// ============================================================================

function drawCoverImage(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  x: number,
  y: number,
  w: number,
  h: number,
  radius = 0
): void {
  const iw = img.naturalWidth || img.width || 1;
  const ih = img.naturalHeight || img.height || 1;
  const srcRatio = iw / ih;
  const dstRatio = w / Math.max(1, h);
  let sx = 0;
  let sy = 0;
  let sw = iw;
  let sh = ih;
  if (srcRatio > dstRatio) {
    sw = ih * dstRatio;
    sx = (iw - sw) * 0.5;
  } else {
    sh = iw / dstRatio;
    sy = (ih - sh) * 0.5;
  }

  ctx.save();
  if (radius > 0) {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, radius);
    ctx.clip();
  }
  ctx.drawImage(img, sx, sy, sw, sh, x, y, w, h);
  ctx.restore();
}

export function renderMagazineCollageToCanvas(
  canvas: HTMLCanvasElement,
  images: HTMLImageElement[],
  templateId: MagazineTemplateId,
  titleText: string,
  subtitleText: string,
  targetWidth = 1200
): { width: number; height: number } {
  const spec =
    MAGAZINE_COLLAGE_TEMPLATES.find((t) => t.id === templateId) ?? MAGAZINE_COLLAGE_TEMPLATES[0];
  const cw = Math.max(480, Math.round(targetWidth));
  const ch = Math.max(480, Math.round(cw / spec.aspectRatio));
  canvas.width = cw;
  canvas.height = ch;

  const ctx = canvas.getContext('2d');
  if (!ctx) return { width: cw, height: ch };

  ctx.fillStyle = spec.backdropHex;
  ctx.fillRect(0, 0, cw, ch);

  if (images.length === 0) {
    ctx.fillStyle = templateId === 'cinema_triptych' ? '#94A3B8' : '#64748B';
    ctx.font = `600 ${Math.round(cw * 0.026)}px system-ui, "Microsoft YaHei", sans-serif`;
    ctx.textAlign = 'center';
    ctx.fillText('添加 1–6 张照片即可实时生成高清杂志画报', cw / 2, ch / 2);
    return { width: cw, height: ch };
  }

  const pick = (i: number) => images[i % images.length];
  const pad = Math.round(cw * 0.05);
  const gap = Math.round(cw * 0.02);
  const title = titleText.trim() || 'VISUAL JOURNAL';
  const subtitle = subtitleText.trim() || '2026 EDITION · ARCHIVE';

  const drawFramedSlot = (
    img: HTMLImageElement,
    x: number,
    y: number,
    w: number,
    h: number,
    borderPx: number,
    shadow: boolean,
    bottomExtra = 0
  ) => {
    ctx.save();
    if (shadow) {
      ctx.shadowColor = 'rgba(15, 23, 42, 0.16)';
      ctx.shadowBlur = Math.round(cw * 0.022);
      ctx.shadowOffsetY = Math.round(cw * 0.008);
    }
    if (borderPx > 0 || bottomExtra > 0) {
      ctx.fillStyle = '#FFFFFF';
      ctx.fillRect(x, y, w, h);
    }
    ctx.restore();
    const ix = x + borderPx;
    const iy = y + borderPx;
    const iw = Math.max(4, w - borderPx * 2);
    const ih = Math.max(4, h - borderPx * 2 - bottomExtra);
    drawCoverImage(ctx, img, ix, iy, iw, ih, 2);
  };

  if (templateId === 'polaroid_diary') {
    const border = Math.round(cw * 0.016);
    const bottomNote = Math.round(cw * 0.036);
    const cardW = Math.floor((cw - pad * 2 - gap) / 2);
    const footerH = Math.round(cw * 0.09);
    const cardH = Math.floor((ch - pad * 2 - gap - footerH) / 2);
    for (let idx = 0; idx < 4; idx++) {
      const col = idx % 2;
      const row = Math.floor(idx / 2);
      const x = pad + col * (cardW + gap);
      const y = pad + row * (cardH + gap);
      drawFramedSlot(pick(idx), x, y, cardW, cardH, border, true, bottomNote);
      ctx.fillStyle = '#94A3B8';
      ctx.font = `500 ${Math.round(cw * 0.015)}px ui-monospace, monospace`;
      ctx.fillText(`FRAME 0${idx + 1}`, x + border + 4, y + cardH - Math.round(bottomNote * 0.36));
    }
    ctx.fillStyle = '#292524';
    ctx.font = `700 ${Math.round(cw * 0.034)}px Georgia, "Noto Serif SC", serif`;
    ctx.fillText(title, pad, ch - pad - Math.round(cw * 0.022));
    ctx.fillStyle = '#78716C';
    ctx.font = `500 ${Math.round(cw * 0.017)}px system-ui, sans-serif`;
    ctx.fillText(subtitle, pad, ch - pad + 4);
  } else if (templateId === 'cinema_triptych') {
    const headH = Math.round(cw * 0.085);
    ctx.fillStyle = '#F8FAFC';
    ctx.font = `700 ${Math.round(cw * 0.032)}px Georgia, "Noto Serif SC", serif`;
    ctx.fillText(title, pad, pad + Math.round(cw * 0.032));
    ctx.fillStyle = '#94A3B8';
    ctx.font = `500 ${Math.round(cw * 0.015)}px ui-monospace, monospace`;
    ctx.fillText(subtitle, pad, pad + Math.round(cw * 0.056));

    const stripW = cw - pad * 2;
    const stripH = Math.floor((ch - pad * 2 - headH - gap * 2) / 3);
    for (let r = 0; r < 3; r++) {
      const y = pad + headH + r * (stripH + gap);
      drawCoverImage(ctx, pick(r), pad, y, stripW, stripH, 4);
      ctx.strokeStyle = 'rgba(148, 163, 184, 0.28)';
      ctx.lineWidth = 1.5;
      ctx.strokeRect(pad, y, stripW, stripH);
    }
  } else if (templateId === 'minimal_gallery') {
    const usableW = cw - pad * 2;
    const footerH = Math.round(cw * 0.085);
    const bodyH = ch - pad * 2 - footerH - gap;
    const heroH = Math.round(bodyH * 0.64);
    const thumbH = bodyH - heroH;
    const thumbW = Math.floor((usableW - gap * 2) / 3);
    drawCoverImage(ctx, pick(0), pad, pad, usableW, heroH, 2);
    for (let c = 0; c < 3; c++) {
      drawCoverImage(ctx, pick(c + 1), pad + c * (thumbW + gap), pad + heroH + gap, thumbW, thumbH, 2);
    }
    const lineY = ch - pad - Math.round(footerH * 0.62);
    ctx.fillStyle = '#CBD5E1';
    ctx.fillRect(pad, lineY, usableW, 1.5);
    ctx.fillStyle = '#0F172A';
    ctx.font = `700 ${Math.round(cw * 0.028)}px system-ui, "Microsoft YaHei", sans-serif`;
    ctx.fillText(title, pad, ch - pad - Math.round(cw * 0.016));
    ctx.fillStyle = '#64748B';
    ctx.font = `500 ${Math.round(cw * 0.016)}px ui-monospace, monospace`;
    ctx.textAlign = 'right';
    ctx.fillText(subtitle, cw - pad, ch - pad - Math.round(cw * 0.016));
    ctx.textAlign = 'left';
  } else if (templateId === 'travel_grid_6') {
    const headH = Math.round(cw * 0.095);
    ctx.fillStyle = '#1C1917';
    ctx.font = `800 ${Math.round(cw * 0.038)}px Georgia, "Noto Serif SC", serif`;
    ctx.fillText(title, pad, pad + Math.round(cw * 0.036));
    ctx.fillStyle = '#78716C';
    ctx.font = `500 ${Math.round(cw * 0.016)}px ui-monospace, monospace`;
    ctx.fillText(subtitle, pad, pad + Math.round(cw * 0.06));
    ctx.fillStyle = '#1C1917';
    ctx.fillRect(pad, pad + Math.round(cw * 0.072), cw - pad * 2, 2);

    const topY = pad + headH;
    const bodyH = ch - topY - pad;
    const rowH = Math.floor((bodyH - gap * 2) / 3);
    const halfW = Math.floor((cw - pad * 2 - gap) / 2);
    const thirdW = Math.floor((cw - pad * 2 - gap * 2) / 3);
    for (let c = 0; c < 2; c++) {
      drawFramedSlot(pick(c), pad + c * (halfW + gap), topY, halfW, rowH, 5, false);
    }
    for (let c = 0; c < 3; c++) {
      drawFramedSlot(pick(c + 2), pad + c * (thirdW + gap), topY + rowH + gap, thirdW, rowH, 5, false);
    }
    drawFramedSlot(pick(5), pad, topY + (rowH + gap) * 2, cw - pad * 2, rowH, 5, false);
  } else if (templateId === 'lookbook_duo') {
    const leftW = Math.round(cw * 0.54);
    drawCoverImage(ctx, pick(0), 0, 0, leftW, ch, 0);
    const rx = leftW + pad;
    const rw = cw - rx - pad;
    const rh = Math.round(ch * 0.6);
    const ry = Math.round(pad * 1.4);
    drawFramedSlot(pick(1), rx, ry, rw, rh, Math.round(cw * 0.01), true);
    ctx.fillStyle = '#1C1917';
    ctx.font = `700 ${Math.round(cw * 0.03)}px Georgia, "Noto Serif SC", serif`;
    ctx.fillText(title, rx, ry + rh + Math.round(cw * 0.052));
    ctx.fillStyle = '#78716C';
    ctx.font = `500 ${Math.round(cw * 0.016)}px system-ui, sans-serif`;
    ctx.fillText(subtitle, rx, ry + rh + Math.round(cw * 0.082));
  } else {
    // Default: editorial_cover
    const mastH = Math.round(cw * 0.11);
    ctx.fillStyle = '#171717';
    ctx.font = `800 ${Math.round(cw * 0.044)}px Georgia, "Noto Serif SC", serif`;
    ctx.fillText(title, pad, pad + Math.round(cw * 0.042));
    ctx.fillStyle = '#737373';
    ctx.font = `500 ${Math.round(cw * 0.017)}px ui-monospace, monospace`;
    ctx.fillText(subtitle, pad, pad + Math.round(cw * 0.072));

    const topY = pad + mastH;
    const bodyH = ch - topY - pad;
    const mainW = Math.round((cw - pad * 2 - gap) * 0.65);
    const sideW = cw - pad * 2 - gap - mainW;
    const sideH = Math.floor((bodyH - gap) / 2);
    const bPx = Math.round(cw * 0.008);
    drawFramedSlot(pick(0), pad, topY, mainW, bodyH, bPx, true);
    drawFramedSlot(pick(1), pad + mainW + gap, topY, sideW, sideH, bPx, true);
    drawFramedSlot(pick(2), pad + mainW + gap, topY + sideH + gap, sideW, sideH, bPx, true);
  }

  return { width: cw, height: ch };
}
