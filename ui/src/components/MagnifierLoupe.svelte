<script lang="ts">
  import { formatColorValue, nearestTailwindColor, parseHexRgb } from '../lib/colorUtils';
  import { computeLoupeBlitRects, computeLoupePosition } from '../lib/toolbarLayout';
  import type { ColorCopyFormat } from '../lib/types';

  interface Props {
    sourceCanvas: HTMLCanvasElement | null;
    stageRect?: { x: number; y: number; width: number; height: number };
    cursorX: number;
    cursorY: number;
    viewportWidth: number;
    viewportHeight: number;
    dpr: number;
    selectionWidth: number;
    selectionHeight: number;
    hex: string;
    rgb: string;
    hsl: string;
    eyedropperMode?: boolean;
    activeFormat?: ColorCopyFormat;
    continuousPick?: boolean;
  }

  let {
    sourceCanvas,
    stageRect,
    cursorX,
    cursorY,
    viewportWidth,
    viewportHeight,
    dpr,
    selectionWidth,
    selectionHeight,
    hex,
    rgb,
    hsl,
    eyedropperMode = false,
    activeFormat = 'hex',
    continuousPick = false,
  }: Props = $props();

  const primaryColorText = $derived(formatColorValue({ hex, rgb, hsl }, activeFormat));
  const tailwindToken = $derived.by(() => {
    const [r, g, b] = parseHexRgb(hex);
    return nearestTailwindColor(r, g, b).token;
  });

  const LOUPE_W = 196;
  const LOUPE_H = 224;
  const GRID_PX = 148;
  const SAMPLE_CELLS = 11; // 11x11 centered square grid (~13.5x zoom)

  let gridCanvas = $state<HTMLCanvasElement | null>(null);

  const placement = $derived(
    computeLoupePosition(cursorX, cursorY, LOUPE_W, LOUPE_H, viewportWidth, viewportHeight)
  );

  $effect(() => {
    if (!gridCanvas || !sourceCanvas) return;
    const ctx = gridCanvas.getContext('2d');
    if (!ctx) return;

    const scale = dpr > 0 ? dpr : 1;
    let px = Math.round(cursorX * scale);
    let py = Math.round(cursorY * scale);
    if (stageRect && stageRect.width > 0 && stageRect.height > 0) {
      px = Math.round(((cursorX - stageRect.x) / stageRect.width) * sourceCanvas.width);
      py = Math.round(((cursorY - stageRect.y) / stageRect.height) * sourceCanvas.height);
    }
    const half = Math.floor(SAMPLE_CELLS / 2);

    ctx.imageSmoothingEnabled = false;
    ctx.fillStyle = '#0B0F17';
    ctx.fillRect(0, 0, GRID_PX, GRID_PX);

    // Clamp source rect strictly inside [0, sourceCanvas.width/height] for macOS Safari/WKWebView safety
    const blit = computeLoupeBlitRects(
      px,
      py,
      sourceCanvas.width,
      sourceCanvas.height,
      SAMPLE_CELLS,
      GRID_PX
    );
    if (!blit.empty) {
      ctx.drawImage(
        sourceCanvas,
        blit.sx,
        blit.sy,
        blit.sw,
        blit.sh,
        blit.dx,
        blit.dy,
        blit.dw,
        blit.dh
      );
    }

    // Subtle 1px pixel grid lines
    const cell = GRID_PX / SAMPLE_CELLS;
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.14)';
    ctx.lineWidth = 1;
    for (let i = 1; i < SAMPLE_CELLS; i++) {
      const pos = Math.round(i * cell) + 0.5;
      ctx.beginPath();
      ctx.moveTo(pos, 0);
      ctx.lineTo(pos, GRID_PX);
      ctx.moveTo(0, pos);
      ctx.lineTo(GRID_PX, pos);
      ctx.stroke();
    }

    // Center pixel crosshair highlight
    const centerPos = Math.round(half * cell);
    ctx.strokeStyle = '#38BDF8';
    ctx.lineWidth = 2;
    ctx.strokeRect(centerPos + 0.5, centerPos + 0.5, Math.round(cell) - 1, Math.round(cell) - 1);
  });
</script>

<div
  class="loupe hud-glass"
  style:left="{placement.x}px"
  style:top="{placement.y}px"
  aria-label="16 倍像素放大镜与取色器"
>
  <div class="grid-wrap">
    <canvas bind:this={gridCanvas} width={GRID_PX} height={GRID_PX} class="grid-canvas"></canvas>
  </div>

  <div class="meta">
    <div class="row">
      <span class="mono">({Math.round(cursorX)}, {Math.round(cursorY)})</span>
      {#if selectionWidth > 0 && selectionHeight > 0}
        <span class="mono dim">{Math.round(selectionWidth)}×{Math.round(selectionHeight)}</span>
      {/if}
    </div>

    <div class="row color-row">
      <span class="swatch" style:background={hex}></span>
      <span class="mono hex">{primaryColorText}</span>
      {#if eyedropperMode && continuousPick}
        <span class="cont-badge">连续</span>
      {:else if !eyedropperMode}
        <span class="hint">C 复制色值</span>
      {/if}
    </div>

    <div class="sub mono">{rgb} · {tailwindToken}</div>
    {#if eyedropperMode}
      <div class="eye-hint">单击复制 · Shift+单击连续取色 · F 切格式(含Tailwind) · 方向键微调</div>
    {/if}
  </div>
</div>

<style>
  .loupe {
    position: fixed;
    z-index: 40;
    width: 196px;
    padding: 8px;
    border-radius: 10px;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .grid-wrap {
    display: flex;
    justify-content: center;
    background: #0b0f17;
    border-radius: 6px;
    overflow: hidden;
    border: 1px solid rgba(255, 255, 255, 0.14);
  }

  .grid-canvas {
    width: 148px;
    height: 148px;
    image-rendering: pixelated;
    display: block;
  }

  .meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    color: #f8fafc;
  }

  .color-row {
    justify-content: flex-start;
    gap: 6px;
  }

  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid rgba(255, 255, 255, 0.5);
    flex-shrink: 0;
  }

  .hex {
    font-weight: 700;
    font-size: 11.5px;
  }

  .dim {
    color: #38bdf8;
    font-weight: 600;
  }

  .hint {
    margin-left: auto;
    font-size: 10px;
    color: #cbd5e1;
  }

  .sub {
    font-size: 9.5px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cont-badge {
    margin-left: auto;
    font-size: 9px;
    font-weight: 700;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(16, 185, 129, 0.28);
    color: #6ee7b7;
  }

  .eye-hint {
    font-size: 9px;
    color: #cbd5e1;
    line-height: 1.3;
  }
</style>
