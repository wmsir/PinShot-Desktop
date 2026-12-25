<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import {
    closeQuickAccessOverlay,
    dismissQuickAccessItem,
    frameUrl,
    getAppSettings,
    getQuickAccessItems,
    quickAccessAnnotateItem,
    quickAccessCopyItem,
    quickAccessDeleteItem,
    quickAccessOcrItem,
    quickAccessPinItem,
    quickAccessRevealItem,
    quickAccessSaveItem,
    quickAccessUploadItem,
    subscribeEvent,
  } from '../lib/api';
  import type { AppSettings, QuickAccessItem } from '../lib/types';

  let items = $state<QuickAccessItem[]>([]);
  let activeIndex = $state(0);
  let lockedOpen = $state(false);
  let hovered = $state(false);
  let autoDismissSec = $state(8);
  let remainingMs = $state(8000);
  let busyAction = $state('');
  let feedbackText = $state('');
  let feedbackKind = $state<'ok' | 'err'>('ok');
  let feedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let tickTimer: ReturnType<typeof setInterval> | null = null;

  const activeItem = $derived<QuickAccessItem | null>(
    items.length > 0 ? items[Math.min(activeIndex, items.length - 1)] : null
  );
  const progressPct = $derived(
    autoDismissSec > 0 && !lockedOpen
      ? Math.max(0, Math.min(100, (remainingMs / (autoDismissSec * 1000)) * 100))
      : 100
  );

  function showFeedback(text: string, kind: 'ok' | 'err' = 'ok'): void {
    feedbackText = text;
    feedbackKind = kind;
    if (feedbackTimer) clearTimeout(feedbackTimer);
    feedbackTimer = setTimeout(() => {
      feedbackText = '';
    }, 2200);
  }

  function resetCountdown(): void {
    remainingMs = autoDismissSec > 0 ? autoDismissSec * 1000 : 0;
  }

  function applyItems(next: QuickAccessItem[]): void {
    const prevTopId = items[0]?.id ?? '';
    items = next;
    if (next.length === 0) {
      activeIndex = 0;
      return;
    }
    if (next[0].id !== prevTopId) {
      activeIndex = 0;
      resetCountdown();
    } else if (activeIndex >= next.length) {
      activeIndex = next.length - 1;
    }
  }

  async function runAction(label: string, fn: () => Promise<void>): Promise<void> {
    if (busyAction || !activeItem) return;
    busyAction = label;
    resetCountdown();
    try {
      await fn();
    } catch (err) {
      showFeedback(err instanceof Error ? err.message : String(err), 'err');
    } finally {
      busyAction = '';
    }
  }

  async function handleCopy(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('copy', async () => {
      await quickAccessCopyItem(id);
      showFeedback('已复制到剪贴板');
    });
  }

  async function handleSave(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('save', async () => {
      await quickAccessSaveItem(id);
      showFeedback('已保存到本地目录');
    });
  }

  async function handleAnnotate(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('annotate', async () => {
      await quickAccessAnnotateItem(id);
    });
  }

  async function handlePin(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('pin', async () => {
      await quickAccessPinItem(id);
    });
  }

  async function handleOcr(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('ocr', async () => {
      await quickAccessOcrItem(id);
      showFeedback('文字识别结果已打开');
    });
  }

  async function handleUpload(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('upload', async () => {
      await quickAccessUploadItem(id);
      showFeedback('已上传并复制链接');
    });
  }

  async function handleReveal(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('reveal', async () => {
      await quickAccessRevealItem(id);
    });
  }

  async function handleDelete(): Promise<void> {
    if (!activeItem) return;
    const id = activeItem.id;
    await runAction('delete', async () => {
      const rest = await quickAccessDeleteItem(id);
      applyItems(rest);
    });
  }

  async function handleDismissCurrent(): Promise<void> {
    if (!activeItem) {
      await closeQuickAccessOverlay();
      return;
    }
    const rest = await dismissQuickAccessItem(activeItem.id);
    applyItems(rest);
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void closeQuickAccessOverlay();
    } else if (e.key === 'Enter' && activeItem) {
      e.preventDefault();
      void handleAnnotate();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && activeItem) {
      e.preventDefault();
      void handleCopy();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && activeItem) {
      e.preventDefault();
      void handleSave();
    }
  }

  onMount(() => {
    let disposed = false;
    let unlistenItems: (() => void) | null = null;
    let unlistenSettings: (() => void) | null = null;

    void (async () => {
      try {
        const [initialItems, settings] = await Promise.all([
          getQuickAccessItems(),
          getAppSettings().catch(() => null),
        ]);
        if (disposed) return;
        if (settings && typeof settings.quickAccessAutoDismissSec === 'number') {
          autoDismissSec = settings.quickAccessAutoDismissSec;
        }
        applyItems(initialItems);
        resetCountdown();
      } catch {
        // ignore cold-boot errors
      }

      const un1 = await subscribeEvent<QuickAccessItem[]>('quick-access-updated', (next) => {
        if (!disposed && Array.isArray(next)) {
          applyItems(next);
        }
      });
      const un2 = await subscribeEvent<AppSettings>('settings-updated', (s) => {
        if (!disposed && s && typeof s.quickAccessAutoDismissSec === 'number') {
          autoDismissSec = s.quickAccessAutoDismissSec;
          resetCountdown();
        }
      });
      if (disposed) {
        un1();
        un2();
      } else {
        unlistenItems = un1;
        unlistenSettings = un2;
      }
    })();

    tickTimer = setInterval(() => {
      if (disposed || hovered || lockedOpen || busyAction || autoDismissSec <= 0 || items.length === 0) {
        return;
      }
      remainingMs = Math.max(0, remainingMs - 100);
      if (remainingMs === 0) {
        void closeQuickAccessOverlay();
      }
    }, 100);

    return () => {
      disposed = true;
      if (unlistenItems) unlistenItems();
      if (unlistenSettings) unlistenSettings();
      if (feedbackTimer) clearTimeout(feedbackTimer);
      if (tickTimer) clearInterval(tickTimer);
    };
  });
</script>

<svelte:window onkeydown={handleKeyDown} oncontextmenu={(e) => e.preventDefault()} />

<section
  class="qa-shell"
  aria-label="截图快速访问悬浮预览卡"
  onmouseenter={() => {
    hovered = true;
  }}
  onmouseleave={() => {
    hovered = false;
  }}
>
  {#if activeItem}
    <header class="qa-head">
      <div class="qa-meta">
        <span class="qa-status">{feedbackText || activeItem.actionLabel}</span>
        <span class="qa-dim mono">{activeItem.width}×{activeItem.height} · {activeItem.formatLabel}</span>
      </div>
      <div class="qa-head-btns">
        {#if items.length > 1}
          <div class="qa-pager" role="group" aria-label="切换多张截图预览">
            <button
              type="button"
              class="icon-btn"
              disabled={activeIndex <= 0}
              aria-label="上一张截图"
              onclick={() => {
                activeIndex = Math.max(0, activeIndex - 1);
                resetCountdown();
              }}
            >
              ‹
            </button>
            <span class="qa-page-num mono">{activeIndex + 1}/{items.length}</span>
            <button
              type="button"
              class="icon-btn"
              disabled={activeIndex >= items.length - 1}
              aria-label="下一张截图"
              onclick={() => {
                activeIndex = Math.min(items.length - 1, activeIndex + 1);
                resetCountdown();
              }}
            >
              ›
            </button>
          </div>
        {/if}
        <button
          type="button"
          class="icon-btn"
          class:active={lockedOpen}
          title={lockedOpen ? '已锁定常驻（点击恢复自动收起）' : '锁定悬浮窗不自动收起'}
          aria-label={lockedOpen ? '取消锁定快速访问预览窗' : '锁定快速访问预览窗不自动收起'}
          aria-pressed={lockedOpen}
          onclick={() => {
            lockedOpen = !lockedOpen;
            if (!lockedOpen) resetCountdown();
          }}
        >
          <Icon name={lockedOpen ? 'lock' : 'unlock'} size={13} />
        </button>
        <button
          type="button"
          class="icon-btn"
          title="关闭当前预览 (Esc)"
          aria-label="关闭快速访问预览窗"
          onclick={handleDismissCurrent}
        >
          <Icon name="x" size={14} />
        </button>
      </div>
    </header>

    <button
      type="button"
      class="qa-preview"
      aria-label="点击进入标注与美化编辑"
      onclick={handleAnnotate}
    >
      <img
        src={frameUrl(activeItem.frameId)}
        alt={activeItem.title}
        class="qa-thumb"
        draggable="false"
      />
      <span class="qa-preview-hint">
        <Icon name="edit" size={13} />
        <span>点击进入标注与美化</span>
      </span>
      {#if autoDismissSec > 0 && !lockedOpen}
        <span class="qa-progress" style:width={`${progressPct}%`} aria-hidden="true"></span>
      {/if}
    </button>

    <div class="qa-actions-primary" role="toolbar" aria-label="快捷操作">
      <button
        type="button"
        class="act-btn primary"
        disabled={Boolean(busyAction)}
        aria-label="复制截图到剪贴板"
        onclick={handleCopy}
      >
        <Icon name="copy" size={13} />
        <span>复制</span>
      </button>
      <button
        type="button"
        class="act-btn"
        disabled={Boolean(busyAction)}
        aria-label="保存截图到本地目录"
        onclick={handleSave}
      >
        <Icon name="save" size={13} />
        <span>保存</span>
      </button>
      <button
        type="button"
        class="act-btn"
        disabled={Boolean(busyAction)}
        aria-label="标注与美化当前截图"
        onclick={handleAnnotate}
      >
        <Icon name="edit" size={13} />
        <span>标注</span>
      </button>
      <button
        type="button"
        class="act-btn"
        disabled={Boolean(busyAction)}
        aria-label="将当前截图置顶贴图到桌面"
        onclick={handlePin}
      >
        <Icon name="pin" size={13} />
        <span>贴图</span>
      </button>
    </div>

    <div class="qa-actions-secondary" role="toolbar" aria-label="更多操作">
      <button
        type="button"
        class="sub-btn"
        disabled={Boolean(busyAction)}
        aria-label="离线识字提取文字"
        onclick={handleOcr}
      >
        <Icon name="scan-text" size={12} />
        <span>识字</span>
      </button>
      <button
        type="button"
        class="sub-btn"
        disabled={Boolean(busyAction)}
        aria-label="上传图床并复制链接"
        onclick={handleUpload}
      >
        <Icon name="upload" size={12} />
        <span>上传</span>
      </button>
      <button
        type="button"
        class="sub-btn"
        disabled={Boolean(busyAction) || !activeItem.savedPath}
        title={activeItem.savedPath ? activeItem.savedPath : '保存后可在文件夹中定位'}
        aria-label="在系统文件夹中定位"
        onclick={handleReveal}
      >
        <Icon name="folder" size={12} />
        <span>位置</span>
      </button>
      <button
        type="button"
        class="sub-btn danger"
        disabled={Boolean(busyAction)}
        aria-label="删除当前预览并移入回收站"
        onclick={handleDelete}
      >
        <Icon name="trash" size={12} />
        <span>删除</span>
      </button>
    </div>

    {#if feedbackText && feedbackKind === 'err'}
      <div class="qa-err" role="alert">{feedbackText}</div>
    {/if}
  {:else}
    <div class="qa-empty">
      <span>暂无最近截图</span>
      <button
        type="button"
        class="act-btn"
        aria-label="关闭快速访问窗"
        onclick={() => closeQuickAccessOverlay()}
      >
        关闭
      </button>
    </div>
  {/if}
</section>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }

  .qa-shell {
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 11px;
    background: linear-gradient(180deg, var(--hud-surface-elevated) 0%, var(--hud-surface) 100%);
    border: 1px solid var(--hud-border);
    color: #f8fafc;
    user-select: none;
  }

  .qa-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 24px;
  }

  .qa-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .qa-status {
    font-size: 12px;
    font-weight: 700;
    color: #f8fafc;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qa-dim {
    font-size: 10.5px;
    color: #94a3b8;
    font-variant-numeric: tabular-nums;
  }

  .qa-head-btns {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .qa-pager {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 3px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
  }

  .qa-page-num {
    font-size: 10.5px;
    color: #cbd5e1;
    padding: 0 2px;
  }

  .icon-btn {
    width: 24px;
    height: 24px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
    color: #cbd5e1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .icon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .icon-btn.active {
    background: rgba(56, 189, 248, 0.22);
    border-color: rgba(56, 189, 248, 0.5);
    color: #38bdf8;
  }

  .icon-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .qa-preview {
    position: relative;
    flex: 1;
    min-height: 118px;
    width: 100%;
    padding: 4px;
    border-radius: 9px;
    border: 1px solid rgba(148, 163, 184, 0.22);
    background: radial-gradient(circle at 50% 50%, rgba(30, 41, 59, 0.9), rgba(15, 23, 42, 0.98));
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    cursor: pointer;
  }

  .qa-thumb {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 5px;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.38);
  }

  .qa-preview-hint {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    background: rgba(15, 23, 42, 0.64);
    color: #f8fafc;
    font-size: 12px;
    font-weight: 600;
    opacity: 0;
    transition: opacity 150ms ease;
  }

  .qa-preview:hover .qa-preview-hint,
  .qa-preview:focus-visible .qa-preview-hint {
    opacity: 1;
  }

  .qa-progress {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2.5px;
    background: var(--brand-primary);
    transition: width 100ms linear;
  }

  .qa-actions-primary {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }

  .act-btn {
    height: 30px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.24);
    background: rgba(255, 255, 255, 0.08);
    color: #f1f5f9;
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    padding: 0 6px;
    transition: background 120ms ease, border-color 120ms ease;
  }

  .act-btn.primary {
    background: var(--brand-primary);
    border-color: transparent;
    color: #ffffff;
  }

  .act-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
  }

  .act-btn.primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  .act-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .qa-actions-secondary {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }

  .sub-btn {
    height: 25px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.04);
    color: #cbd5e1;
    font-size: 11px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    padding: 0 4px;
    transition: background 120ms ease, color 120ms ease;
  }

  .sub-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.11);
    color: #ffffff;
  }

  .sub-btn.danger:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.2);
    color: #fca5a5;
  }

  .sub-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .qa-err {
    font-size: 11px;
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.16);
    border: 1px solid rgba(239, 68, 68, 0.35);
    border-radius: 6px;
    padding: 4px 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qa-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: #94a3b8;
    font-size: 12px;
  }
</style>
