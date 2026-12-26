<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    cancelScrollCapture,
    finishScrollCapture,
    frameUrl,
    getAppSettings,
    getScrollProgress,
    resolveSaveTargetPath,
    startWindowDragFromEvent,
    subscribeEvent,
    toggleScrollAuto,
  } from '../lib/api';
  import {
    DEFAULT_MAX_SCROLL_HEIGHT_PX,
    previewFilenameTemplate,
    type ScrollStitchProgress,
  } from '../lib/types';
  import {
    setScrollCaptureDirection,
    startAutoScrollDriver,
    stopAutoScrollDriver,
    type ScrollCaptureDirection,
    type ScrollSpeedPresetId,
  } from '../lib/apiCaptureUltimate';

  let progress = $state<ScrollStitchProgress>({
    sessionId: '',
    status: 'capturing',
    region: { x: 0, y: 0, width: 800, height: 600 },
    frameCount: 0,
    mergedFrames: 0,
    outputWidth: 0,
    outputHeight: 0,
    maxHeightPx: DEFAULT_MAX_SCROLL_HEIGHT_PX,
    previewFrameId: '',
    resultFrameId: '',
    statusMessage: '鼠标保持在选区内自动滚轮；移出选区自动暂停，方便点击保存',
    stickyHeaderPx: 0,
    stickyFooterPx: 0,
    autoScrollActive: false,
  });

  let busy = $state(false);
  let previewSeq = $state(0);
  let errorTip = $state('');
  let direction = $state<ScrollCaptureDirection>('vertical');
  let speedPreset = $state<ScrollSpeedPresetId>('normal');
  let switchingDirection = $state(false);

  const SPEED_OPTIONS: Array<{ id: ScrollSpeedPresetId; label: string }> = [
    { id: 'slow', label: '慢' },
    { id: 'normal', label: '标准' },
    { id: 'fast', label: '快' },
  ];

  onMount(() => {
    let disposed = false;
    let inFlight = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    let unlisten: (() => void) | null = null;
    let unlistenReachedEnd: (() => void) | null = null;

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
      }, 400);
    };

    const refresh = async (): Promise<void> => {
      if (disposed || inFlight) return;
      inFlight = true;
      try {
        const next = await getScrollProgress();
        if (disposed) return;
        if (next.mergedFrames !== progress.mergedFrames) {
          previewSeq += 1;
        }
        progress = next;
        if (next.sessionId && next.status === 'capturing') {
          startPolling();
        } else {
          stopPolling();
        }
      } catch {
        // Ignore poll warning
      } finally {
        inFlight = false;
      }
    };

    void (async () => {
      await refresh();
      if (disposed) return;
      const fn = await subscribeEvent('scroll-hud-updated', () => {
        if (!disposed) void refresh();
      });
      const fnEnd = await subscribeEvent('scroll-auto-reached-bottom', () => {
        if (!disposed && !busy && progress.mergedFrames > 0) {
          void handleFinish('copy');
        }
      });
      if (disposed) {
        fn();
        fnEnd();
        return;
      }
      unlisten = fn;
      unlistenReachedEnd = fnEnd;
    })();

    return () => {
      disposed = true;
      stopPolling();
      if (unlisten) unlisten();
      if (unlistenReachedEnd) unlistenReachedEnd();
    };
  });

  async function handleToggleAuto(): Promise<void> {
    errorTip = '';
    try {
      if (progress.autoScrollActive) {
        await stopAutoScrollDriver().catch(() => null);
        progress = await toggleScrollAuto(false);
      } else {
        await startAutoScrollDriver(speedPreset, direction).catch(() => null);
        progress = await getScrollProgress().catch(() => toggleScrollAuto(true));
      }
    } catch (err) {
      errorTip = String(err);
    }
  }

  async function handleSelectSpeed(nextSpeed: ScrollSpeedPresetId): Promise<void> {
    speedPreset = nextSpeed;
    errorTip = '';
    if (progress.autoScrollActive) {
      try {
        await startAutoScrollDriver(nextSpeed, direction);
        progress = await getScrollProgress();
      } catch (err) {
        errorTip = String(err);
      }
    }
  }

  async function handleSwitchDirection(nextDir: ScrollCaptureDirection): Promise<void> {
    if (busy || switchingDirection || direction === nextDir) return;
    switchingDirection = true;
    errorTip = '';
    try {
      direction = nextDir;
      progress = await setScrollCaptureDirection(nextDir, speedPreset);
      previewSeq += 1;
    } catch (err) {
      errorTip = String(err);
    } finally {
      switchingDirection = false;
    }
  }

  async function handleFinish(action: 'save' | 'pin' | 'copy' | 'annotate'): Promise<void> {
    if (busy) return;
    busy = true;
    errorTip = '';
    try {
      let targetPath: string | undefined = undefined;
      if (action === 'save') {
        const st = await getAppSettings();
        const ext = st.exportFormat === 'jpeg' ? 'jpg' : st.exportFormat;
        const baseName = previewFilenameTemplate(st.filenameTemplate, 'scroll');
        const picked = await resolveSaveTargetPath(
          st.autoSaveToDownloadDir,
          baseName,
          ext,
          `${ext.toUpperCase()} 长截图`
        );
        if (picked === null) {
          busy = false;
          return;
        }
        targetPath = picked;
      }
      await finishScrollCapture(action, targetPath);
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
      await cancelScrollCapture();
    } catch (err) {
      errorTip = String(err);
    } finally {
      busy = false;
    }
  }
  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void handleCancel();
    } else if (e.key === 'Enter' && !busy && progress.mergedFrames > 0) {
      e.preventDefault();
      void handleFinish('copy');
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} onkeydown={handleKeyDown} />

<div class="scroll-root" role="region" aria-label="滚动长截图实时拼接悬浮面板">
  <div class="head" role="presentation" onmousedown={startWindowDragFromEvent}>
    <div class="title-row">
      <span class="dot"></span>
      <strong>{direction === 'horizontal' ? '横向宽表全景拼接中' : '滚动长截图拼接中'}</strong>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="取消并退出滚动长截图"
      onclick={handleCancel}
    >
      <Icon name="x" size={13} />
    </button>
  </div>

  <p class="hint">
    {progress.statusMessage || '鼠标保持在选区内自动滚轮；移出选区自动暂停，方便点击保存'}
  </p>

  <div class="mode-strip" role="group" aria-label="切换纵向长图或横向宽表拼接方向">
    <button
      type="button"
      class="seg-pill"
      class:active={direction === 'vertical'}
      disabled={busy || switchingDirection}
      aria-pressed={direction === 'vertical'}
      aria-label="切换为纵向长图拼接模式"
      onclick={() => void handleSwitchDirection('vertical')}
    >
      ↕ 纵向长图
    </button>
    <button
      type="button"
      class="seg-pill"
      class:active={direction === 'horizontal'}
      disabled={busy || switchingDirection}
      aria-pressed={direction === 'horizontal'}
      aria-label="切换为横向宽表全景拼接模式"
      onclick={() => void handleSwitchDirection('horizontal')}
    >
      ↔ 横向宽表
    </button>
  </div>

  <div class="stats mono">
    <span>已采集 {progress.frameCount} 帧 · 有效拼接 {progress.mergedFrames} 帧</span>
    <span>
      输出 {progress.outputWidth}×{progress.outputHeight} / {progress.maxHeightPx}px
    </span>
  </div>

  {#if progress.stickyHeaderPx > 0 || progress.stickyFooterPx > 0}
    <div class="sticky-badge">
      已自动剔除固定栏：顶栏 {progress.stickyHeaderPx}px · 底栏 {progress.stickyFooterPx}px
    </div>
  {/if}

  {#if errorTip}
    <div class="err-banner" role="alert">{errorTip}</div>
  {/if}

  <div class="preview-box">
    {#if progress.previewFrameId}
      <img
        src={`${frameUrl(progress.previewFrameId)}?v=${previewSeq}`}
        alt="实时拼接长截图预览"
        class="preview-img"
      />
    {:else}
      <div class="preview-empty">等待首帧画面拼接预览…</div>
    {/if}
  </div>

  <div class="controls">
    <div class="auto-row">
      <button
        type="button"
        class="hud-btn auto-main"
        class:active={progress.autoScrollActive}
        aria-pressed={progress.autoScrollActive}
        aria-label={progress.autoScrollActive ? '暂停自动匀速滚动' : '开启自动匀速滚动'}
        onclick={handleToggleAuto}
      >
        <Icon name={progress.autoScrollActive ? 'pause' : 'play'} size={12} />
        {progress.autoScrollActive ? '暂停匀速滚动' : '自动匀速滚动'}
      </button>

      <div class="speed-group" role="group" aria-label="自动滚动速度档位">
        {#each SPEED_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="speed-pill"
            class:active={speedPreset === opt.id}
            aria-pressed={speedPreset === opt.id}
            aria-label={`自动滚动速度：${opt.label}`}
            onclick={() => void handleSelectSpeed(opt.id)}
          >
            {opt.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="finish-row">
      <button
        type="button"
        class="hud-btn"
        disabled={busy || progress.mergedFrames === 0}
        aria-label="完成拼接并进入标注画布"
        onclick={() => handleFinish('annotate')}
      >
        <Icon name="edit" size={12} />
        标注
      </button>
      <button
        type="button"
        class="hud-btn"
        disabled={busy || progress.mergedFrames === 0}
        aria-label="完成拼接并置顶贴图"
        onclick={() => handleFinish('pin')}
      >
        <Icon name="pin" size={12} />
        贴图
      </button>
      <button
        type="button"
        class="hud-btn"
        disabled={busy || progress.mergedFrames === 0}
        aria-label="完成拼接并复制到系统剪贴板"
        title="完成并复制 (Enter)"
        onclick={() => handleFinish('copy')}
      >
        <Icon name="copy" size={12} />
        复制
      </button>
      <button
        type="button"
        class="hud-btn primary"
        disabled={busy || progress.mergedFrames === 0}
        aria-label="完成拼接并保存文件"
        onclick={() => handleFinish('save')}
      >
        <Icon name="save" size={12} />
        {direction === 'horizontal' ? '保存宽表' : '保存长图'}
      </button>
    </div>
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    background: var(--hud-surface);
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .scroll-root {
    width: 100%;
    height: 100%;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--hud-surface);
    border: 1px solid var(--hud-border);
    display: flex;
    flex-direction: column;
    gap: 8px;
    color: var(--text-on-hud);
    box-sizing: border-box;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: grab;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13.5px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: #38bdf8;
  }

  .close-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border-radius: 6px;
    color: var(--text-hud-muted);
  }

  .close-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .hint {
    margin: 0;
    font-size: 11.5px;
    color: #cbd5e1;
  }

  .stats {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11px;
    color: #94a3b8;
  }

  .sticky-badge {
    font-size: 11px;
    padding: 4px 8px;
    border-radius: 6px;
    background: rgba(56, 189, 248, 0.16);
    color: #bae6fd;
  }

  .err-banner {
    font-size: 11px;
    padding: 4px 8px;
    border-radius: 6px;
    background: rgba(200, 30, 30, 0.85);
    color: #ffffff;
  }

  .preview-box {
    flex: 1;
    min-height: 160px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.35);
    border: 1px solid rgba(255, 255, 255, 0.12);
    overflow-y: auto;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 6px;
  }

  .preview-img {
    width: 100%;
    height: auto;
    border-radius: 4px;
  }

  .preview-empty {
    margin: auto;
    font-size: 12px;
    color: #94a3b8;
  }

  .controls {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .mode-strip {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 4px;
    padding: 3px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
  }

  .seg-pill {
    height: 26px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: #cbd5e1;
    background: transparent;
  }

  .seg-pill:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  .seg-pill.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .auto-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .auto-main {
    flex: 1;
  }

  .speed-group {
    display: inline-flex;
    padding: 2px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.08);
    gap: 2px;
  }

  .speed-pill {
    height: 26px;
    padding: 0 8px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    color: #cbd5e1;
    background: transparent;
  }

  .speed-pill:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .speed-pill.active {
    background: rgba(56, 189, 248, 0.34);
    color: #e0f2fe;
  }

  .finish-row {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }

  .hud-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-on-hud);
    background: var(--bg-hud-hover);
  }

  .hud-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.22);
  }

  .hud-btn.active {
    background: rgba(56, 189, 248, 0.3);
    color: #e0f2fe;
  }

  .hud-btn.primary {
    background: #0850e0;
  }

  .hud-btn.primary:hover:not(:disabled) {
    background: #1d5ce0;
  }
</style>
