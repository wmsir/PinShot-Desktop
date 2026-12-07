<script lang="ts">
  import { onMount } from 'svelte';
  import {
    cancelGifRecording,
    getGifRecordingState,
    startWindowDragging,
    stopGifRecording,
    subscribeEvent,
  } from '../lib/api';
  import { formatDurationMmSs, formatFileSize, type GifRecordingState } from '../lib/types';

  let gifState = $state<GifRecordingState>({
    status: 'recording',
    region: { x: 0, y: 0, width: 640, height: 480 },
    frameCount: 0,
    elapsedMs: 0,
    estimatedBytes: 0,
    outputPath: '',
    statusMessage: '正在采集区域 GIF 帧…',
  });

  let busy = $state(false);

  onMount(() => {
    let timer: ReturnType<typeof setInterval> | null = null;
    let unlisten: (() => void) | null = null;

    const refresh = async (): Promise<void> => {
      try {
        gifState = await getGifRecordingState();
      } catch {
        // Ignore poll error
      }
    };

    void (async () => {
      await refresh();
      unlisten = await subscribeEvent('gif-bar-updated', refresh);
      timer = setInterval(refresh, 350);
    })();

    return () => {
      if (timer) clearInterval(timer);
      if (unlisten) unlisten();
    };
  });

  async function handleStop(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await stopGifRecording();
    } finally {
      busy = false;
    }
  }

  async function handleCancel(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await cancelGifRecording();
    } finally {
      busy = false;
    }
  }
</script>

<div class="hud-root" role="region" aria-label="区域 GIF 录制控制条">
  <div class="pill hud-glass">
    <div class="drag-handle" role="presentation" onmousedown={() => startWindowDragging()}>
      <span class="gif-dot"></span>
      <span class="badge-gif">GIF</span>
      <span class="mono timer">{formatDurationMmSs(Math.floor(gifState.elapsedMs / 1000))}</span>
    </div>

    <span class="mono stats">
      {gifState.frameCount} 帧 · {formatFileSize(gifState.estimatedBytes)}
    </span>

    <button
      type="button"
      class="hud-btn stop"
      disabled={busy || gifState.status === 'encoding'}
      aria-label="停止录制并编码导出 GIF89a 动图"
      onclick={handleStop}
    >
      {gifState.status === 'encoding' ? '编码中…' : '⏹ 保存 GIF'}
    </button>

    <button
      type="button"
      class="hud-btn cancel"
      disabled={busy}
      aria-label="取消本次 GIF 动图录制"
      onclick={handleCancel}
    >
      ✕
    </button>
  </div>
</div>

<style>
  .hud-root {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
  }

  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 10px 0 12px;
    border-radius: var(--radius-pill);
  }

  .drag-handle {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: grab;
  }

  .gif-dot {
    width: 9px;
    height: 9px;
    border-radius: 99px;
    background: #f97316;
    box-shadow: 0 0 0 3px rgba(249, 115, 22, 0.28);
  }

  .badge-gif {
    font-size: 10.5px;
    font-weight: 800;
    color: #fdba74;
  }

  .timer {
    font-size: 13px;
    font-weight: 700;
    color: #ffffff;
  }

  .stats {
    font-size: 11px;
    color: #cbd5e1;
  }

  .hud-btn {
    height: 28px;
    padding: 0 10px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 600;
    color: #ffffff;
    background: rgba(255, 255, 255, 0.14);
  }

  .hud-btn.stop {
    background: #ea580c;
  }

  .hud-btn.stop:hover:not(:disabled) {
    background: #c2410c;
  }

  .hud-btn.cancel {
    width: 28px;
    padding: 0;
    color: #fca5a5;
  }
</style>
