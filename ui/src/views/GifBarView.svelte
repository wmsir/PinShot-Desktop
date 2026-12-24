<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    cancelGifRecording,
    getAppSettings,
    getGifRecordingState,
    resolveSaveTargetPath,
    setGifRecordingPaused,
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
    status: 'idle',
    region: { x: 0, y: 0, width: 640, height: 480 },
    frameCount: 0,
    elapsedMs: 0,
    estimatedBytes: 0,
    outputPath: '',
    statusMessage: '正在采集区域 GIF 帧…',
  });

  let busy = $state(false);
  let errorTip = $state('');
  let autoStopTriggered = false;

  onMount(() => {
    let disposed = false;
    let inFlight = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    const unlisteners: Array<() => void> = [];

    const stopPolling = (): void => {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
      }
    };

    const startPolling = (): void => {
      if (disposed || timer !== null) return;
      timer = setInterval(() => {
        void refresh();
      }, 300);
    };

    const refresh = async (): Promise<void> => {
      if (disposed || inFlight) return;
      inFlight = true;
      try {
        const next = await getGifRecordingState();
        if (disposed) return;
        gifState = next;
        if (next.status === 'recording') {
          autoStopTriggered = false;
          startPolling();
        } else if (next.status === 'encoding') {
          startPolling();
          if (!busy && !autoStopTriggered) {
            autoStopTriggered = true;
            void handleStop();
          }
        } else {
          stopPolling();
        }
      } catch {
        // Ignore poll error
      } finally {
        inFlight = false;
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const subs = await Promise.all([
        subscribeEvent('gif-bar-updated', () => {
          autoStopTriggered = false;
          if (!disposed) void refresh();
        }),
        subscribeEvent('gif-bar-request-stop', () => {
          if (!disposed) void handleStop();
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      disposed = true;
      stopPolling();
      if (errorTipTimer) clearTimeout(errorTipTimer);
      for (const fn of unlisteners) fn();
    };
  });

  let errorTipTimer: ReturnType<typeof setTimeout> | null = null;
  function showErrorTip(msg: string): void {
    errorTip = msg;
    if (errorTipTimer) clearTimeout(errorTipTimer);
    if (!msg) return;
    errorTipTimer = setTimeout(() => {
      errorTip = '';
      errorTipTimer = null;
    }, 3800);
  }

  async function handleStop(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    let pausedForDialog = false;
    try {
      const st = await getAppSettings();
      if (!st.autoSaveToDownloadDir && gifState.status !== 'encoding') {
        pausedForDialog = await setGifRecordingPaused(true).catch(() => false);
      }
      const baseName = previewFilenameTemplate(st.filenameTemplate, 'gif');
      const targetPath = await resolveSaveTargetPath(
        st.autoSaveToDownloadDir,
        baseName,
        'gif',
        'GIF 动图'
      );
      if (targetPath === null) {
        if (pausedForDialog) {
          await setGifRecordingPaused(false).catch(() => {});
        }
        // When max duration already moved the recorder into `'encoding'`, keep
        // `autoStopTriggered = true` so the 300ms poller does not reopen the Save dialog forever;
        // the user can click "保存 GIF" or "✕" whenever ready.
        if (gifState.status !== 'encoding') {
          autoStopTriggered = false;
        }
        busy = false;
        return;
      }
      await stopGifRecording(targetPath);
    } catch (err) {
      if (pausedForDialog) {
        await setGifRecordingPaused(false).catch(() => {});
      }
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleCancel(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      await cancelGifRecording();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }
  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229 || busy) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleCancel();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void handleStop();
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} onkeydown={handleKeyDown} />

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
      disabled={busy}
      aria-label="停止录制并导出 GIF 动图"
      onclick={handleStop}
    >
      <Icon name={busy && gifState.status === 'encoding' ? 'loader' : 'square'} size={11} />
      {busy && gifState.status === 'encoding' ? '编码中…' : '保存 GIF'}
    </button>

    <button
      type="button"
      class="hud-btn cancel"
      disabled={busy}
      aria-label="取消本次 GIF 动图录制"
      onclick={handleCancel}
    >
      <Icon name="x" size={13} />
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
    background: var(--hud-surface);
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .hud-root {
    position: relative;
    width: 100%;
    height: 100%;
    background: var(--hud-surface);
    color: var(--text-on-hud);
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
    color: var(--text-on-hud);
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
    justify-content: space-between;
    gap: 8px;
    padding: 0 12px;
    border-radius: 0;
    background: linear-gradient(180deg, var(--hud-surface-elevated) 0%, var(--hud-surface) 100%);
    border: 1px solid var(--hud-border);
    box-sizing: border-box;
    white-space: nowrap;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }

  .pill::-webkit-scrollbar {
    display: none;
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-on-hud);
    background: var(--bg-hud-hover);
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
