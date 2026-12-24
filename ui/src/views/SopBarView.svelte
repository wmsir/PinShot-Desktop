<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    cancelSopRecording,
    captureSopManualStep,
    finishSopRecording,
    getSopRecordingState,
    pauseOrResumeSopRecording,
    setSopCaptureActiveWindow,
    startWindowDragFromEvent,
    subscribeEvent,
    undoLastSopStep,
  } from '../lib/api';
  import { formatDurationMmSs, type SopRecorderState } from '../lib/types';

  let sopState = $state<SopRecorderState>({
    status: 'recording',
    sessionId: '',
    title: '操作步骤手册',
    stepCount: 0,
    elapsedMs: 0,
    captureActiveWindow: true,
    capturedHistoryIds: [],
    lastStepTitle: '',
    statusMessage: '点击任意界面自动捕获步骤',
  });

  let busy = $state(false);
  let errorTip = $state('');

  const isPaused = $derived(sopState.status === 'paused');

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
      }, 1000);
    };

    const refresh = async (): Promise<void> => {
      if (disposed || inFlight) return;
      inFlight = true;
      try {
        const next = await getSopRecordingState();
        if (disposed) return;
        if (next.status !== 'idle') {
          sopState = next;
          startPolling();
        } else {
          stopPolling();
        }
      } catch {
        // Non-fatal poll skip
      } finally {
        inFlight = false;
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const subs = await Promise.all([
        subscribeEvent<SopRecorderState>('sop-recorder-updated', (payload) => {
          if (!disposed && payload && typeof payload === 'object') {
            sopState = payload;
            if (payload.status === 'idle') stopPolling();
            else startPolling();
          }
        }),
        subscribeEvent('sop-bar-updated', () => {
          if (!disposed) void refresh();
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

  async function handlePauseToggle(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      sopState = await pauseOrResumeSopRecording();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleManualStep(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      sopState = await captureSopManualStep();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleUndoStep(): Promise<void> {
    if (busy || sopState.stepCount === 0) return;
    busy = true;
    showErrorTip('');
    try {
      sopState = await undoLastSopStep();
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleToggleCaptureMode(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      sopState = await setSopCaptureActiveWindow(!sopState.captureActiveWindow);
    } catch (err) {
      showErrorTip(String(err));
    } finally {
      busy = false;
    }
  }

  async function handleFinish(): Promise<void> {
    if (busy) return;
    busy = true;
    showErrorTip('');
    try {
      await finishSopRecording();
    } catch (err) {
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
      await cancelSopRecording();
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
      void handleFinish();
    } else if (e.key === ' ') {
      e.preventDefault();
      void handlePauseToggle();
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} onkeydown={handleKeyDown} />

<div class="hud-root" role="region" aria-label="SOP 点击自动录制悬浮条">
  <div class="pill" title="正常操作目标软件，每次鼠标左键点击将自动截图并高亮步骤序号">
    <div
      class="drag-handle"
      role="presentation"
      onmousedown={startWindowDragFromEvent}
    >
      <span class="rec-dot" class:paused={isPaused}></span>
      <span class="mono step-count">已录 {sopState.stepCount} 步</span>
      <span class="mono timer">{formatDurationMmSs(Math.floor(sopState.elapsedMs / 1000))}</span>
    </div>

    {#if sopState.lastStepTitle}
      <span class="last-step-chip" title={sopState.lastStepTitle}>
        {sopState.lastStepTitle}
      </span>
    {/if}

    <button
      type="button"
      class="hud-btn mode-chip"
      disabled={busy}
      title={sopState.captureActiveWindow ? '当前仅裁切目标应用窗口，点击切换为完整屏幕' : '当前捕获完整屏幕，点击切换为仅裁切目标应用窗口'}
      aria-label="切换 SOP 步骤捕获范围为仅当前窗口或全屏幕"
      onclick={handleToggleCaptureMode}
    >
      {sopState.captureActiveWindow ? '仅窗口' : '全屏幕'}
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy}
      title="手动补录当前屏幕画面为一个新步骤"
      aria-label="手动补录当前画面为 SOP 步骤"
      onclick={handleManualStep}
    >
      + 补录
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy || sopState.stepCount === 0}
      title="撤回并删除上一步误点截图（步骤序号自动回退）"
      aria-label="撤回并删除上一步捕获的 SOP 截图"
      onclick={handleUndoStep}
    >
      ↶ 撤回
    </button>

    <button
      type="button"
      class="hud-btn"
      disabled={busy}
      aria-label={isPaused ? '继续 SOP 点击自动捕获' : '暂停 SOP 点击自动捕获'}
      onclick={handlePauseToggle}
    >
      {isPaused ? '继续' : '暂停'}
    </button>

    <button
      type="button"
      class="hud-btn finish"
      disabled={busy}
      aria-label="完成 SOP 录制并自动打开图文手册编排窗口"
      onclick={handleFinish}
    >
      完成生成手册
    </button>

    <button
      type="button"
      class="hud-btn cancel"
      disabled={busy}
      aria-label="取消并退出本次 SOP 步骤录制"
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
    gap: 7px;
    cursor: grab;
    flex-shrink: 0;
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

  .step-count {
    font-size: 13px;
    font-weight: 700;
    color: #ffffff;
  }

  .timer {
    font-size: 12px;
    color: #94a3b8;
  }

  .last-step-chip {
    max-width: 148px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: #bae6fd;
    background: rgba(56, 189, 248, 0.14);
    border: 1px solid rgba(56, 189, 248, 0.28);
    border-radius: 99px;
    padding: 2px 8px;
    flex-shrink: 1;
  }

  .hud-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    border: none;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-on-hud);
    background: var(--bg-hud-hover);
    cursor: pointer;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .hud-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .hud-btn.mode-chip {
    background: rgba(56, 189, 248, 0.18);
    color: #bae6fd;
  }

  .hud-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .hud-btn.finish {
    background: #2563eb;
    color: #ffffff;
  }

  .hud-btn.finish:hover:not(:disabled) {
    background: #1d4ed8;
  }

  .hud-btn.cancel {
    width: 28px;
    padding: 0;
    color: #fca5a5;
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
</style>
