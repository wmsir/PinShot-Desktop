<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeTeleprompterWindow,
    getTeleprompterText,
    setTeleprompterText,
    startWindowDragFromEvent,
    subscribeEvent,
  } from '../lib/api';

  let scriptText = $state('');
  let editing = $state(false);
  let playing = $state(false);
  let scrollSpeed = $state(42); // px/sec
  let fontSize = $state(21);
  let textOpacity = $state(95);
  let scrollEl = $state<HTMLDivElement | null>(null);
  let rafId: number | null = null;
  let lastTick = 0;

  async function refreshText(): Promise<void> {
    try {
      const txt = await getTeleprompterText();
      scriptText = txt;
    } catch {
      // Keep local draft
    }
  }

  function stopAutoScroll(): void {
    playing = false;
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function startAutoScroll(): void {
    if (editing) {
      editing = false;
    }
    if (playing) return;
    playing = true;
    lastTick = performance.now();
    const tick = (now: number): void => {
      if (!playing) return;
      if (typeof document !== 'undefined' && document.hidden) {
        lastTick = now;
        rafId = requestAnimationFrame(tick);
        return;
      }
      const dt = Math.min(0.1, Math.max(0, (now - lastTick) / 1000));
      lastTick = now;
      if (scrollEl) {
        const nextTop = scrollEl.scrollTop + scrollSpeed * dt;
        const maxScroll = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
        if (nextTop >= maxScroll && maxScroll > 0) {
          scrollEl.scrollTop = maxScroll;
          stopAutoScroll();
          return;
        }
        scrollEl.scrollTop = nextTop;
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
  }

  function togglePlay(): void {
    if (playing) {
      stopAutoScroll();
    } else {
      startAutoScroll();
    }
  }

  function resetScroll(): void {
    stopAutoScroll();
    if (scrollEl) {
      scrollEl.scrollTop = 0;
    }
  }

  async function saveDraft(): Promise<void> {
    try {
      await setTeleprompterText(scriptText);
    } catch {
      // Ignore save failure in preview
    }
    editing = false;
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      if (editing) {
        void saveDraft();
      } else {
        stopAutoScroll();
        void closeTeleprompterWindow();
      }
      return;
    }
    if (editing) {
      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        void saveDraft();
      }
      return;
    }
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (e.key === ' ') {
      e.preventDefault();
      togglePlay();
    } else if (e.key === 'r' || e.key === 'R') {
      e.preventDefault();
      resetScroll();
    }
  }

  onMount(() => {
    let disposed = false;
    void refreshText();
    let unlisten: (() => void) | null = null;
    const onVisibility = () => {
      if (document.hidden && playing) {
        stopAutoScroll();
      }
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibility);
    }
    void (async () => {
      const fn = await subscribeEvent<boolean>('teleprompter-updated', () => {
        if (!disposed && !editing) {
          void refreshText();
        }
      });
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    })();
    return () => {
      disposed = true;
      stopAutoScroll();
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibility);
      }
      if (unlisten) unlisten();
    };
  });
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tp-shell" style:opacity={textOpacity / 100}>
  <header class="tp-bar" onmousedown={startWindowDragFromEvent}>
    <div class="tp-left">
      <span class="tp-badge" title="已启用系统底层防截屏属性，录屏视频流中完全不可见">
        <Icon name="teleprompter" size={12} />
        录屏隐形提词器
      </span>
      <span class="tp-sub">仅自己可见 · 不会录进视频</span>
    </div>
    <div class="tp-actions">
      <button
        type="button"
        class="tp-btn primary"
        aria-label={playing ? '暂停提词滚动' : '开始自动滚屏提词'}
        onclick={togglePlay}
      >
        <Icon name={playing ? 'pause' : 'play'} size={11} />
        {playing ? '暂停' : '滚动'}
      </button>
      <button
        type="button"
        class="tp-btn"
        aria-label="重置提词器到开头"
        onclick={resetScroll}
      >
        <Icon name="refresh" size={11} />
        回顶
      </button>
      <button
        type="button"
        class="tp-btn"
        class:active={editing}
        aria-label={editing ? '保存并切回阅读模式' : '编辑提词稿件'}
        onclick={() => (editing ? void saveDraft() : ((editing = true), stopAutoScroll()))}
      >
        <Icon name={editing ? 'check' : 'edit'} size={11} />
        {editing ? '完成' : '改稿'}
      </button>
      <button
        type="button"
        class="tp-btn close"
        aria-label="关闭录屏隐形提词器"
        onclick={async () => {
          stopAutoScroll();
          if (editing) {
            await saveDraft();
          }
          void closeTeleprompterWindow();
        }}
      >
        <Icon name="x" size={12} />
      </button>
    </div>
  </header>

  <div class="tp-body">
    {#if editing}
      <textarea
        class="tp-editor"
        bind:value={scriptText}
        placeholder="粘贴或输入您的演讲提纲、教程步骤或口播文案（Ctrl+Enter 保存，Space 自动滚动）…"
        aria-label="录屏提词器脚本文本框"
      ></textarea>
    {:else}
      <div class="tp-reader" bind:this={scrollEl} style:font-size="{fontSize}px">
        <div class="focus-line" aria-hidden="true"></div>
        <pre class="tp-content">{scriptText || '暂无提词稿件，点击右上角「改稿」输入，或在剪贴板历史中一键送入提词器。'}</pre>
        <div class="tp-pad-bottom"></div>
      </div>
    {/if}
  </div>

  <footer class="tp-footer">
    <label class="tp-slider">
      <span>速度</span>
      <input
        type="range"
        min="15"
        max="120"
        step="3"
        bind:value={scrollSpeed}
        aria-label="调整提词器滚动速度"
      />
      <span class="mono">{scrollSpeed}</span>
    </label>
    <label class="tp-slider">
      <span>字号</span>
      <input
        type="range"
        min="14"
        max="34"
        step="1"
        bind:value={fontSize}
        aria-label="调整提词器字体大小"
      />
      <span class="mono">{fontSize}px</span>
    </label>
    <label class="tp-slider">
      <span>亮度</span>
      <input
        type="range"
        min="45"
        max="100"
        step="5"
        bind:value={textOpacity}
        aria-label="调整提词器显示亮度"
      />
      <span class="mono">{textOpacity}%</span>
    </label>
    <span class="tp-hint mono">Space 滚/停 · Esc 关闭</span>
  </footer>
</div>

<style>
  .tp-shell {
    width: 100vw;
    height: 100vh;
    background: var(--hud-surface);
    color: var(--text-on-hud);
    display: flex;
    flex-direction: column;
    border: 1px solid var(--hud-border);
    overflow: hidden;
    user-select: none;
  }

  .tp-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    background: var(--hud-surface-elevated);
    border-bottom: 1px solid var(--hud-border);
    cursor: grab;
    flex-shrink: 0;
  }

  .tp-bar:active {
    cursor: grabbing;
  }

  .tp-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .tp-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: rgba(16, 185, 129, 0.2);
    color: #6ee7b7;
    white-space: nowrap;
  }

  .tp-sub {
    font-size: 10.5px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tp-actions {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .tp-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.1);
    color: #e2e8f0;
  }

  .tp-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }

  .tp-btn.primary {
    background: #2563eb;
    color: #ffffff;
  }

  .tp-btn.active {
    background: #0ea5e9;
    color: #082f49;
  }

  .tp-btn.close {
    width: 24px;
    padding: 0;
    color: #fca5a5;
  }

  .tp-body {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
  }

  .tp-editor {
    width: 100%;
    height: 100%;
    padding: 12px 14px;
    background: #0f172a;
    color: #f8fafc;
    border: none;
    outline: none;
    resize: none;
    font-size: 15px;
    line-height: 1.65;
    user-select: text;
  }

  .tp-reader {
    width: 100%;
    height: 100%;
    overflow-y: auto;
    padding: 18px 20px;
    position: relative;
    scroll-behavior: auto;
    user-select: text;
  }

  .focus-line {
    position: sticky;
    top: 28%;
    left: 0;
    right: 0;
    height: 0;
    border-top: 1px dashed rgba(56, 189, 248, 0.35);
    pointer-events: none;
  }

  .tp-content {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: 'Segoe UI Variable', 'PingFang SC', 'Microsoft YaHei UI', sans-serif;
    line-height: 1.72;
    font-weight: 500;
    color: #f8fafc;
  }

  .tp-pad-bottom {
    height: 100px;
  }

  .tp-footer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    padding: 5px 10px;
    background: #111c33;
    border-top: 1px solid rgba(148, 163, 184, 0.18);
    flex-shrink: 0;
  }

  .tp-slider {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    color: #cbd5e1;
  }

  .tp-slider input[type='range'] {
    width: 64px;
    accent-color: #38bdf8;
  }

  .tp-hint {
    margin-left: auto;
    font-size: 10px;
    color: #64748b;
  }
</style>
