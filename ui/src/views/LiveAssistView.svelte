<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from '../components/Icon.svelte';
  import {
    clearLiveAssistDrawings,
    isTauriRuntime,
    setLiveAssistDrawMode,
    subscribeEvent,
  } from '../lib/api';

  interface LiveMaskedWindowRect {
    windowId: number;
    title: string;
    appName: string;
    x: number;
    y: number;
    width: number;
    height: number;
    physicalX: number;
    physicalY: number;
    physicalWidth: number;
    physicalHeight: number;
    visible: boolean;
    maskStyle: string;
  }

  interface LiveInputEventPayload {
    kind: string;
    label: string;
    x: number;
    y: number;
    button: string;
    timestampMs: number;
  }

  interface ClickRipple {
    x: number;
    y: number;
    color: string;
    startedAt: number;
    durationMs: number;
  }

  interface StrokePoint {
    x: number;
    y: number;
  }

  interface LiveStroke {
    tool: 'pen' | 'arrow';
    color: string;
    lineWidth: number;
    points: StrokePoint[];
    finishedAt: number | null;
    autoFade: boolean;
  }

  interface KeyBadgeItem {
    id: number;
    parts: string[];
    expiresAt: number;
  }

  const RIPPLE_DURATION_MS = 520;
  const KEY_BADGE_TTL_MS = 1800;
  const AUTO_FADE_MS = 3000;
  const AUTO_FADE_OUT_MS = 700;

  const COLOR_OPTIONS: ReadonlyArray<{ hex: string; label: string }> = [
    { hex: '#EF4444', label: '红' },
    { hex: '#F59E0B', label: '琥珀' },
    { hex: '#38BDF8', label: '天蓝' },
  ];

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let drawingMode = $state(false);
  let activeTool = $state<'pen' | 'arrow'>('pen');
  let activeColor = $state('#EF4444');
  let autoFadeEnabled = $state(true);
  let keyBadges = $state<KeyBadgeItem[]>([]);
  let strokeCount = $state(0);
  let maskedWindows = $state<LiveMaskedWindowRect[]>([]);

  let ripples: ClickRipple[] = [];
  let strokes: LiveStroke[] = [];
  let activeStroke: LiveStroke | null = null;
  let rafId: number | null = null;
  let badgeSweepTimer: ReturnType<typeof setInterval> | null = null;
  let nextBadgeId = 1;

  function easeOutCubic(t: number): number {
    const inv = 1 - Math.max(0, Math.min(1, t));
    return 1 - inv * inv * inv;
  }

  function syncCanvasSize(): void {
    const canvas = canvasEl;
    if (!canvas) return;
    const dpr = Math.max(1, window.devicePixelRatio || 1);
    const cssW = Math.max(1, window.innerWidth);
    const cssH = Math.max(1, window.innerHeight);
    const targetW = Math.round(cssW * dpr);
    const targetH = Math.round(cssH * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    drawFrame(performance.now());
  }

  function physicalToLocalCss(physX: number, physY: number): { x: number; y: number } {
    const dpr = Math.max(1, window.devicePixelRatio || 1);
    const screenX = Number.isFinite(window.screenX) ? window.screenX : 0;
    const screenY = Number.isFinite(window.screenY) ? window.screenY : 0;
    const x = physX / dpr - screenX;
    const y = physY / dpr - screenY;
    return {
      x: Number.isFinite(x) ? x : 0,
      y: Number.isFinite(y) ? y : 0,
    };
  }

  function drawArrow(
    ctx: CanvasRenderingContext2D,
    start: StrokePoint,
    end: StrokePoint,
    color: string,
    lineWidth: number
  ): void {
    const dx = end.x - start.x;
    const dy = end.y - start.y;
    const dist = Math.hypot(dx, dy);
    if (dist < 2) return;

    const angle = Math.atan2(dy, dx);
    const headLen = Math.min(26, Math.max(13, lineWidth * 3.8));
    const spread = Math.PI / 6.2;

    const renderPath = (): void => {
      ctx.beginPath();
      ctx.moveTo(start.x, start.y);
      ctx.lineTo(end.x, end.y);
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(end.x, end.y);
      ctx.lineTo(
        end.x - headLen * Math.cos(angle - spread),
        end.y - headLen * Math.sin(angle - spread)
      );
      ctx.moveTo(end.x, end.y);
      ctx.lineTo(
        end.x - headLen * Math.cos(angle + spread),
        end.y - headLen * Math.sin(angle + spread)
      );
      ctx.stroke();
    };

    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    // Dark outline halo for legibility over bright backgrounds
    ctx.strokeStyle = 'rgba(15, 23, 42, 0.55)';
    ctx.lineWidth = lineWidth + 3;
    renderPath();

    ctx.strokeStyle = color;
    ctx.lineWidth = lineWidth;
    renderPath();
  }

  function drawFreehand(
    ctx: CanvasRenderingContext2D,
    points: StrokePoint[],
    color: string,
    lineWidth: number
  ): void {
    if (points.length === 0) return;

    const trace = (): void => {
      ctx.beginPath();
      ctx.moveTo(points[0].x, points[0].y);
      if (points.length === 1) {
        ctx.lineTo(points[0].x + 0.5, points[0].y + 0.5);
      } else {
        for (let i = 1; i < points.length - 1; i++) {
          const midX = (points[i].x + points[i + 1].x) * 0.5;
          const midY = (points[i].y + points[i + 1].y) * 0.5;
          ctx.quadraticCurveTo(points[i].x, points[i].y, midX, midY);
        }
        const last = points[points.length - 1];
        ctx.lineTo(last.x, last.y);
      }
      ctx.stroke();
    };

    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.strokeStyle = 'rgba(15, 23, 42, 0.52)';
    ctx.lineWidth = lineWidth + 3;
    trace();

    ctx.strokeStyle = color;
    ctx.lineWidth = lineWidth;
    trace();
  }

  function computeStrokeAlpha(stroke: LiveStroke, now: number): number {
    if (!stroke.autoFade || stroke.finishedAt === null) return 1;
    const elapsed = now - stroke.finishedAt;
    if (elapsed >= AUTO_FADE_MS) return 0;
    const fadeStart = AUTO_FADE_MS - AUTO_FADE_OUT_MS;
    if (elapsed <= fadeStart) return 1;
    return Math.max(0, 1 - (elapsed - fadeStart) / AUTO_FADE_OUT_MS);
  }

  function drawPrivacyShieldRect(
    ctx: CanvasRenderingContext2D,
    rect: LiveMaskedWindowRect
  ): void {
    const x = Math.round(rect.x);
    const y = Math.round(rect.y);
    const w = Math.round(rect.width);
    const h = Math.round(rect.height);
    if (w < 8 || h < 8) return;

    const r = Math.min(10, Math.floor(Math.min(w, h) * 0.06));
    ctx.save();
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
    ctx.clip();

    if (rect.maskStyle === 'solid') {
      ctx.fillStyle = '#0B1120';
      ctx.fillRect(x, y, w, h);
    } else {
      // High-contrast opaque mosaic grid privacy shield (zero underlying pixel leakage)
      ctx.fillStyle = '#0F172A';
      ctx.fillRect(x, y, w, h);
      const cell = 18;
      const palette = ['#0F172A', '#1E293B', '#172554', '#263449', '#111827'];
      const cols = Math.ceil(w / cell);
      const rows = Math.ceil(h / cell);
      for (let row = 0; row < rows; row++) {
        for (let col = 0; col < cols; col++) {
          const hash = ((row * 31 + col * 17 + (rect.windowId % 13)) >>> 0) % palette.length;
          ctx.fillStyle = palette[hash];
          ctx.fillRect(x + col * cell, y + row * cell, cell, cell);
        }
      }
    }

    // Subtle security badge when window is large enough
    if (w >= 150 && h >= 64) {
      const label = '隐私保护遮挡中';
      ctx.font =
        '600 12.5px "Segoe UI", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif';
      const tw = ctx.measureText(label).width;
      const pillW = Math.min(w - 16, tw + 34);
      const pillH = 28;
      const px = x + (w - pillW) * 0.5;
      const py = y + (h - pillH) * 0.5;

      ctx.beginPath();
      ctx.roundRect(px, py, pillW, pillH, 14);
      ctx.fillStyle = 'rgba(15, 23, 42, 0.88)';
      ctx.fill();
      ctx.lineWidth = 1;
      ctx.strokeStyle = 'rgba(148, 163, 184, 0.34)';
      ctx.stroke();

      ctx.fillStyle = '#E2E8F0';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(`🔒 ${label}`, x + w * 0.5, y + h * 0.5);
    }
    ctx.restore();

    ctx.save();
    ctx.beginPath();
    ctx.roundRect(x + 0.5, y + 0.5, Math.max(1, w - 1), Math.max(1, h - 1), r);
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = 'rgba(56, 189, 248, 0.42)';
    ctx.stroke();
    ctx.restore();
  }

  function drawFrame(now: number): boolean {
    const canvas = canvasEl;
    if (!canvas) return false;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;

    const dpr = Math.max(1, window.devicePixelRatio || 1);
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, canvas.width / dpr, canvas.height / dpr);

    // 0. Render 30Hz dynamic window-tracking privacy shields underneath presenter drawings
    for (const mw of maskedWindows) {
      if (mw.visible && mw.width >= 8 && mw.height >= 8) {
        drawPrivacyShieldRect(ctx, mw);
      }
    }

    let needsMoreFrames = false;

    // 1. Render active & finished strokes (with optional 3s auto-fade)
    const liveStrokes: LiveStroke[] = [];
    for (const s of strokes) {
      const alpha = computeStrokeAlpha(s, now);
      if (alpha <= 0.005) continue;
      liveStrokes.push(s);
      if (s.autoFade && s.finishedAt !== null) {
        needsMoreFrames = true;
      }
      ctx.save();
      ctx.globalAlpha = alpha;
      if (s.tool === 'arrow' && s.points.length >= 2) {
        drawArrow(ctx, s.points[0], s.points[s.points.length - 1], s.color, s.lineWidth);
      } else {
        drawFreehand(ctx, s.points, s.color, s.lineWidth);
      }
      ctx.restore();
    }
    if (liveStrokes.length !== strokes.length) {
      strokes = liveStrokes;
      strokeCount = strokes.length;
    }

    if (activeStroke) {
      needsMoreFrames = true;
      if (activeStroke.tool === 'arrow' && activeStroke.points.length >= 2) {
        drawArrow(
          ctx,
          activeStroke.points[0],
          activeStroke.points[activeStroke.points.length - 1],
          activeStroke.color,
          activeStroke.lineWidth
        );
      } else {
        drawFreehand(ctx, activeStroke.points, activeStroke.color, activeStroke.lineWidth);
      }
    }

    // 2. Render expanding click ripples (520ms ease-out)
    const activeRipples: ClickRipple[] = [];
    for (const rp of ripples) {
      const elapsed = now - rp.startedAt;
      if (elapsed >= rp.durationMs) continue;
      activeRipples.push(rp);
      needsMoreFrames = true;

      const t = Math.max(0, Math.min(1, elapsed / rp.durationMs));
      const eased = easeOutCubic(t);
      const radius = 8 + eased * 36;
      const innerRadius = 4 + eased * 18;
      const alpha = Math.max(0, 1 - t);

      ctx.save();
      ctx.globalAlpha = alpha * 0.24;
      ctx.fillStyle = rp.color;
      ctx.beginPath();
      ctx.arc(rp.x, rp.y, radius * 0.72, 0, Math.PI * 2);
      ctx.fill();

      ctx.globalAlpha = alpha * 0.92;
      ctx.strokeStyle = rp.color;
      ctx.lineWidth = Math.max(1.2, 3.4 * (1 - t * 0.65));
      ctx.beginPath();
      ctx.arc(rp.x, rp.y, radius, 0, Math.PI * 2);
      ctx.stroke();

      ctx.globalAlpha = alpha * 0.65;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.arc(rp.x, rp.y, innerRadius, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }
    ripples = activeRipples;

    ctx.restore();
    return needsMoreFrames;
  }

  function scheduleRender(): void {
    if (rafId !== null) return;
    const step = (now: number): void => {
      rafId = null;
      const more = drawFrame(now);
      if (more) {
        rafId = requestAnimationFrame(step);
      }
    };
    rafId = requestAnimationFrame(step);
  }

  function pushKeyBadge(rawLabel: string): void {
    const clean = rawLabel.trim();
    if (!clean) return;
    const parts = clean
      .split(' + ')
      .map((p) => p.trim())
      .filter(Boolean);
    if (parts.length === 0) return;

    const item: KeyBadgeItem = {
      id: nextBadgeId++,
      parts,
      expiresAt: Date.now() + KEY_BADGE_TTL_MS,
    };
    const next = [...keyBadges, item];
    keyBadges = next.slice(-3);
  }

  function handleIncomingInputEvent(ev: LiveInputEventPayload): void {
    if (!ev || typeof ev !== 'object') return;
    if (ev.kind === 'click') {
      const pos = physicalToLocalCss(ev.x, ev.y);
      const color = ev.button === 'right' ? '#F59E0B' : '#38BDF8';
      ripples.push({
        x: pos.x,
        y: pos.y,
        color,
        startedAt: performance.now(),
        durationMs: RIPPLE_DURATION_MS,
      });
      if (ripples.length > 24) {
        ripples = ripples.slice(-24);
      }
      scheduleRender();
    } else if (ev.kind === 'key' && ev.label) {
      pushKeyBadge(ev.label);
    }
  }

  function clearLocalDrawings(): void {
    strokes = [];
    activeStroke = null;
    strokeCount = 0;
    scheduleRender();
  }

  async function handleClearClick(): Promise<void> {
    clearLocalDrawings();
    try {
      await clearLiveAssistDrawings();
    } catch {
      // Local canvas is already cleared
    }
  }

  async function handleExitDrawMode(): Promise<void> {
    activeStroke = null;
    drawingMode = false;
    try {
      await setLiveAssistDrawMode(false);
    } catch {
      // Keep local state consistent
    }
  }

  function handleCanvasPointerDown(e: PointerEvent): void {
    if (!drawingMode || e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target && target.closest('.assist-dock')) return;

    const canvas = canvasEl;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const pt: StrokePoint = {
      x: e.clientX - rect.left,
      y: e.clientY - rect.top,
    };
    activeStroke = {
      tool: activeTool,
      color: activeColor,
      lineWidth: activeTool === 'arrow' ? 4.2 : 4.0,
      points: [pt],
      finishedAt: null,
      autoFade: autoFadeEnabled,
    };
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Ignore pointer capture errors
    }
    scheduleRender();
  }

  function handleCanvasPointerMove(e: PointerEvent): void {
    if (!drawingMode || !activeStroke) return;
    const canvas = canvasEl;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;

    if (activeStroke.tool === 'arrow') {
      if (activeStroke.points.length === 1) {
        activeStroke.points.push({ x, y });
      } else {
        activeStroke.points[1] = { x, y };
      }
    } else {
      const prev = activeStroke.points[activeStroke.points.length - 1];
      if (!prev || Math.hypot(x - prev.x, y - prev.y) >= 2.2) {
        activeStroke.points.push({ x, y });
      }
    }
    scheduleRender();
  }

  function finishActiveStroke(e?: PointerEvent): void {
    if (!activeStroke) return;
    if (e && canvasEl) {
      try {
        if (canvasEl.hasPointerCapture(e.pointerId)) {
          canvasEl.releasePointerCapture(e.pointerId);
        }
      } catch {
        // Ignore release errors
      }
    }
    activeStroke.finishedAt = performance.now();
    strokes = [...strokes, activeStroke];
    strokeCount = strokes.length;
    activeStroke = null;
    scheduleRender();
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (!drawingMode || e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleExitDrawMode();
    } else if (e.key.toLowerCase() === 'c') {
      e.preventDefault();
      void handleClearClick();
    } else if (e.key === '1') {
      activeColor = COLOR_OPTIONS[0].hex;
    } else if (e.key === '2') {
      activeColor = COLOR_OPTIONS[1].hex;
    } else if (e.key === '3') {
      activeColor = COLOR_OPTIONS[2].hex;
    } else if (e.key.toLowerCase() === 'a') {
      activeTool = activeTool === 'arrow' ? 'pen' : 'arrow';
    }
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    syncCanvasSize();
    const onResize = (): void => syncCanvasSize();
    window.addEventListener('resize', onResize);

    badgeSweepTimer = setInterval(() => {
      if (keyBadges.length === 0) return;
      const now = Date.now();
      const kept = keyBadges.filter((b) => b.expiresAt > now);
      if (kept.length !== keyBadges.length) {
        keyBadges = kept;
      }
    }, 120);

    void (async () => {
      if (isTauriRuntime()) {
        void invoke<{
          drawingMode?: boolean;
          maskedWindows?: LiveMaskedWindowRect[];
        }>('get_live_assist_state')
          .then((st) => {
            if (disposed || !st) return;
            if (typeof st.drawingMode === 'boolean') {
              drawingMode = st.drawingMode;
            }
            if (Array.isArray(st.maskedWindows)) {
              maskedWindows = st.maskedWindows;
              scheduleRender();
            }
          })
          .catch(() => {});
      }

      const subs = await Promise.all([
        subscribeEvent<LiveInputEventPayload>('live-input-event', (payload) => {
          if (!disposed) handleIncomingInputEvent(payload);
        }),
        subscribeEvent<boolean>('live-assist-draw-mode', (enabled) => {
          if (!disposed) {
            drawingMode = Boolean(enabled);
            if (!drawingMode) activeStroke = null;
          }
        }),
        subscribeEvent('live-assist-clear', () => {
          if (!disposed) clearLocalDrawings();
        }),
        subscribeEvent<LiveMaskedWindowRect[]>('live-assist-masked-windows', (rects) => {
          if (!disposed) {
            maskedWindows = Array.isArray(rects) ? rects : [];
            scheduleRender();
          }
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      window.removeEventListener('resize', onResize);
      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      if (badgeSweepTimer !== null) {
        clearInterval(badgeSweepTimer);
        badgeSweepTimer = null;
      }
      for (const fn of unlisteners) fn();
    };
  });
</script>

<svelte:window onkeydown={handleKeyDown} oncontextmenu={(e) => e.preventDefault()} />

<div
  class="assist-stage"
  class:drawing-active={drawingMode}
  role="presentation"
>
  <canvas
    bind:this={canvasEl}
    class="assist-canvas"
    class:drawing-cursor={drawingMode}
    onpointerdown={handleCanvasPointerDown}
    onpointermove={handleCanvasPointerMove}
    onpointerup={finishActiveStroke}
    onpointercancel={finishActiveStroke}
  ></canvas>

  {#if keyBadges.length > 0}
    <div class="keystroke-rack" aria-live="polite" aria-label="快捷键提示栏">
      {#each keyBadges as badge (badge.id)}
        <div class="key-pill">
          {#each badge.parts as part, idx (idx)}
            {#if idx > 0}
              <span class="key-plus">+</span>
            {/if}
            <kbd class="key-cap mono">{part}</kbd>
          {/each}
        </div>
      {/each}
    </div>
  {/if}

  {#if drawingMode}
    <div class="assist-dock hud-glass" role="toolbar" aria-label="录屏实时画笔控制条">
      <div class="dock-group" role="group" aria-label="标注工具">
        <button
          type="button"
          class="dock-btn"
          class:active={activeTool === 'pen'}
          aria-label="切换自由画笔"
          aria-pressed={activeTool === 'pen'}
          onclick={() => {
            activeTool = 'pen';
          }}
        >
          <Icon name="edit" size={13} />
          <span>画笔</span>
        </button>
        <button
          type="button"
          class="dock-btn"
          class:active={activeTool === 'arrow'}
          aria-label="切换指引箭头"
          aria-pressed={activeTool === 'arrow'}
          onclick={() => {
            activeTool = 'arrow';
          }}
        >
          <Icon name="external-link" size={13} />
          <span>箭头</span>
        </button>
      </div>

      <span class="dock-sep" aria-hidden="true"></span>

      <div class="dock-colors" role="group" aria-label="画笔颜色">
        {#each COLOR_OPTIONS as opt (opt.hex)}
          <button
            type="button"
            class="color-dot"
            class:selected={activeColor === opt.hex}
            style:background-color={opt.hex}
            title={`画笔颜色：${opt.label}`}
            aria-label={`选择画笔颜色 ${opt.label}`}
            aria-pressed={activeColor === opt.hex}
            onclick={() => {
              activeColor = opt.hex;
            }}
          ></button>
        {/each}
      </div>

      <span class="dock-sep" aria-hidden="true"></span>

      <button
        type="button"
        class="dock-btn"
        class:active={autoFadeEnabled}
        title="开启后，画出的笔迹将在 3 秒后自动平滑消退"
        aria-label={autoFadeEnabled ? '关闭 3 秒自动消退' : '开启 3 秒自动消退'}
        aria-pressed={autoFadeEnabled}
        onclick={() => {
          autoFadeEnabled = !autoFadeEnabled;
        }}
      >
        <Icon name="clock" size={13} />
        <span>3秒自动消退</span>
      </button>

      <button
        type="button"
        class="dock-btn"
        disabled={strokeCount === 0}
        title="清空全部画面笔迹 (快捷键 C)"
        aria-label="清空画面上的全部画笔标注"
        onclick={() => void handleClearClick()}
      >
        <Icon name="trash" size={13} />
        <span>清空 (C)</span>
      </button>

      <button
        type="button"
        class="dock-btn exit"
        title="退出画笔并恢复桌面鼠标穿透 (快捷键 Esc)"
        aria-label="退出屏幕画笔并恢复鼠标穿透"
        onclick={() => void handleExitDrawMode()}
      >
        <Icon name="x" size={13} />
        <span>恢复穿透 (Esc)</span>
      </button>
    </div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .assist-stage {
    position: fixed;
    inset: 0;
    width: 100vw;
    height: 100vh;
    background: transparent;
    pointer-events: none;
    user-select: none;
    overflow: hidden;
  }

  .assist-stage.drawing-active {
    pointer-events: auto;
  }

  .assist-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }

  .assist-canvas.drawing-cursor {
    pointer-events: auto;
    cursor: crosshair;
  }

  .keystroke-rack {
    position: fixed;
    left: 50%;
    bottom: 44px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    pointer-events: none;
    z-index: 20;
  }

  .key-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: var(--radius-pill);
    background: var(--bg-hud);
    border: 1px solid var(--hud-border);
    box-shadow: var(--shadow-hud);
    color: var(--text-on-hud);
    animation: key-badge-in 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes key-badge-in {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.94);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .key-cap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    padding: 2px 8px;
    border-radius: var(--radius-xs);
    background: rgba(255, 255, 255, 0.14);
    border: 1px solid rgba(255, 255, 255, 0.24);
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.01em;
    color: #ffffff;
  }

  .key-plus {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-hud-muted);
  }

  .assist-dock {
    position: fixed;
    top: 76px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 6px 10px;
    border-radius: var(--radius-pill);
    pointer-events: auto;
    z-index: 30;
    white-space: nowrap;
  }

  .dock-group {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .dock-colors {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 2px;
  }

  .color-dot {
    width: 18px;
    height: 18px;
    border-radius: var(--radius-pill);
    border: 2px solid rgba(255, 255, 255, 0.32);
    padding: 0;
    cursor: pointer;
    transition: transform 120ms ease, border-color 120ms ease;
  }

  .color-dot:hover {
    transform: scale(1.12);
  }

  .color-dot.selected {
    border-color: #ffffff;
    transform: scale(1.15);
    box-shadow: 0 0 0 2px rgba(255, 255, 255, 0.28);
  }

  .dock-sep {
    width: 1px;
    height: 18px;
    background: var(--border-hud);
  }

  .dock-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-hud-hover);
    color: var(--text-on-hud);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }

  .dock-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .dock-btn.active {
    background: var(--brand-primary);
    color: #ffffff;
  }

  .dock-btn.exit {
    background: rgba(239, 68, 68, 0.24);
    color: #fecaca;
  }

  .dock-btn.exit:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.42);
    color: #ffffff;
  }
</style>
