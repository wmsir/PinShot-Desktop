<script lang="ts">
  import Icon from './Icon.svelte';
  import { copyTextToClipboard } from '../lib/api';
  import {
    computeImageHistogram,
    formatExifSummaryText,
    formatTimestampLocal,
  } from '../lib/photoViewer';
  import { formatFileSize, type PhotoEditorSession } from '../lib/types';

  interface Props {
    session: PhotoEditorSession;
    sourceImage: HTMLImageElement | null;
    currentWidth: number;
    currentHeight: number;
    onClose: () => void;
    onRevealInFolder: () => void;
    onExportCleanNoExif: () => void;
    onNotify: (msg: string) => void;
  }

  let {
    session,
    sourceImage,
    currentWidth,
    currentHeight,
    onClose,
    onRevealInFolder,
    onExportCleanNoExif,
    onNotify,
  }: Props = $props();

  let histCanvasEl = $state<HTMLCanvasElement | null>(null);
  let histMode = $state<'rgb' | 'luma'>('rgb');

  const megapixels = $derived(
    ((Math.max(1, session.originalWidth) * Math.max(1, session.originalHeight)) / 1_000_000).toFixed(2)
  );
  const aspectLabel = $derived.by(() => {
    const w = Math.max(1, session.originalWidth || currentWidth);
    const h = Math.max(1, session.originalHeight || currentHeight);
    const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));
    const g = gcd(w, h);
    const rw = Math.round(w / g);
    const rh = Math.round(h / g);
    if (rw <= 32 && rh <= 32) return `${rw}:${rh}`;
    return `${(w / h).toFixed(2)}:1`;
  });

  const exif = $derived(session.exif);
  const cameraDisplay = $derived(
    [exif?.cameraMake, exif?.cameraModel].filter(Boolean).join(' ').trim()
  );

  function renderHistogram(): void {
    if (!histCanvasEl || !sourceImage) return;
    const nw = sourceImage.naturalWidth || 0;
    const nh = sourceImage.naturalHeight || 0;
    if (nw <= 0 || nh <= 0) return;

    const sampleMax = 256;
    const scale = Math.min(1, sampleMax / Math.max(nw, nh));
    const sw = Math.max(1, Math.round(nw * scale));
    const sh = Math.max(1, Math.round(nh * scale));

    const tmp = document.createElement('canvas');
    tmp.width = sw;
    tmp.height = sh;
    const tctx = tmp.getContext('2d', { willReadFrequently: true });
    if (!tctx) {
      tmp.width = 0;
      tmp.height = 0;
      return;
    }
    tctx.drawImage(sourceImage, 0, 0, sw, sh);
    let data: Uint8ClampedArray;
    try {
      data = tctx.getImageData(0, 0, sw, sh).data;
    } catch {
      tmp.width = 0;
      tmp.height = 0;
      return;
    }
    tmp.width = 0;
    tmp.height = 0;

    const hist = computeImageHistogram(data, sw, sh);
    const cw = histCanvasEl.width;
    const ch = histCanvasEl.height;
    const ctx = histCanvasEl.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, cw, ch);

    // Subtle 4-zone tonal grid
    ctx.strokeStyle = 'rgba(148, 163, 184, 0.16)';
    ctx.lineWidth = 1;
    for (let i = 1; i <= 3; i++) {
      const gx = Math.round((cw * i) / 4) + 0.5;
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, ch);
      ctx.stroke();
    }

    const drawChannel = (bins: Uint32Array, fill: string, stroke: string) => {
      ctx.beginPath();
      ctx.moveTo(0, ch);
      for (let i = 0; i < 256; i++) {
        const x = (i / 255) * cw;
        const norm = Math.min(1, bins[i] / hist.maxCount);
        const y = ch - norm * (ch - 4);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(cw, ch);
      ctx.closePath();
      ctx.fillStyle = fill;
      ctx.fill();
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 1;
      ctx.stroke();
    };

    if (histMode === 'luma') {
      drawChannel(hist.luma, 'rgba(226, 232, 240, 0.36)', 'rgba(241, 245, 249, 0.85)');
    } else {
      ctx.globalCompositeOperation = 'screen';
      drawChannel(hist.r, 'rgba(239, 68, 68, 0.42)', 'rgba(248, 113, 113, 0.82)');
      drawChannel(hist.g, 'rgba(34, 197, 94, 0.42)', 'rgba(74, 222, 128, 0.82)');
      drawChannel(hist.b, 'rgba(59, 130, 246, 0.45)', 'rgba(96, 165, 250, 0.85)');
      ctx.globalCompositeOperation = 'source-over';
    }
  }

  $effect(() => {
    void sourceImage;
    void histCanvasEl;
    void histMode;
    void session.sessionId;
    renderHistogram();
  });

  async function handleCopyAllInfo(): Promise<void> {
    const text = formatExifSummaryText(
      session,
      session.fileSizeBytes > 0 ? formatFileSize(session.fileSizeBytes) : '—'
    );
    await copyTextToClipboard(text);
    onNotify('已复制全部图片属性与拍摄参数');
  }

  async function handleCopyPath(): Promise<void> {
    if (!session.sourcePath) return;
    await copyTextToClipboard(session.sourcePath);
    onNotify('已复制文件完整路径');
  }
</script>

<aside class="pi-drawer" aria-label="图片属性与拍摄参数面板">
  <div class="pi-head">
    <div class="pi-head-title">
      <Icon name="info" size={15} />
      <h3>图片信息与 EXIF</h3>
    </div>
    <div class="pi-head-acts">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="复制全部图片属性信息"
        onclick={handleCopyAllInfo}
      >
        <Icon name="copy" size={12} />
        复制
      </button>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭图片信息面板"
        onclick={onClose}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  </div>

  <div class="pi-body">
    <!-- Live RGB / Luminance Histogram -->
    <section class="pi-section">
      <div class="pi-sec-row">
        <span class="pi-sec-title">色彩直方图</span>
        <div class="pi-seg">
          <button
            type="button"
            class="pi-seg-btn"
            class:active={histMode === 'rgb'}
            aria-label="显示 RGB 三通道直方图"
            onclick={() => (histMode = 'rgb')}
          >
            RGB
          </button>
          <button
            type="button"
            class="pi-seg-btn"
            class:active={histMode === 'luma'}
            aria-label="显示明度直方图"
            onclick={() => (histMode = 'luma')}
          >
            明度
          </button>
        </div>
      </div>
      <div class="pi-hist-box">
        <canvas
          bind:this={histCanvasEl}
          class="pi-hist-canvas"
          width={260}
          height={76}
          aria-label="图片实时色彩分布直方图"
        ></canvas>
      </div>
    </section>

    <!-- Basic File Attributes -->
    <section class="pi-section">
      <div class="pi-sec-title">基础文件属性</div>
      <dl class="pi-dl">
        <div class="pi-row">
          <dt>文件名</dt>
          <dd class="pi-break" title={session.fileName}>{session.fileName}</dd>
        </div>
        <div class="pi-row">
          <dt>格式类型</dt>
          <dd class="mono">
            {session.formatLabel}
            {#if session.isAnimated}
              <span class="pi-badge">动图 · {session.frameCount} 帧</span>
            {/if}
          </dd>
        </div>
        <div class="pi-row">
          <dt>原始尺寸</dt>
          <dd class="mono">{session.originalWidth} × {session.originalHeight} px</dd>
        </div>
        <div class="pi-row">
          <dt>像素与比例</dt>
          <dd class="mono">{megapixels} MP · {aspectLabel}</dd>
        </div>
        {#if session.fileSizeBytes > 0}
          <div class="pi-row">
            <dt>文件大小</dt>
            <dd class="mono">{formatFileSize(session.fileSizeBytes)}</dd>
          </div>
        {/if}
        {#if session.modifiedAtMs > 0}
          <div class="pi-row">
            <dt>修改时间</dt>
            <dd class="mono">{formatTimestampLocal(session.modifiedAtMs)}</dd>
          </div>
        {/if}
        {#if session.createdAtMs > 0}
          <div class="pi-row">
            <dt>创建时间</dt>
            <dd class="mono">{formatTimestampLocal(session.createdAtMs)}</dd>
          </div>
        {/if}
        {#if session.sourcePath}
          <div class="pi-row pi-row-col">
            <dt>存储路径</dt>
            <dd class="pi-path mono" title={session.sourcePath}>{session.sourcePath}</dd>
            <div class="pi-path-acts">
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="复制图片文件完整路径"
                onclick={handleCopyPath}
              >
                复制路径
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="在系统文件夹中定位此图片"
                onclick={onRevealInFolder}
              >
                <Icon name="folder" size={12} />
                打开目录
              </button>
            </div>
          </div>
        {/if}
      </dl>
    </section>

    <!-- Full EXIF Camera Shooting Parameters -->
    <section class="pi-section">
      <div class="pi-sec-row">
        <span class="pi-sec-title">拍摄参数 (EXIF)</span>
        {#if exif?.hasExif}
          <span class="pi-badge pi-badge-ok">已读取</span>
        {/if}
      </div>

      {#if exif?.hasExif}
        {#if exif.fNumber || exif.exposureTime || exif.iso || exif.focalLength}
          <div class="pi-exposure-strip">
            {#if exif.focalLength}
              <span class="pi-exp-chip mono" title="焦距">{exif.focalLength}</span>
            {/if}
            {#if exif.fNumber}
              <span class="pi-exp-chip mono" title="光圈">{exif.fNumber}</span>
            {/if}
            {#if exif.exposureTime}
              <span class="pi-exp-chip mono" title="快门速度">{exif.exposureTime}</span>
            {/if}
            {#if exif.iso}
              <span class="pi-exp-chip mono" title="感光度">ISO {exif.iso}</span>
            {/if}
          </div>
        {/if}

        <dl class="pi-dl">
          {#if cameraDisplay}
            <div class="pi-row">
              <dt>相机型号</dt>
              <dd>{cameraDisplay}</dd>
            </div>
          {/if}
          {#if exif.lensModel}
            <div class="pi-row">
              <dt>镜头规格</dt>
              <dd class="pi-break">{exif.lensModel}</dd>
            </div>
          {/if}
          {#if exif.dateTaken}
            <div class="pi-row">
              <dt>拍摄时间</dt>
              <dd class="mono">{exif.dateTaken}</dd>
            </div>
          {/if}
          {#if exif.focalLength35mm}
            <div class="pi-row">
              <dt>等效焦距</dt>
              <dd class="mono">{exif.focalLength35mm}</dd>
            </div>
          {/if}
          {#if exif.exposureBias}
            <div class="pi-row">
              <dt>曝光补偿</dt>
              <dd class="mono">{exif.exposureBias}</dd>
            </div>
          {/if}
          {#if exif.meteringMode}
            <div class="pi-row">
              <dt>测光模式</dt>
              <dd>{exif.meteringMode}</dd>
            </div>
          {/if}
          {#if exif.whiteBalance}
            <div class="pi-row">
              <dt>白平衡</dt>
              <dd>{exif.whiteBalance}</dd>
            </div>
          {/if}
          {#if exif.flash}
            <div class="pi-row">
              <dt>闪光灯</dt>
              <dd>{exif.flash}</dd>
            </div>
          {/if}
          {#if exif.colorSpace}
            <div class="pi-row">
              <dt>色彩空间</dt>
              <dd class="mono">{exif.colorSpace}</dd>
            </div>
          {/if}
          {#if exif.dpiX && exif.dpiY}
            <div class="pi-row">
              <dt>打印精度</dt>
              <dd class="mono">{exif.dpiX} × {exif.dpiY} DPI</dd>
            </div>
          {/if}
          {#if exif.software}
            <div class="pi-row">
              <dt>后期软件</dt>
              <dd class="pi-break">{exif.software}</dd>
            </div>
          {/if}
          {#if exif.gpsLat !== null && exif.gpsLon !== null}
            <div class="pi-row">
              <dt>GPS 定位</dt>
              <dd class="mono pi-gps">
                {exif.gpsLat.toFixed(5)}, {exif.gpsLon.toFixed(5)}
              </dd>
            </div>
          {/if}
        </dl>

        <button
          type="button"
          class="btn btn-sm btn-soft pi-strip-btn"
          aria-label="去除拍摄参数与定位信息后另存为隐私安全副本"
          onclick={onExportCleanNoExif}
        >
          <Icon name="shield-check" size={13} />
          清除 EXIF / GPS 隐私并另存副本
        </button>
      {:else}
        <p class="pi-empty-exif">
          该图片未包含相机 EXIF 拍摄信息（如网页下载图、屏幕截图或已清除元数据）。
        </p>
      {/if}
    </section>
  </div>
</aside>

<style>
  .pi-drawer {
    width: 312px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-card);
    border-inline-start: 1px solid var(--border-subtle);
    color: var(--text-primary);
    overflow: hidden;
  }

  .pi-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .pi-head-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .pi-head-title h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
  }

  .pi-head-acts {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .pi-body {
    flex: 1;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pi-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pi-section:last-child {
    border-bottom: none;
    padding-bottom: 0;
  }

  .pi-sec-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pi-sec-title {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--text-secondary);
  }

  .pi-seg {
    display: inline-flex;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    overflow: hidden;
  }

  .pi-seg-btn {
    padding: 2px 8px;
    font-size: 11px;
    font-weight: 600;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .pi-seg-btn.active {
    background: var(--brand-primary);
    color: #fff;
  }

  .pi-hist-box {
    background: #0d1117;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    padding: 6px 6px 4px;
  }

  .pi-hist-canvas {
    display: block;
    width: 100%;
    height: 76px;
  }

  .pi-exposure-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pi-exp-chip {
    padding: 3px 8px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .pi-dl {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pi-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
  }

  .pi-row-col {
    flex-direction: column;
    align-items: stretch;
    gap: 5px;
    margin-top: 2px;
  }

  .pi-row dt {
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .pi-row dd {
    margin: 0;
    color: var(--text-primary);
    text-align: right;
    font-weight: 500;
  }

  .pi-row-col dd {
    text-align: left;
  }

  .pi-break {
    word-break: break-all;
  }

  .pi-path {
    font-size: 11px;
    line-height: 1.45;
    padding: 6px 8px;
    border-radius: 6px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    word-break: break-all;
    user-select: text;
  }

  .pi-path-acts {
    display: flex;
    gap: 6px;
  }

  .pi-badge {
    display: inline-block;
    margin-inline-start: 6px;
    padding: 1px 6px;
    border-radius: 999px;
    font-size: 10.5px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    color: var(--brand-text);
  }

  .pi-badge-ok {
    background: rgba(16, 185, 129, 0.14);
    color: #10b981;
  }

  .pi-gps {
    color: #f59e0b !important;
  }

  .pi-strip-btn {
    width: 100%;
    margin-top: 4px;
    justify-content: center;
  }

  .pi-empty-exif {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-secondary);
  }
</style>
