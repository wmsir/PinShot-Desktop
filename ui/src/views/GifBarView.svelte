<script lang="ts">
  import { onMount } from 'svelte';
  import {
    cancelGifRecording,
    getAppSettings,
    getGifRecordingState,
    resolveSaveTargetPath,
    startWindowDragFromEvent,
    stopGifRecording,
    subscribeEvent,
  } from '../lib/api';
  import {
    formatDurationMmSs,
    formatFileSize,
    previewFilenameTemplate,
    type GifRecordingState,
  } from '../lib/types';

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
  let errorTip = $state('');

  onMount(() => {
    let disposed = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    let unlisten: (() => void) | null = null;

    const refresh = async (): Promise<void> => {
      if (disposed) return;
      try {
        const next = await getGifRecordingState();
        if (!disposed) gifState = next;
      } catch {
        // Ignore poll error
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const fn = await subscribeEvent('gif-bar-updated', () => {
        if (!disposed) void refresh();
      });
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
      timer = setInterval(refresh, 350);
    })();

    return () => {
      disposed = true;
      if (timer) clearInterval(timer);
      if (unlisten) unlisten();
    };
  });

  async function handleStop(): Promise<void> {
    if (busy) return;
    busy = true;
    errorTip = '';
    try {
      const st = await getAppSettings();
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'gif');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        'gif',
        'GIF 动图'
      );
      if (targetPath === null) {
        busy = false;
        return;
      }
      await stopGifRecording(targetPath);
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
      await cancelGifRecording();
    } catch (err) {
      errorTip = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} />

<div class="hud-root" role="region" aria-label="区域 GIF 录制控制条">
  <div class="pill">
    <div class="drag-handle" role="presentation" onmousedown={startWindowDragFromEvent}>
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
      aria-label="停止录制并导出 GIF 动图"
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
  {#if errorTip}
    <div class="err-tip" role="alert" title={errorTip}>{errorTip}</div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    width: 100%;
    height: 100%;
    background: #0f172a;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .hud-root {
    position: relative;
    width: 100%;
    height: 100%;
    background: #0f172a;
    display: flex;
    align-items: stretch;
    justify-content: stretch;
    padding: 0;
    box-sizing: border-box;
  }

  .err-tip {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 2px;
    padding: 2px 8px;
    border-radius: 4px;
    font-size: 11px;
    text-align: center;
    background: rgba(200, 30, 30, 0.94);
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .pill {
    width: 100%;
    height: 100%;
    min-height: 56px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 0 12px;
    border-radius: 0;
    background: linear-gradient(180deg, #162033 0%, #0f172a 100%);
    border: 1px solid rgba(148, 163, 184, 0.24);
    box-sizing: border-box;
    white-space: nowrap;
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
