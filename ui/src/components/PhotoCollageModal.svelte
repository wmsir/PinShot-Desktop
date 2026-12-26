<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import {
    copyEditedPhotoBinary,
    isTauriRuntime,
    photoRawUrl,
    photoThumbUrl,
    pickMultipleImagePaths,
    pickSaveFilePath,
    saveEditedPhotoBinary,
  } from '../lib/api';
  import { modalFocus } from '../lib/uiUtils';
  import type { PhotoSiblingEntry } from '../lib/types';

  interface Props {
    initialPaths: string[];
    siblings: PhotoSiblingEntry[];
    defaultTargetDir: string;
    onClose: () => void;
    onNotify: (msg: string) => void;
  }

  let { initialPaths, siblings, defaultTargetDir, onClose, onNotify }: Props = $props();

  type TemplateId =
    | 'classic_2x2'
    | 'magazine_1_2'
    | 'filmstrip_3'
    | 'polaroid_trio'
    | 'story_poster'
    | 'bento_4'
    | 'minimal_gallery'
    | 'vertical_strip';

  interface SlotRect {
    x: number;
    y: number;
    w: number;
    h: number;
    polaroid?: boolean;
  }

  interface PosterTemplate {
    id: TemplateId;
    label: string;
    desc: string;
    width: number;
    height: number;
    slots: SlotRect[];
    filmstrip?: boolean;
  }

  const TEMPLATES: readonly PosterTemplate[] = [
    {
      id: 'classic_2x2',
      label: '经典四宫格',
      desc: '均衡 2×2 方形拼图',
      width: 1200,
      height: 1200,
      slots: [
        { x: 0, y: 0, w: 0.5, h: 0.5 },
        { x: 0.5, y: 0, w: 0.5, h: 0.5 },
        { x: 0, y: 0.5, w: 0.5, h: 0.5 },
        { x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
      ],
    },
    {
      id: 'magazine_1_2',
      label: '杂志 1+2',
      desc: '左大右双精编版式',
      width: 1440,
      height: 1080,
      slots: [
        { x: 0, y: 0, w: 0.62, h: 1 },
        { x: 0.62, y: 0, w: 0.38, h: 0.5 },
        { x: 0.62, y: 0.5, w: 0.38, h: 0.5 },
      ],
    },
    {
      id: 'filmstrip_3',
      label: '胶片三联',
      desc: '影院级宽幅三联画廊',
      width: 1600,
      height: 900,
      filmstrip: true,
      slots: [
        { x: 0, y: 0, w: 1 / 3, h: 1 },
        { x: 1 / 3, y: 0, w: 1 / 3, h: 1 },
        { x: 2 / 3, y: 0, w: 1 / 3, h: 1 },
      ],
    },
    {
      id: 'polaroid_trio',
      label: '拍立得三图',
      desc: '相纸留白质感三联卡',
      width: 1440,
      height: 1080,
      slots: [
        { x: 0, y: 0.04, w: 1 / 3, h: 0.92, polaroid: true },
        { x: 1 / 3, y: 0, w: 1 / 3, h: 0.92, polaroid: true },
        { x: 2 / 3, y: 0.04, w: 1 / 3, h: 0.92, polaroid: true },
      ],
    },
    {
      id: 'story_poster',
      label: '竖屏海报 9:16',
      desc: '适配社交动态竖版故事',
      width: 1080,
      height: 1920,
      slots: [
        { x: 0, y: 0, w: 1, h: 0.54 },
        { x: 0, y: 0.54, w: 0.5, h: 0.46 },
        { x: 0.5, y: 0.54, w: 0.5, h: 0.46 },
      ],
    },
    {
      id: 'bento_4',
      label: '便当四卡',
      desc: '现代错落卡片网格',
      width: 1440,
      height: 1080,
      slots: [
        { x: 0, y: 0, w: 0.58, h: 0.58 },
        { x: 0.58, y: 0, w: 0.42, h: 0.4 },
        { x: 0, y: 0.58, w: 0.42, h: 0.42 },
        { x: 0.42, y: 0.4, w: 0.58, h: 0.6 },
      ],
    },
    {
      id: 'minimal_gallery',
      label: '极简画廊',
      desc: '大留白艺术双联展陈',
      width: 1440,
      height: 1080,
      slots: [
        { x: 0.04, y: 0.06, w: 0.44, h: 0.88 },
        { x: 0.52, y: 0.06, w: 0.44, h: 0.88 },
      ],
    },
    {
      id: 'vertical_strip',
      label: '长图竖拼',
      desc: '纵向四图故事长卷',
      width: 1080,
      height: 1920,
      slots: [
        { x: 0, y: 0, w: 1, h: 0.25 },
        { x: 0, y: 0.25, w: 1, h: 0.25 },
        { x: 0, y: 0.5, w: 1, h: 0.25 },
        { x: 0, y: 0.75, w: 1, h: 0.25 },
      ],
    },
  ];

  interface BgPreset {
    id: string;
    label: string;
    type: 'solid' | 'gradient';
    c1: string;
    c2?: string;
    textColor: string;
    subColor: string;
  }

  const BG_PRESETS: readonly BgPreset[] = [
    { id: 'white', label: '纯白', type: 'solid', c1: '#FFFFFF', textColor: '#111827', subColor: '#64748B' },
    { id: 'cream', label: '暖米', type: 'solid', c1: '#FAF5EE', textColor: '#292524', subColor: '#78716C' },
    { id: 'mist', label: '浅灰', type: 'solid', c1: '#EEF2F7', textColor: '#1E293B', subColor: '#64748B' },
    { id: 'night', label: '暗夜', type: 'solid', c1: '#0F172A', textColor: '#F8FAFC', subColor: '#94A3B8' },
    { id: 'sunset', label: '霞光', type: 'gradient', c1: '#FFEDD5', c2: '#FCE7F3', textColor: '#431407', subColor: '#9A3412' },
    { id: 'ocean', label: '海韵', type: 'gradient', c1: '#0F172A', c2: '#1D4ED8', textColor: '#F8FAFC', subColor: '#BFDBFE' },
    { id: 'aurora', label: '极光', type: 'gradient', c1: '#064E3B', c2: '#1E3A8A', textColor: '#ECFDF5', subColor: '#A7F3D0' },
  ];

  interface CollagePhotoItem {
    id: string;
    path: string;
    fileName: string;
    thumbToken: string;
    previewSrc: string;
  }

  function fileNameFromPath(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  function buildPhotoSrc(path: string, thumbToken: string): string {
    if (thumbToken) return photoRawUrl(thumbToken);
    if (isTauriRuntime()) {
      try {
        return convertFileSrc(path);
      } catch {
        return '';
      }
    }
    return '';
  }

  function buildInitialPhotos(): CollagePhotoItem[] {
    const siblingByPath = new Map(siblings.map((s) => [s.path, s]));
    const out: CollagePhotoItem[] = [];
    const seen = new Set<string>();
    const seedPaths =
      initialPaths.length > 0 ? initialPaths : siblings.slice(0, 4).map((s) => s.path);

    for (const p of seedPaths) {
      if (seen.has(p)) continue;
      seen.add(p);
      const sib = siblingByPath.get(p);
      const token = sib?.thumbToken ?? '';
      out.push({
        id: `slot_${out.length}_${p}`,
        path: p,
        fileName: sib?.fileName ?? fileNameFromPath(p),
        thumbToken: token,
        previewSrc: buildPhotoSrc(p, token),
      });
    }
    // Fill up to 4 initial photos from siblings for immediate rich preview
    for (const s of siblings) {
      if (out.length >= 4) break;
      if (seen.has(s.path)) continue;
      seen.add(s.path);
      out.push({
        id: `slot_${out.length}_${s.path}`,
        path: s.path,
        fileName: s.fileName,
        thumbToken: s.thumbToken,
        previewSrc: buildPhotoSrc(s.path, s.thumbToken),
      });
    }
    return out;
  }

  let photos = $state<CollagePhotoItem[]>(buildInitialPhotos());
  let templateId = $state<TemplateId>('classic_2x2');
  let bgId = $state('white');
  let gapPx = $state(20);
  let cornerRadius = $state(16);
  let posterFrameEnabled = $state(false);
  let posterOuterPad = $state(28);
  let posterOuterRadius = $state(28);
  let posterFrameBg = $state('#E2E8F0');
  let posterTitle = $state('');
  let posterSubtitle = $state('');
  let exportFormat = $state<'png' | 'jpeg'>('png');
  let selectedSwapIndex = $state<number | null>(null);
  let dragSourceIndex = $state<number | null>(null);
  let busy = $state(false);
  let errorMsg = $state('');
  let previewCanvasEl = $state<HTMLCanvasElement | null>(null);
  let imageLoadRevision = $state(0);

  const loadedImages = new Map<string, HTMLImageElement>();

  const activeTemplate = $derived(
    TEMPLATES.find((t) => t.id === templateId) ?? TEMPLATES[0]
  );
  const activeBg = $derived(BG_PRESETS.find((b) => b.id === bgId) ?? BG_PRESETS[0]);

  function ensureImagesLoaded(list: CollagePhotoItem[]): void {
    for (const item of list) {
      if (!item.previewSrc || loadedImages.has(item.path)) continue;
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => {
        loadedImages.set(item.path, img);
        imageLoadRevision += 1;
      };
      img.onerror = () => {
        if (item.thumbToken && img.src !== photoThumbUrl(item.thumbToken)) {
          img.src = photoThumbUrl(item.thumbToken);
        }
      };
      img.src = item.previewSrc;
    }
  }

  function roundedRectPath(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    r: number
  ): void {
    const cr = Math.max(0, Math.min(r, Math.min(w, h) / 2));
    ctx.beginPath();
    ctx.moveTo(x + cr, y);
    ctx.arcTo(x + w, y, x + w, y + h, cr);
    ctx.arcTo(x + w, y + h, x, y + h, cr);
    ctx.arcTo(x, y + h, x, y, cr);
    ctx.arcTo(x, y, x + w, y, cr);
    ctx.closePath();
  }

  function drawCoverImage(
    ctx: CanvasRenderingContext2D,
    img: HTMLImageElement,
    x: number,
    y: number,
    w: number,
    h: number
  ): void {
    const iw = img.naturalWidth || 1;
    const ih = img.naturalHeight || 1;
    const scale = Math.max(w / iw, h / ih);
    const dw = iw * scale;
    const dh = ih * scale;
    const dx = x + (w - dw) / 2;
    const dy = y + (h - dh) / 2;
    ctx.drawImage(img, dx, dy, dw, dh);
  }

  function renderCollageToSurface(targetCanvas: HTMLCanvasElement, scale = 1): void {
    const tpl = activeTemplate;
    const bg = activeBg;
    const W = Math.round(tpl.width * scale);
    const H = Math.round(tpl.height * scale);
    targetCanvas.width = W;
    targetCanvas.height = H;
    const ctx = targetCanvas.getContext('2d');
    if (!ctx) return;

    // 1. Optional Rounded Poster Outer Frame wrapper + Background fill
    const framePad = posterFrameEnabled ? Math.round(posterOuterPad * scale) : 0;
    const frameRad = posterFrameEnabled ? Math.round(posterOuterRadius * scale) : 0;
    if (posterFrameEnabled && framePad > 0) {
      ctx.fillStyle = posterFrameBg;
      ctx.fillRect(0, 0, W, H);
      ctx.save();
      ctx.shadowColor = 'rgba(15, 23, 42, 0.22)';
      ctx.shadowBlur = Math.round(28 * scale);
      ctx.shadowOffsetY = Math.round(10 * scale);
      roundedRectPath(ctx, framePad, framePad, W - framePad * 2, H - framePad * 2, frameRad);
      ctx.fillStyle = bg.c1;
      ctx.fill();
      ctx.restore();

      ctx.save();
      roundedRectPath(ctx, framePad, framePad, W - framePad * 2, H - framePad * 2, frameRad);
      ctx.clip();
    }

    if (bg.type === 'gradient' && bg.c2) {
      const grad = ctx.createLinearGradient(0, 0, W, H);
      grad.addColorStop(0, bg.c1);
      grad.addColorStop(1, bg.c2);
      ctx.fillStyle = grad;
    } else {
      ctx.fillStyle = bg.c1;
    }
    ctx.fillRect(0, 0, W, H);

    // 2. Optional poster header typography band
    const hasTitle = posterTitle.trim().length > 0;
    const hasSub = posterSubtitle.trim().length > 0;
    const headerH = hasTitle || hasSub ? Math.round((hasTitle && hasSub ? 148 : 98) * scale) : 0;
    const outerPad = Math.round(Math.max(24, gapPx * 1.4) * scale);
    const filmRail = tpl.filmstrip ? Math.round(44 * scale) : 0;

    if (headerH > 0) {
      ctx.save();
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      if (hasTitle) {
        ctx.fillStyle = bg.textColor;
        ctx.font = `700 ${Math.round(44 * scale)}px "PingFang SC", "Microsoft YaHei UI", sans-serif`;
        ctx.fillText(
          posterTitle.trim(),
          W / 2,
          outerPad * 0.55 + (hasSub ? Math.round(42 * scale) : headerH * 0.48),
          W - outerPad * 2
        );
      }
      if (hasSub) {
        ctx.fillStyle = bg.subColor;
        ctx.font = `500 ${Math.round(22 * scale)}px "PingFang SC", "Microsoft YaHei UI", sans-serif`;
        ctx.fillText(
          posterSubtitle.trim(),
          W / 2,
          outerPad * 0.55 + (hasTitle ? Math.round(98 * scale) : headerH * 0.48),
          W - outerPad * 2
        );
      }
      ctx.restore();
    }

    // Optional filmstrip perforations
    if (tpl.filmstrip) {
      ctx.fillStyle = bg.id === 'night' ? '#020617' : '#111827';
      ctx.fillRect(0, headerH, W, H - headerH);
      ctx.fillStyle = 'rgba(248, 250, 252, 0.22)';
      const holeW = Math.round(22 * scale);
      const holeH = Math.round(14 * scale);
      const step = Math.round(46 * scale);
      for (let hx = Math.round(18 * scale); hx < W - holeW; hx += step) {
        roundedRectPath(ctx, hx, headerH + Math.round(14 * scale), holeW, holeH, 3 * scale);
        ctx.fill();
        roundedRectPath(ctx, hx, H - Math.round(28 * scale), holeW, holeH, 3 * scale);
        ctx.fill();
      }
    }

    // 3. Draw photo slots
    const contentX = outerPad + framePad;
    const contentY = outerPad + framePad + headerH + filmRail;
    const contentW = Math.max(10, W - (outerPad + framePad) * 2);
    const contentH = Math.max(10, H - (outerPad + framePad) * 2 - headerH - filmRail * 2);
    const halfGap = (gapPx * scale) / 2;
    const rad = cornerRadius * scale;

    tpl.slots.forEach((slot, idx) => {
      const rx = contentX + slot.x * contentW + halfGap;
      const ry = contentY + slot.y * contentH + halfGap;
      const rw = Math.max(12, slot.w * contentW - halfGap * 2);
      const rh = Math.max(12, slot.h * contentH - halfGap * 2);

      let imgX = rx;
      let imgY = ry;
      let imgW = rw;
      let imgH = rh;

      if (slot.polaroid) {
        const framePad = Math.round(16 * scale);
        const lipH = Math.round(62 * scale);
        ctx.save();
        ctx.shadowColor = 'rgba(15, 23, 42, 0.18)';
        ctx.shadowBlur = Math.round(18 * scale);
        ctx.shadowOffsetY = Math.round(6 * scale);
        roundedRectPath(ctx, rx, ry, rw, rh, Math.max(4 * scale, rad * 0.5));
        ctx.fillStyle = '#FFFFFF';
        ctx.fill();
        ctx.restore();

        imgX = rx + framePad;
        imgY = ry + framePad;
        imgW = Math.max(10, rw - framePad * 2);
        imgH = Math.max(10, rh - framePad - lipH);
      }

      const photo = photos[idx];
      const loaded = photo ? loadedImages.get(photo.path) : undefined;

      ctx.save();
      roundedRectPath(ctx, imgX, imgY, imgW, imgH, slot.polaroid ? Math.round(4 * scale) : rad);
      ctx.clip();

      if (loaded) {
        drawCoverImage(ctx, loaded, imgX, imgY, imgW, imgH);
      } else {
        ctx.fillStyle = bg.id === 'night' ? '#1E293B' : '#E2E8F0';
        ctx.fillRect(imgX, imgY, imgW, imgH);
        ctx.fillStyle = bg.id === 'night' ? '#94A3B8' : '#64748B';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.font = `600 ${Math.round(24 * scale)}px "PingFang SC", sans-serif`;
        ctx.fillText(
          photo ? photo.fileName : `空位 ${idx + 1}`,
          imgX + imgW / 2,
          imgY + imgH / 2,
          imgW - 24 * scale
        );
      }
      ctx.restore();

      // Highlight selected swap slot in preview only (scale < 1)
      if (scale < 0.99 && selectedSwapIndex === idx) {
        ctx.save();
        roundedRectPath(ctx, rx, ry, rw, rh, rad);
        ctx.strokeStyle = '#0F62FE';
        ctx.lineWidth = Math.max(2, 4 * scale);
        ctx.stroke();
        ctx.restore();
      }
    });

    if (posterFrameEnabled && framePad > 0) {
      ctx.restore();
      ctx.save();
      roundedRectPath(ctx, framePad, framePad, W - framePad * 2, H - framePad * 2, frameRad);
      ctx.strokeStyle = 'rgba(15, 23, 42, 0.14)';
      ctx.lineWidth = Math.max(1, 2 * scale);
      ctx.stroke();
      ctx.restore();
    }
  }

  $effect(() => {
    ensureImagesLoaded(photos);
    void activeTemplate;
    void activeBg;
    void gapPx;
    void cornerRadius;
    void posterFrameEnabled;
    void posterOuterPad;
    void posterOuterRadius;
    void posterFrameBg;
    void posterTitle;
    void posterSubtitle;
    void selectedSwapIndex;
    void imageLoadRevision;
    if (!previewCanvasEl) return;
    const previewScale = Math.min(0.45, 520 / Math.max(activeTemplate.width, activeTemplate.height));
    renderCollageToSurface(previewCanvasEl, previewScale);
  });

  function swapPhotos(indexA: number, indexB: number): void {
    if (indexA === indexB || indexA < 0 || indexB < 0) return;
    if (indexA >= photos.length || indexB >= photos.length) return;
    const next = [...photos];
    const tmp = next[indexA];
    next[indexA] = next[indexB];
    next[indexB] = tmp;
    photos = next;
    selectedSwapIndex = null;
  }

  function handleSlotClick(idx: number): void {
    if (selectedSwapIndex === null) {
      selectedSwapIndex = idx;
    } else if (selectedSwapIndex === idx) {
      selectedSwapIndex = null;
    } else {
      swapPhotos(selectedSwapIndex, idx);
    }
  }

  function removePhotoAt(idx: number): void {
    photos = photos.filter((_, i) => i !== idx);
    selectedSwapIndex = null;
  }

  async function handleAddPhotos(): Promise<void> {
    const picked = await pickMultipleImagePaths('选择要加入自由拼图的照片');
    if (picked.length === 0) return;
    const siblingByPath = new Map(siblings.map((s) => [s.path, s]));
    const existing = new Set(photos.map((p) => p.path));
    const additions: CollagePhotoItem[] = [];
    for (const p of picked) {
      if (existing.has(p)) continue;
      const sib = siblingByPath.get(p);
      const token = sib?.thumbToken ?? '';
      additions.push({
        id: `slot_${Date.now()}_${additions.length}_${p}`,
        path: p,
        fileName: sib?.fileName ?? fileNameFromPath(p),
        thumbToken: token,
        previewSrc: buildPhotoSrc(p, token),
      });
    }
    if (additions.length > 0) {
      photos = [...photos, ...additions];
    }
  }

  function exportFullRgba(): { rgba: Uint8Array; width: number; height: number } | null {
    const offscreen = document.createElement('canvas');
    renderCollageToSurface(offscreen, 1);
    const ctx = offscreen.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    const imgData = ctx.getImageData(0, 0, offscreen.width, offscreen.height);
    const w = offscreen.width;
    const h = offscreen.height;
    offscreen.width = 0;
    offscreen.height = 0;
    return {
      rgba: new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength),
      width: w,
      height: h,
    };
  }

  async function handleCopyCollage(): Promise<void> {
    if (photos.length === 0) {
      errorMsg = '请至少添加 1 张照片再复制拼图';
      return;
    }
    busy = true;
    errorMsg = '';
    try {
      const rendered = exportFullRgba();
      if (!rendered) throw new Error('生成拼图图像失败');
      await copyEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
      });
      onNotify(`已复制高清拼图 (${rendered.width}×${rendered.height})`);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  async function handleSaveCollage(): Promise<void> {
    if (photos.length === 0) {
      errorMsg = '请至少添加 1 张照片再保存拼图';
      return;
    }
    busy = true;
    errorMsg = '';
    try {
      const rendered = exportFullRgba();
      if (!rendered) throw new Error('生成拼图图像失败');
      const ext = exportFormat === 'jpeg' ? 'jpg' : 'png';
      const defaultFile = defaultTargetDir
        ? `${defaultTargetDir.replace(/[\\/]+$/, '')}/PinShot_Poster_${Date.now()}.${ext}`
        : `PinShot_Poster_${Date.now()}.${ext}`;
      const picked = await pickSaveFilePath(
        defaultFile,
        exportFormat === 'jpeg' ? 'JPEG 图像' : 'PNG 图像',
        [ext]
      );
      if (!picked && isTauriRuntime()) {
        busy = false;
        return;
      }
      const saved = await saveEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
        format: exportFormat,
        quality: 94,
        targetPath: picked,
        title: posterTitle.trim() || activeTemplate.label,
        saveToHistory: true,
      });
      onNotify(`拼图海报已保存：${saved}`);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }
</script>

<div
  class="pc-backdrop studio-modal-scrim"
  role="dialog"
  aria-modal="true"
  aria-label="自由拼图与海报工坊"
  tabindex="-1"
  use:modalFocus
  onclick={(e) => {
    if (e.target === e.currentTarget && !busy) onClose();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && !busy) onClose();
  }}
>
  <div class="pc-modal studio-modal-card">
    <header class="pc-head">
      <div class="pc-head-title">
        <Icon name="grid" size={18} />
        <div>
          <h2>自由拼图与海报工坊</h2>
          <p>8 套精选海报与画廊版式 · 点击或拖拽槽位即时互换照片位置</p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        disabled={busy}
        aria-label="关闭自由拼图工坊"
        onclick={onClose}
      >
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="pc-body">
      <!-- Left Live Preview Stage -->
      <section class="pc-stage-col">
        <div class="pc-stage-wrap">
          <canvas
            bind:this={previewCanvasEl}
            class="pc-preview-surface"
            aria-label="拼图海报实时预览"
          ></canvas>
        </div>

        <!-- Draggable Photo Slot Reorder Strip -->
        <div class="pc-slot-bar">
          <div class="pc-slot-bar-head">
            <span>照片顺序（共 {photos.length} 张 · 点两张或拖拽互换）</span>
            <button
              type="button"
              class="btn btn-sm btn-soft"
              disabled={busy}
              aria-label="从电脑添加更多照片到拼图"
              onclick={handleAddPhotos}
            >
              <Icon name="plus" size={12} />
              添加照片
            </button>
          </div>
          <div class="pc-slots">
            {#each photos as item, idx (item.id)}
              <div
                class="pc-slot-chip"
                class:selected={selectedSwapIndex === idx}
                draggable="true"
                role="group"
                aria-label={`槽位 ${idx + 1} ${item.fileName}`}
                ondragstart={() => (dragSourceIndex = idx)}
                ondragover={(e) => e.preventDefault()}
                ondrop={(e) => {
                  e.preventDefault();
                  if (dragSourceIndex !== null) {
                    swapPhotos(dragSourceIndex, idx);
                    dragSourceIndex = null;
                  }
                }}
              >
                <button
                  type="button"
                  class="pc-slot-main"
                  aria-label={`选择或互换第 ${idx + 1} 张照片 ${item.fileName}`}
                  onclick={() => handleSlotClick(idx)}
                >
                  <span class="pc-slot-num mono">{idx + 1}</span>
                  <span class="pc-slot-name" title={item.fileName}>{item.fileName}</span>
                </button>
                <button
                  type="button"
                  class="pc-slot-del"
                  aria-label={`移出照片 ${item.fileName}`}
                  onclick={() => removePhotoAt(idx)}
                >
                  <Icon name="x" size={11} />
                </button>
              </div>
            {/each}
          </div>
        </div>
      </section>

      <!-- Right Controls Panel -->
      <aside class="pc-controls">
        <section class="pc-group">
          <div class="pc-label">精选海报模板</div>
          <div class="pc-tpl-grid">
            {#each TEMPLATES as tpl (tpl.id)}
              <button
                type="button"
                class="pc-tpl-btn"
                class:active={templateId === tpl.id}
                title={tpl.desc}
                aria-label={`切换拼图模板：${tpl.label}`}
                onclick={() => (templateId = tpl.id)}
              >
                <strong>{tpl.label}</strong>
                <span>{tpl.slots.length} 图</span>
              </button>
            {/each}
          </div>
        </section>

        <section class="pc-group">
          <div class="pc-label">海报标题与副标题（可选）</div>
          <input
            type="text"
            class="pc-input"
            bind:value={posterTitle}
            placeholder="主标题（例如：春日纪行 · 2026）"
            aria-label="输入海报主标题"
          />
          <input
            type="text"
            class="pc-input"
            bind:value={posterSubtitle}
            placeholder="副标题（例如：记录此刻光影与故事）"
            aria-label="输入海报副标题"
          />
        </section>

        <section class="pc-group">
          <div class="pc-label">画布背景配色</div>
          <div class="pc-bg-row">
            {#each BG_PRESETS as bg (bg.id)}
              <button
                type="button"
                class="pc-bg-chip"
                class:active={bgId === bg.id}
                aria-label={`设置拼图背景：${bg.label}`}
                onclick={() => (bgId = bg.id)}
              >
                <span
                  class="pc-bg-swatch"
                  style:background={bg.type === 'gradient'
                    ? `linear-gradient(135deg, ${bg.c1}, ${bg.c2})`
                    : bg.c1}
                ></span>
                {bg.label}
              </button>
            {/each}
          </div>
        </section>

        <section class="pc-group">
          <label class="pc-slider">
            <span>画面间距：<strong class="mono">{gapPx} px</strong></span>
            <input
              type="range"
              min="0"
              max="48"
              step="2"
              bind:value={gapPx}
              aria-label="调整拼图槽位间距"
            />
          </label>
          <label class="pc-slider">
            <span>圆角弧度：<strong class="mono">{cornerRadius} px</strong></span>
            <input
              type="range"
              min="0"
              max="40"
              step="2"
              bind:value={cornerRadius}
              aria-label="调整拼图卡片圆角"
            />
          </label>
          <label class="pc-check">
            <input
              type="checkbox"
              bind:checked={posterFrameEnabled}
              aria-label="开启圆角海报立体外画框"
            />
            <span>圆角海报外画框</span>
          </label>
          {#if posterFrameEnabled}
            <label class="pc-slider">
              <span>外框边距：<strong class="mono">{posterOuterPad} px</strong></span>
              <input
                type="range"
                min="8"
                max="72"
                step="4"
                bind:value={posterOuterPad}
                aria-label="调整圆角海报外框留白边距"
              />
            </label>
            <label class="pc-slider">
              <span>外框圆角：<strong class="mono">{posterOuterRadius} px</strong></span>
              <input
                type="range"
                min="0"
                max="48"
                step="2"
                bind:value={posterOuterRadius}
                aria-label="调整圆角海报外框圆角弧度"
              />
            </label>
            <label class="pc-slider">
              <span>外框衬底色</span>
              <input
                type="color"
                class="pc-color"
                bind:value={posterFrameBg}
                aria-label="选择圆角海报外框衬底颜色"
              />
            </label>
          {/if}
        </section>

        <section class="pc-group">
          <div class="pc-label">导出格式</div>
          <div class="pc-fmt-row">
            <button
              type="button"
              class="pc-fmt-chip mono"
              class:active={exportFormat === 'png'}
              aria-label="以无损 PNG 格式导出拼图"
              onclick={() => (exportFormat = 'png')}
            >
              PNG 高清无损
            </button>
            <button
              type="button"
              class="pc-fmt-chip mono"
              class:active={exportFormat === 'jpeg'}
              aria-label="以轻巧 JPG 格式导出拼图"
              onclick={() => (exportFormat = 'jpeg')}
            >
              JPG 轻巧分享
            </button>
          </div>
        </section>

        {#if errorMsg}
          <div class="pc-error">{errorMsg}</div>
        {/if}
      </aside>
    </div>

    <footer class="pc-foot">
      <span class="pc-foot-info mono">
        输出尺寸 {activeTemplate.width} × {activeTemplate.height} px
      </span>
      <div class="pc-foot-acts">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy}
          aria-label="关闭拼图工坊"
          onclick={onClose}
        >
          关闭
        </button>
        <button
          type="button"
          class="btn btn-soft"
          disabled={busy || photos.length === 0}
          aria-label="复制当前拼图海报到剪贴板"
          onclick={handleCopyCollage}
        >
          <Icon name="copy" size={14} />
          复制拼图
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || photos.length === 0}
          aria-label="保存当前拼图海报到本地文件"
          onclick={handleSaveCollage}
        >
          {#if busy}
            <Icon name="loader" size={14} />
            正在导出…
          {:else}
            <Icon name="save" size={14} />
            保存拼图
          {/if}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .pc-backdrop {
    z-index: 128;
  }

  .pc-modal {
    width: min(980px, 100%);
    max-height: min(740px, 92vh);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .pc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pc-head-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .pc-head-title h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }

  .pc-head-title p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pc-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr 310px;
    overflow: hidden;
  }

  .pc-stage-col {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-stage);
    border-inline-end: 1px solid var(--border-subtle);
  }

  .pc-stage-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    overflow: hidden;
  }

  .pc-preview-surface {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: var(--radius-sm);
    box-shadow: var(--shadow-md);
  }

  .pc-slot-bar {
    padding: 10px 14px;
    background: var(--bg-card);
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pc-slot-bar-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pc-slots {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 76px;
    overflow-y: auto;
  }

  .pc-slot-chip {
    display: inline-flex;
    align-items: center;
    border-radius: var(--radius-xs);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    max-width: 170px;
    overflow: hidden;
  }

  .pc-slot-chip.selected {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .pc-slot-main {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 7px;
    font-size: 11.5px;
    min-width: 0;
  }

  .pc-slot-num {
    font-size: 10px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .pc-slot-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pc-slot-del {
    padding: 4px 5px;
    color: var(--text-muted);
  }

  .pc-slot-del:hover {
    color: var(--status-danger);
  }

  .pc-controls {
    overflow-y: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    background: var(--bg-card);
  }

  .pc-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pc-label {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-secondary);
  }

  .pc-tpl-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .pc-tpl-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    text-align: left;
  }

  .pc-tpl-btn strong {
    font-size: 12px;
    color: var(--text-primary);
  }

  .pc-tpl-btn span {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .pc-tpl-btn.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
  }

  .pc-tpl-btn.active strong {
    color: var(--brand-text);
  }

  .pc-input {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pc-bg-row,
  .pc-fmt-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pc-bg-chip,
  .pc-fmt-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 9px;
    border-radius: var(--radius-xs);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .pc-bg-chip.active,
  .pc-fmt-chip.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .pc-bg-swatch {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid var(--border-strong);
  }

  .pc-slider {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pc-check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    cursor: pointer;
  }

  .pc-color {
    width: 100%;
    height: 30px;
    padding: 2px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
  }

  .pc-error {
    padding: 8px 10px;
    border-radius: var(--radius-xs);
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
  }

  .pc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 18px;
    border-top: 1px solid var(--border-subtle);
  }

  .pc-foot-info {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pc-foot-acts {
    display: inline-flex;
    gap: 8px;
  }

  @media (max-width: 780px) {
    .pc-body {
      grid-template-columns: 1fr;
    }
    .pc-stage-col {
      min-height: 260px;
      border-inline-end: none;
      border-bottom: 1px solid var(--border-subtle);
    }
  }
</style>
