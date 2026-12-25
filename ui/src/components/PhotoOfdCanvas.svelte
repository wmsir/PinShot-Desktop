<script lang="ts">
  import Icon from './Icon.svelte';
  import { pickSaveFilePath, saveEditedPhotoBinary } from '../lib/api';
  import type { OfdDocumentData, OfdPageData } from '../lib/types';

  interface Props {
    documentData: OfdDocumentData;
    fileName: string;
    onNotify: (msg: string) => void;
  }

  let { documentData, fileName, onNotify }: Props = $props();

  let pageIndex = $state(0);
  let zoomPct = $state(100);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let exporting = $state(false);

  const totalPages = $derived(Math.max(1, documentData.pages.length));
  const activePage = $derived<OfdPageData | null>(
    documentData.pages[Math.min(pageIndex, totalPages - 1)] ?? null
  );

  $effect(() => {
    // Reset to first page when switching OFD document
    if (documentData) {
      pageIndex = 0;
    }
  });

  async function renderOfdPage(page: OfdPageData, canvas: HTMLCanvasElement, scalePxPerMm: number): Promise<void> {
    const w = Math.max(320, Math.round(page.widthMm * scalePxPerMm));
    const h = Math.max(240, Math.round(page.heightMm * scalePxPerMm));
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    ctx.fillStyle = '#FFFFFF';
    ctx.fillRect(0, 0, w, h);

    // Draw embedded raster images & red invoice stamps first
    for (const imgPlacement of page.images) {
      await new Promise<void>((resolve) => {
        const img = new Image();
        img.onload = () => {
          ctx.drawImage(
            img,
            imgPlacement.xMm * scalePxPerMm,
            imgPlacement.yMm * scalePxPerMm,
            imgPlacement.wMm * scalePxPerMm,
            imgPlacement.hMm * scalePxPerMm
          );
          resolve();
        };
        img.onerror = () => resolve();
        img.src = imgPlacement.dataUrl;
      });
    }

    // Draw vector invoice borders & table dividers
    for (const ln of page.lines) {
      ctx.save();
      ctx.strokeStyle = ln.color || '#991B1B';
      ctx.lineWidth = Math.max(1, ln.lineWidthMm * scalePxPerMm);
      ctx.beginPath();
      ctx.moveTo(ln.x1Mm * scalePxPerMm, ln.y1Mm * scalePxPerMm);
      ctx.lineTo(ln.x2Mm * scalePxPerMm, ln.y2Mm * scalePxPerMm);
      ctx.stroke();
      ctx.restore();
    }

    // Draw crisp typography text runs
    for (const tr of page.texts) {
      ctx.save();
      const fontPx = Math.max(10, Math.round(tr.sizeMm * scalePxPerMm));
      ctx.fillStyle = tr.color || '#111827';
      ctx.font = `500 ${fontPx}px "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC", sans-serif`;
      ctx.textBaseline = 'alphabetic';
      ctx.fillText(tr.text, tr.xMm * scalePxPerMm, tr.yMm * scalePxPerMm);
      ctx.restore();
    }
  }

  $effect(() => {
    const page = activePage;
    const cv = canvasEl;
    const scale = (4.5 * zoomPct) / 100;
    if (page && cv) {
      void renderOfdPage(page, cv, scale);
    }
  });

  async function handleExportPageAsImage(fmt: 'png' | 'pdf'): Promise<void> {
    if (!activePage || exporting) return;
    exporting = true;
    try {
      const stem = fileName.replace(/\.ofd$/i, '');
      const ext = fmt === 'pdf' ? 'pdf' : 'png';
      const target = await pickSaveFilePath(
        `${stem}_p${pageIndex + 1}.${ext}`,
        fmt === 'pdf' ? 'PDF 文档' : 'PNG 图片',
        [ext]
      );
      if (!target) return;
      const off = document.createElement('canvas');
      await renderOfdPage(activePage, off, 6.0);
      const ctx = off.getContext('2d', { willReadFrequently: true });
      if (!ctx) return;
      const imgData = ctx.getImageData(0, 0, off.width, off.height);
      const saved = await saveEditedPhotoBinary({
        rgbaBytes: new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength),
        width: off.width,
        height: off.height,
        format: fmt,
        quality: 94,
        targetPath: target,
        overwriteOriginal: false,
        sourcePath: null,
        title: `${stem} 第${pageIndex + 1}页`,
        saveToHistory: false,
      });
      off.width = 0;
      off.height = 0;
      onNotify(`OFD 页面已导出：${saved}`);
    } catch (err) {
      onNotify(`导出失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      exporting = false;
    }
  }
</script>

<div class="ofd-wrap">
  <div class="ofd-bar no-print" role="toolbar" tabindex="-1" aria-label="OFD 版式文档控制栏">
    <div class="ofd-meta">
      <span class="ofd-tag">OFD 电子发票 / 版式文档</span>
      {#if documentData.title}
        <strong>{documentData.title}</strong>
      {/if}
      {#if documentData.creator}
        <span class="ofd-sub">签发：{documentData.creator}</span>
      {/if}
    </div>

    <div class="ofd-controls">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={pageIndex <= 0}
        aria-label="上一页"
        onclick={() => (pageIndex = Math.max(0, pageIndex - 1))}
      >
        上一页
      </button>
      <span class="ofd-page-num mono">{pageIndex + 1} / {totalPages}</span>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={pageIndex >= totalPages - 1}
        aria-label="下一页"
        onclick={() => (pageIndex = Math.min(totalPages - 1, pageIndex + 1))}
      >
        下一页
      </button>

      <span class="ofd-sep"></span>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="缩小页面"
        onclick={() => (zoomPct = Math.max(50, zoomPct - 15))}
      >
        −
      </button>
      <span class="ofd-page-num mono">{zoomPct}%</span>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="放大页面"
        onclick={() => (zoomPct = Math.min(250, zoomPct + 15))}
      >
        +
      </button>

      <span class="ofd-sep"></span>

      <button
        type="button"
        class="btn btn-sm btn-soft"
        disabled={exporting}
        aria-label="将当前 OFD 页转为高清 PNG 图片"
        onclick={() => void handleExportPageAsImage('png')}
      >
        <Icon name="image" size={13} />
        转存 PNG
      </button>
      <button
        type="button"
        class="btn btn-sm btn-soft"
        disabled={exporting}
        aria-label="将当前 OFD 页转为 PDF 文件"
        onclick={() => void handleExportPageAsImage('pdf')}
      >
        <Icon name="save" size={13} />
        转为 PDF
      </button>
      <button
        type="button"
        class="btn btn-sm btn-primary"
        aria-label="打印当前 OFD 文档"
        onclick={() => window.print()}
      >
        <Icon name="file-text" size={13} />
        打印
      </button>
    </div>
  </div>

  <div class="ofd-stage">
    <canvas bind:this={canvasEl} class="ofd-canvas" aria-label="OFD 版式文档渲染页"></canvas>
  </div>
</div>

<style>
  .ofd-wrap {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .ofd-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 8px 16px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .ofd-meta,
  .ofd-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 12.5px;
  }

  .ofd-tag {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(16, 185, 129, 0.16);
    color: #34d399;
  }

  .ofd-sub {
    color: var(--text-muted);
    font-size: 12px;
  }

  .ofd-page-num {
    min-width: 48px;
    text-align: center;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .ofd-sep {
    width: 1px;
    height: 18px;
    background: var(--border-subtle);
  }

  .ofd-stage {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 24px;
  }

  .ofd-canvas {
    background: #ffffff;
    border-radius: 6px;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.42);
    max-width: none;
  }
</style>
