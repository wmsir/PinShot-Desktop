<script lang="ts">
  import { onMount } from 'svelte';
  import {
    cancelScreenRecording,
    getRecordingState,
    pauseOrResumeRecording,
    startWindowDragFromEvent,
    stopScreenRecording,
    subscribeEvent,
  } from '../lib/api';
  import { formatDurationMmSs, type RecordingState } from '../lib/types';

  let stateData = $state<RecordingState>({
    status: 'recording',
    elapsedSec: 0,
    countdownSec: 0,
    config: {
      isRegion: false,
      region: { x: 0, y: 0, width: 1920, height: 1080 },
      videoWidth: 1920,
      videoHeight: 1080,
      frameRate: 30,
      videoBitrate: 8_000_000,
      recordSystemAudio: true,
      recordMicrophone: false,
      displayId: 0,
      codecPreset: 'h264_mp4',
      qualityPreset: '1080p',
      countdownSeconds: 3,
    },
    outputFilePath: '',
    errorMessage: '',
    startedAt: 0,
  });

  let busy = $state(false);
  let errorTip = $state('');

  const isPaused = $derived(stateData.status === 'paused');
  const codecLabel = $derived(stateData.config.codecPreset === 'h265_mp4' ? 'H.265' : 'H.264');

  onMount(() => {
    let disposed = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    let unlisten: (() => void) | null = null;

    const refresh = async (): Promise<void> => {
      if (disposed) return;
      try {
        const next = await getRecordingState();
        if (!disposed) {
          stateData = next;
          if (next.errorMessage) errorTip = next.errorMessage;
        }
      } catch {
        // Ignore transient poll errors
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const fn = await subscribeEvent('recorder-bar-updated', () => {
        if (!disposed) void refresh();
      });
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
      timer = setInterval(refresh, 500);
    })();

    return () => {
      disposed = true;
      if (timer) clearInterval(timer);
      if (unlisten) unlisten();
    };
  });

  async function togglePause(): Promise<void> {
    if (busy) return;
    busy = true;
    errorTip = '';
    try {
      stateData = await pauseOrResumeRecording(!isPaused);
    } catch (err) {
      errorTip = String(err);
    } finally {
      busy = false;
    }
  }

  async function handleStop(): Promise<void> {
    if (busy) return;
    busy = true;
    errorTip = '';
    try {
      await stopScreenRecording();
    } catch (err) {
      errorTip = String(err);
    } finally {
      busy = false;
    }
  }

  async function handleCancel(): Promise<void> {
    if (busy) return;
    busy = true;
    errorTip = '';
    try {
      await cancelScreenRecording();
    } catch (err) {
      errorTip = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="hud-root" role="region" aria-label="录屏控制悬浮条">
  <div class="pill hud-glass">
    <div
      class="drag-handle"
      role="presentation"
      onmousedown={startWindowDragFromEvent}
    >
      <span class="rec-dot" class:paused={isPaused}></span>
      {#if stateData.status === 'countdown'}
        <span class="mono timer">准备 {stateData.countdownSec}s</span>
      {:else}
        <span class="mono timer">{formatDurationMmSs(stateData.elapsedSec)}</span>
      {/if}
    </div>

    <span class="meta-badge mono">
      {codecLabel} · {stateData.config.isRegion ? '区域' : stateData.config.qualityPreset.toUpperCase()}
    </span>

    <span class="audio-flags" title="音频轨道状态">
      {stateData.config.recordSystemAudio ? '🔊' : '🔇'}
      {stateData.config.recordMicrophone ? '🎙' : ''}
    </span>

    <button
      type="button"
      class="hud-btn"
      disabled={busy || stateData.status === 'countdown'}
      aria-label={isPaused ? '恢复屏幕录制' : '暂停屏幕录制'}
      onclick={togglePause}
    >
      {isPaused ? '▶ 恢复' : '⏸ 暂停'}
    </button>

    <button
      type="button"
      class="hud-btn stop"
      disabled={busy}
      aria-label="停止录屏并打开视频导出工作台"
      onclick={handleStop}
    >
      ⏹ 完成
    </button>

    <button
      type="button"
      class="hud-btn cancel"
      disabled={busy}
      aria-label="取消并放弃本次录屏"
      onclick={handleCancel}
    >
      ✕
    </button>
  </div>
  {#if errorTip}
    <div class="err-tip" role="alert" title={errorTip}>{errorTip}</div>
  {/if}
</div>

<style>
  .hud-root {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 4px;
  }

  .err-tip {
    max-width: 96%;
    padding: 2px 10px;
    border-radius: 6px;
    font-size: 11px;
    background: rgba(200, 30, 30, 0.9);
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
    gap: 7px;
    cursor: grab;
  }

  .rec-dot {
    width: 10px;
    height: 10px;
    border-radius: 99px;
    background: #ef4444;
    box-shadow: 0 0 0 3px rgba(239, 68, 68, 0.28);
    animation: pulse 1.2s ease-in-out infinite;
  }

  .rec-dot.paused {
    background: #f59e0b;
    box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.25);
    animation: none;
  }

  @keyframes pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.45;
    }
  }

  .timer {
    font-size: 13.5px;
    font-weight: 700;
    color: #ffffff;
    min-width: 46px;
  }

  .meta-badge {
    font-size: 10.5px;
    padding: 2px 7px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.12);
    color: #e2e8f0;
  }

  .audio-flags {
    font-size: 12px;
  }

  .hud-btn {
    height: 28px;
    padding: 0 10px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 600;
    color: #f8fafc;
    background: rgba(255, 255, 255, 0.14);
  }

  .hud-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .hud-btn.stop {
    background: #dc2626;
    color: #ffffff;
  }

  .hud-btn.stop:hover:not(:disabled) {
    background: #b91c1c;
  }

  .hud-btn.cancel {
    width: 28px;
    padding: 0;
    color: #fca5a5;
  }
</style>
