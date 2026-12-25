<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { isTauriRuntime } from '../lib/api';

  export interface RawDevelopParams {
    temperatureK: number;
    tint: number;
    exposureEv: number;
    highlights: number;
    shadows: number;
    whites: number;
    blacks: number;
    clarity: number;
    vibrance: number;
    lensK1: number;
    lensK2: number;
    vignette: number;
    showClipping: boolean;
  }

  export interface RawDevelopPreviewResponse {
    frameId: string;
    pngDataUrl: string;
    width: number;
    height: number;
    histR: number[];
    histG: number[];
    histB: number[];
    histLuma: number[];
    highlightClippedPct: number;
    shadowClippedPct: number;
    bitDepthLabel: string;
  }

  interface Props {
    filePath: string | null;
    frameId: string | null;
    formatLabel?: string;
    onPreviewDataUrl?: (pngDataUrl: string | null) => void;
    onApplyDeveloped: (result: {
      frameId: string;
      pngDataUrl: string;
      width: number;
      height: number;
    }) => void;
    onNotify: (message: string) => void;
  }

  let {
    filePath,
    frameId,
    formatLabel = '',
    onPreviewDataUrl,
    onApplyDeveloped,
    onNotify,
  }: Props = $props();

  function createDefaultParams(): RawDevelopParams {
    return {
      temperatureK: 6500,
      tint: 0,
      exposureEv: 0,
      highlights: 0,
      shadows: 0,
      whites: 0,
      blacks: 0,
      clarity: 0,
      vibrance: 0,
      lensK1: 0,
      lensK2: 0,
      vignette: 0,
      showClipping: false,
    };
  }

  const WB_PRESETS: Array<{ label: string; k: number; tint: number }> = [
    { label: '钨丝灯 3200K', k: 3200, tint: 0 },
    { label: '日光 5500K', k: 5500, tint: 0 },
    { label: '标准 6500K', k: 6500, tint: 0 },
    { label: '阴天 7500K', k: 7500, tint: 6 },
    { label: '暖阳 9000K', k: 9000, tint: 10 },
  ];

  let params = $state<RawDevelopParams>(createDefaultParams());
  let histCanvasEl = $state<HTMLCanvasElement | null>(null);
  let histR = $state<number[]>([]);
  let histG = $state<number[]>([]);
  let histB = $state<number[]>([]);
  let histLuma = $state<number[]>([]);
  let hiClipPct = $state(0);
  let shClipPct = $state(0);
  let bitDepthLabel = $state('16-bit 线性光');
  let developing = $state(false);
  let applying = $state(false);
  let errorText = $state('');
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let reqSeq = 0;

  function drawHistogram(): void {
    const canvas = histCanvasEl;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = '#0f172a';
    ctx.fillRect(0, 0, w, h);

    // Subtle quarter grid lines
    ctx.strokeStyle = 'rgba(148, 163, 184, 0.14)';
    ctx.lineWidth = 1;
    for (let i = 1; i < 4; i++) {
      const gx = Math.round((w * i) / 4) + 0.5;
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, h);
      ctx.stroke();
    }

    if (histLuma.length !== 256) return;

    // Ignore extreme bin 0 & 255 spikes when normalizing curve height so midtone distribution is legible
    let peak = 1;
    for (let i = 2; i < 254; i++) {
      peak = Math.max(peak, histR[i] ?? 0, histG[i] ?? 0, histB[i] ?? 0, histLuma[i] ?? 0);
    }

    const channels: Array<{ bins: number[]; fill: string; stroke: string }> = [
      { bins: histR, fill: 'rgba(248, 113, 113, 0.26)', stroke: 'rgba(248, 113, 113, 0.85)' },
      { bins: histG, fill: 'rgba(74, 222, 128, 0.24)', stroke: 'rgba(74, 222, 128, 0.85)' },
      { bins: histB, fill: 'rgba(96, 165, 250, 0.26)', stroke: 'rgba(96, 165, 250, 0.85)' },
      { bins: histLuma, fill: 'rgba(241, 245, 249, 0.14)', stroke: 'rgba(248, 250, 252, 0.72)' },
    ];

    for (const ch of channels) {
      ctx.beginPath();
      ctx.moveTo(0, h);
      for (let i = 0; i < 256; i++) {
        const x = (i / 255) * w;
        const norm = Math.min(1, (ch.bins[i] ?? 0) / peak);
        const y = h - norm * (h - 6);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(w, h);
      ctx.closePath();
      ctx.fillStyle = ch.fill;
      ctx.fill();
      ctx.strokeStyle = ch.stroke;
      ctx.lineWidth = 1.1;
      ctx.stroke();
    }
  }

  async function runPreview(emitOverlay = true): Promise<void> {
    if (!isTauriRuntime() || (!filePath && !frameId)) return;
    const seq = ++reqSeq;
    developing = true;
    errorText = '';
    try {
      const res = await invoke<RawDevelopPreviewResponse>('photo_develop_raw_preview', {
        filePath,
        frameId,
        params,
        maxPreviewEdge: 1280,
      });
      if (seq !== reqSeq) return;
      histR = res.histR;
      histG = res.histG;
      histB = res.histB;
      histLuma = res.histLuma;
      hiClipPct = res.highlightClippedPct;
      shClipPct = res.shadowClippedPct;
      bitDepthLabel = res.bitDepthLabel;
      if (emitOverlay) {
        onPreviewDataUrl?.(res.pngDataUrl);
      }
      await tick();
      drawHistogram();
    } catch (err) {
      if (seq === reqSeq) {
        errorText = err instanceof Error ? err.message : String(err);
      }
    } finally {
      if (seq === reqSeq) {
        developing = false;
      }
    }
  }

  function schedulePreview(): void {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void runPreview(true);
    }, 85);
  }

  function resetParam<K extends keyof RawDevelopParams>(key: K, defaultVal: RawDevelopParams[K]): void {
    params = { ...params, [key]: defaultVal };
    schedulePreview();
  }

  function resetAll(): void {
    params = createDefaultParams();
    onPreviewDataUrl?.(null);
    void runPreview(false);
    onNotify('已重置全部线性显影与镜头矫正参数');
  }

  async function handleCommitFullRes(): Promise<void> {
    if (applying || !isTauriRuntime() || (!filePath && !frameId)) return;
    applying = true;
    errorText = '';
    try {
      // Always export clean image without zebra clipping paint
      const cleanParams: RawDevelopParams = { ...params, showClipping: false };
      const res = await invoke<RawDevelopPreviewResponse>('photo_develop_raw_preview', {
        filePath,
        frameId,
        params: cleanParams,
        maxPreviewEdge: 0,
      });
      onPreviewDataUrl?.(null);
      onApplyDeveloped({
        frameId: res.frameId,
        pngDataUrl: res.pngDataUrl,
        width: res.width,
        height: res.height,
      });
      onNotify(`已应用全分辨率线性显影（${res.width}×${res.height} · ${res.bitDepthLabel}）`);
    } catch (err) {
      errorText = err instanceof Error ? err.message : String(err);
    } finally {
      applying = false;
    }
  }

  $effect(() => {
    void filePath;
    void frameId;
    void runPreview(false);
  });

  onDestroy(() => {
    if (debounceTimer) clearTimeout(debounceTimer);
    onPreviewDataUrl?.(null);
  });
</script>

<section class="raw-panel" aria-label="16 位深度相机显影与镜头矫正面板">
  <div class="raw-head">
    <div class="raw-title-wrap">
      <h3>深度相机显影</h3>
      <span class="raw-depth-pill mono">{bitDepthLabel}{formatLabel ? ` · ${formatLabel}` : ''}</span>
    </div>
    <button
      type="button"
      class="btn btn-sm btn-secondary"
      aria-label="重置全部相机显影参数"
      onclick={resetAll}
    >
      重置
    </button>
  </div>

  {#if errorText}
    <div class="raw-alert" role="status">
      <Icon name="alert-triangle" size={13} />
      <span>{errorText}</span>
    </div>
  {/if}

  <!-- Live 256-Bin RGB Histogram & Clipping Warning Card -->
  <div class="raw-hist-card">
    <div class="raw-hist-top">
      <span class="raw-clip-tag sh" class:hot={shClipPct > 0.2}>
        暗部溢出 {shClipPct.toFixed(2)}%
      </span>
      <button
        type="button"
        class="raw-zebra-btn"
        class:active={params.showClipping}
        aria-label="在画面上高亮显示高光与暗部死黑溢出区域"
        onclick={() => {
          params = { ...params, showClipping: !params.showClipping };
          void runPreview(true);
        }}
      >
        <Icon name="eye" size={11} />
        溢出警示
      </button>
      <span class="raw-clip-tag hi" class:hot={hiClipPct > 0.2}>
        高光溢出 {hiClipPct.toFixed(2)}%
      </span>
    </div>
    <canvas
      bind:this={histCanvasEl}
      width={268}
      height={84}
      class="raw-hist-canvas"
      aria-label="256 阶红绿蓝三通道实时直方图"
    ></canvas>
  </div>

  <!-- Section 1: Kelvin White Balance & Vibrance -->
  <div class="raw-sec">
    <div class="raw-sec-title">色温白平衡与自然色彩</div>
    <div class="raw-wb-chips">
      {#each WB_PRESETS as wp (wp.label)}
        <button
          type="button"
          class="raw-chip"
          class:active={Math.abs(params.temperatureK - wp.k) < 120}
          onclick={() => {
            params = { ...params, temperatureK: wp.k, tint: wp.tint };
            schedulePreview();
          }}
        >
          {wp.label}
        </button>
      {/each}
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>开尔文色温</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('temperatureK', 6500)}>
          {Math.round(params.temperatureK)} K
        </button>
      </div>
      <input
        type="range"
        min="2000"
        max="12000"
        step="50"
        bind:value={params.temperatureK}
        aria-label="调整开尔文白平衡色温"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>色调偏向（绿 ↔ 洋红）</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('tint', 0)}>
          {params.tint > 0 ? `+${params.tint}` : params.tint}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.tint}
        aria-label="调整白平衡绿洋红色调偏向"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>自然饱和度（保护肤色）</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('vibrance', 0)}>
          {params.vibrance > 0 ? `+${params.vibrance}` : params.vibrance}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.vibrance}
        aria-label="调整自然色彩饱和度"
        oninput={schedulePreview}
      />
    </div>
  </div>

  <!-- Section 2: Linear Exposure, Soft-Knee Highlights & Shadow Lift -->
  <div class="raw-sec">
    <div class="raw-sec-title">线性光动态范围与质感</div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>曝光量 (EV)</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('exposureEv', 0)}>
          {params.exposureEv > 0 ? `+${params.exposureEv.toFixed(2)}` : params.exposureEv.toFixed(2)} EV
        </button>
      </div>
      <input
        type="range"
        min="-4"
        max="4"
        step="0.05"
        bind:value={params.exposureEv}
        aria-label="调整线性曝光档位"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>高光柔和恢复</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('highlights', 0)}>
          {params.highlights > 0 ? `+${params.highlights}` : params.highlights}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.highlights}
        aria-label="柔和压暗恢复过曝高光层次"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>暗部阴影提亮</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('shadows', 0)}>
          {params.shadows > 0 ? `+${params.shadows}` : params.shadows}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.shadows}
        aria-label="提亮暗部阴影细节"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>白色色阶</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('whites', 0)}>
          {params.whites > 0 ? `+${params.whites}` : params.whites}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.whites}
        aria-label="调整白色色阶上限"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>黑色色阶</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('blacks', 0)}>
          {params.blacks > 0 ? `+${params.blacks}` : params.blacks}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="1"
        bind:value={params.blacks}
        aria-label="调整黑色色阶锚点"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>局部清晰度（微反差）</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('clarity', 0)}>
          {params.clarity > 0 ? `+${params.clarity}` : params.clarity}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="2"
        bind:value={params.clarity}
        aria-label="调整中间调局部清晰度微反差"
        oninput={schedulePreview}
      />
    </div>
  </div>

  <!-- Section 3: Radial Lens Distortion & Vignette Compensation -->
  <div class="raw-sec">
    <div class="raw-sec-title">镜头光学畸变与暗角补偿</div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>桶形 / 枕形畸变主系数</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('lensK1', 0)}>
          {params.lensK1.toFixed(2)}
        </button>
      </div>
      <input
        type="range"
        min="-0.45"
        max="0.45"
        step="0.01"
        bind:value={params.lensK1}
        aria-label="矫正广角桶形或长焦枕形镜头畸变"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>边缘高阶畸变微调</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('lensK2', 0)}>
          {params.lensK2.toFixed(2)}
        </button>
      </div>
      <input
        type="range"
        min="-0.35"
        max="0.35"
        step="0.01"
        bind:value={params.lensK2}
        aria-label="微调画面四角边缘高阶径向形变"
        oninput={schedulePreview}
      />
    </div>

    <div class="raw-slider">
      <div class="raw-slider-head">
        <span>镜头暗角提亮补偿</span>
        <button type="button" class="raw-val mono" onclick={() => resetParam('vignette', 0)}>
          {params.vignette > 0 ? `+${params.vignette}` : params.vignette}
        </button>
      </div>
      <input
        type="range"
        min="-100"
        max="100"
        step="2"
        bind:value={params.vignette}
        aria-label="提亮补偿广角镜头四周暗角或压暗氛围四角"
        oninput={schedulePreview}
      />
    </div>
  </div>

  <div class="raw-footer">
    <button
      type="button"
      class="btn btn-primary raw-apply-btn"
      disabled={applying}
      aria-label="应用全分辨率深度显影结果到画布"
      onclick={() => void handleCommitFullRes()}
    >
      {#if applying || developing}
        <Icon name="loader" size={13} />
      {:else}
        <Icon name="check" size={13} />
      {/if}
      {applying ? '正在渲染全尺寸原片…' : '应用全尺寸显影结果'}
    </button>
  </div>
</section>

<style>
  .raw-panel {
    padding: 12px 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    contain: layout style;
  }

  .raw-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .raw-title-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .raw-title-wrap h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
  }

  .raw-depth-pill {
    display: inline-flex;
    align-self: flex-start;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 600;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .raw-alert {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--status-warning-bg);
    color: var(--status-warning);
    font-size: 11.5px;
  }

  .raw-hist-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border-radius: 10px;
    background: #0f172a;
    border: 1px solid rgba(148, 163, 184, 0.25);
  }

  .raw-hist-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .raw-clip-tag {
    font-size: 10px;
    font-family: var(--font-mono);
    color: #94a3b8;
  }

  .raw-clip-tag.sh.hot {
    color: #38bdf8;
    font-weight: 700;
  }

  .raw-clip-tag.hi.hot {
    color: #fb7185;
    font-weight: 700;
  }

  .raw-zebra-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid rgba(148, 163, 184, 0.3);
    background: rgba(255, 255, 255, 0.08);
    color: #e2e8f0;
    font-size: 10.5px;
    cursor: pointer;
  }

  .raw-zebra-btn.active {
    background: #e11d48;
    border-color: #fb7185;
    color: #fff;
  }

  .raw-hist-canvas {
    width: 100%;
    height: 84px;
    display: block;
    border-radius: 6px;
  }

  .raw-sec {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .raw-sec-title {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--text-muted);
  }

  .raw-wb-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .raw-chip {
    padding: 4px 7px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
  }

  .raw-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .raw-slider {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .raw-slider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .raw-val {
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 11px;
    padding: 0 4px;
    border-radius: 4px;
    cursor: pointer;
  }

  .raw-val:hover {
    background: var(--bg-surface-subtle);
    color: var(--brand-text);
  }

  .raw-slider input[type='range'] {
    width: 100%;
    margin: 0;
    accent-color: var(--brand-primary);
  }

  .raw-footer {
    padding-top: 6px;
  }

  .raw-apply-btn {
    width: 100%;
    justify-content: center;
  }
</style>
