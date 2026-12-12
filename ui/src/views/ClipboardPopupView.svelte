<script lang="ts">
  import { onMount } from 'svelte';
  import {
    addItemToSplitDock,
    anonymizeTextWithVault,
    closeClipboardPopup,
    copyClipboardEntry,
    deleteClipboardEntry,
    enqueueClipboardEntries,
    getClipboardStatus,
    getPrivacyVaultStatus,
    listClipboardEntries,
    openSplitCompare,
    openTeleprompterWithText,
    pinClipboardEntry,
    popPasteStackNext,
    restoreTextWithVault,
    setClipboardPaused,
    setClipboardQueueMode,
    showMainWindow,
    startWindowDragFromEvent,
    subscribeEvent,
    thumbUrl,
    toggleClipboardEntryPinned,
    transformAndCopyClipboardEntry,
  } from '../lib/api';
  import type {
    ClipboardEntry,
    ClipboardItemKind,
    ClipboardMonitorStatus,
    PrivacyVaultStatus,
  } from '../lib/types';

  let entries = $state<ClipboardEntry[]>([]);
  let status = $state<ClipboardMonitorStatus>({
    enabled: true,
    paused: false,
    totalItems: 0,
    pinnedItems: 0,
    maxItems: 200,
    queueMode: false,
    queueLength: 0,
    autoBurnSeconds: 300,
  });
  let searchQuery = $state('');
  let kindFilter = $state<ClipboardItemKind | 'all' | 'pinned'>('all');
  let activeIndex = $state(0);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let toastText = $state('');
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let vaultCount = $state(0);

  const FILTERS: Array<{ id: ClipboardItemKind | 'all' | 'pinned'; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'pinned', label: '★ 收藏' },
    { id: 'text', label: '文本' },
    { id: 'image', label: '图片' },
    { id: 'link', label: '链接' },
    { id: 'color', label: '色值' },
    { id: 'code', label: '代码' },
  ];

  const KIND_TAG: Record<ClipboardItemKind, string> = {
    text: '文',
    image: '图',
    link: '链',
    color: '色',
    code: '码',
  };

  function flash(msg: string): void {
    toastText = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastText = '';
    }, 1500);
  }

  async function refreshData(): Promise<void> {
    try {
      const [list, st, vst] = await Promise.all([
        listClipboardEntries({
          query: searchQuery,
          kind: kindFilter === 'all' || kindFilter === 'pinned' ? null : kindFilter,
          pinnedOnly: kindFilter === 'pinned',
        }),
        getClipboardStatus(),
        getPrivacyVaultStatus(),
      ]);
      entries = list;
      status = st;
      vaultCount = vst.activeMappingCount;
      if (activeIndex >= entries.length) {
        activeIndex = Math.max(0, entries.length - 1);
      }
    } catch {
      // Non-fatal in headless preview
    }
  }

  $effect(() => {
    void searchQuery;
    void kindFilter;
    void refreshData();
  });

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const focusSearch = (): void => {
      requestAnimationFrame(() => {
        if (!disposed) {
          searchInputEl?.focus();
          searchInputEl?.select();
        }
      });
    };

    void (async () => {
      await refreshData();
      focusSearch();
      const subs = await Promise.all([
        subscribeEvent('clipboard-updated', () => {
          if (!disposed) void refreshData();
        }),
        subscribeEvent('clipboard-popup-opened', () => {
          if (!disposed) {
            activeIndex = 0;
            void refreshData();
            focusSearch();
          }
        }),
        subscribeEvent<PrivacyVaultStatus>('privacy-vault-updated', (vst) => {
          if (!disposed && vst) {
            vaultCount = vst.activeMappingCount;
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
      for (const fn of unlisteners) fn();
      if (toastTimer) clearTimeout(toastTimer);
    };
  });

  async function handleCopyAndHide(entry: ClipboardEntry, plainText = false): Promise<void> {
    try {
      await copyClipboardEntry(entry.id, plainText);
      await closeClipboardPopup();
    } catch (err) {
      flash(`复制失败：${String(err)}`);
    }
  }

  async function handlePinEntry(entry: ClipboardEntry): Promise<void> {
    try {
      await pinClipboardEntry(entry.id);
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleToggleStar(entry: ClipboardEntry): Promise<void> {
    try {
      await toggleClipboardEntryPinned(entry.id);
      await refreshData();
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleDelete(entry: ClipboardEntry): Promise<void> {
    try {
      await deleteClipboardEntry(entry.id);
      await refreshData();
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleEnqueue(entry: ClipboardEntry): Promise<void> {
    try {
      status = await enqueueClipboardEntries([entry.id]);
      flash(`已加入粘贴队列（当前 ${status.queueLength ?? 0} 条）`);
    } catch (err) {
      flash(String(err));
    }
  }

  async function handlePdfMergeCopy(entry: ClipboardEntry): Promise<void> {
    try {
      await transformAndCopyClipboardEntry(entry.id, 'pdf_merge_lines');
      await closeClipboardPopup();
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleSendToTeleprompter(entry: ClipboardEntry): Promise<void> {
    if (entry.kind === 'image') return;
    try {
      await openTeleprompterWithText(entry.textContent);
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleSendToSplitDock(entry: ClipboardEntry): Promise<void> {
    try {
      await addItemToSplitDock({ sourceKind: 'clipboard', sourceId: entry.id });
      flash('已加入侧边分屏停靠栏');
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleCompareEntry(entry: ClipboardEntry): Promise<void> {
    if (entry.kind !== 'image') return;
    try {
      await openSplitCompare({
        leftSourceKind: 'clipboard',
        leftSourceId: entry.id,
        mode: 'curtain',
      });
      await closeClipboardPopup();
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleQuickVaultAnonymize(): Promise<void> {
    try {
      const res = await anonymizeTextWithVault(null, true);
      vaultCount = res.status.activeMappingCount;
      flash(
        res.replacementCount > 0
          ? `已离线脱敏 ${res.replacementCount} 处并写入剪贴板`
          : '当前剪贴板未命中敏感词'
      );
    } catch (err) {
      flash(String(err));
    }
  }

  async function handleQuickVaultRestore(): Promise<void> {
    try {
      const res = await restoreTextWithVault(null, true);
      vaultCount = res.status.activeMappingCount;
      flash(
        res.restoredCount > 0
          ? `已本地还原 ${res.restoredCount} 处并写入剪贴板`
          : '未匹配到待还原占位符'
      );
    } catch (err) {
      flash(String(err));
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      void closeClipboardPopup();
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (entries.length > 0) {
        activeIndex = (activeIndex + 1) % entries.length;
      }
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (entries.length > 0) {
        activeIndex = (activeIndex - 1 + entries.length) % entries.length;
      }
      return;
    }
    const active = entries[activeIndex];
    if (!active) return;

    if (e.key === 'Enter') {
      e.preventDefault();
      void handleCopyAndHide(active, e.shiftKey);
      return;
    }
    if (document.activeElement !== searchInputEl && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 'p') {
        e.preventDefault();
        void handlePinEntry(active);
      } else if (k === 'd') {
        e.preventDefault();
        void handleSendToSplitDock(active);
      } else if (k === 's') {
        e.preventDefault();
        void handleToggleStar(active);
      }
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="popup-shell" role="dialog" aria-label="瞬贴 PinShot 快速剪贴板面板">
  <header class="popup-head" role="presentation" onmousedown={startWindowDragFromEvent}>
    <div class="head-title">
      <span class="head-icon">📋</span>
      <strong>剪贴板历史</strong>
      <span class="head-count mono">{status.totalItems}</span>
    </div>
    <div class="head-btns">
      <button
        type="button"
        class="mini-btn"
        title="离线将当前剪贴板中的敏感字段替换为占位符"
        aria-label="离线脱敏当前剪贴板文本"
        onclick={handleQuickVaultAnonymize}
      >
        🛡️脱敏
      </button>
      {#if vaultCount > 0}
        <button
          type="button"
          class="mini-btn pop-btn"
          title="将剪贴板中的占位符还原为真实信息（零落盘）"
          aria-label="还原剪贴板中的脱敏占位符"
          onclick={handleQuickVaultRestore}
        >
          🔓还原({vaultCount})
        </button>
      {/if}
      <button
        type="button"
        class="mini-btn"
        class:queue-on={Boolean(status.queueMode)}
        title="开启后每次复制自动加入顺序粘贴队列，按 Ctrl+Alt+V 依次出队"
        aria-label={status.queueMode ? '关闭队列顺序粘贴录制模式' : '开启队列顺序粘贴录制模式'}
        onclick={() => setClipboardQueueMode(!status.queueMode).then((st) => (status = st))}
      >
        {status.queueMode ? `队列中(${status.queueLength ?? 0})` : `队列(${status.queueLength ?? 0})`}
      </button>
      {#if (status.queueLength ?? 0) > 0}
        <button
          type="button"
          class="mini-btn pop-btn"
          title="将队列下一条内容写入系统剪贴板 (Ctrl+Alt+V)"
          aria-label="出队下一条粘贴队列记录"
          onclick={async () => {
            await popPasteStackNext();
            await closeClipboardPopup();
          }}
        >
          ⚡ 出队
        </button>
      {/if}
      <button
        type="button"
        class="mini-btn"
        class:warn={status.paused}
        title={status.paused ? '已暂停监听，点击恢复' : '暂停后台记录（隐私保护）'}
        aria-label={status.paused ? '恢复剪贴板自动记录' : '暂停剪贴板自动记录'}
        onclick={() => setClipboardPaused(!status.paused).then((st) => (status = st))}
      >
        {status.paused ? '▶ 恢复' : '⏸ 暂停'}
      </button>
      <button
        type="button"
        class="mini-btn"
        title="打开主界面管理全部记录"
        aria-label="打开瞬贴主窗口"
        onclick={async () => {
          await closeClipboardPopup();
          await showMainWindow();
        }}
      >
        管理
      </button>
      <button
        type="button"
        class="mini-btn close"
        title="关闭 (Esc)"
        aria-label="关闭快速剪贴板面板"
        onclick={() => closeClipboardPopup()}
      >
        ✕
      </button>
    </div>
  </header>

  <div class="search-row">
    <input
      bind:this={searchInputEl}
      type="search"
      class="popup-search"
      bind:value={searchQuery}
      placeholder="搜剪贴板（支持拼音首字母 sfz / 图片内 OCR 文字 / 来源应用）…"
      aria-label="快速搜索剪贴板历史"
    />
    <div class="chips" role="group" aria-label="快速类型过滤">
      {#each FILTERS as f (f.id)}
        <button
          type="button"
          class="f-chip"
          class:active={kindFilter === f.id}
          aria-label={`过滤：${f.label}`}
          onclick={() => {
            kindFilter = f.id;
            activeIndex = 0;
          }}
        >
          {f.label}
        </button>
      {/each}
    </div>
  </div>

  <div class="list-body" role="listbox" aria-label="剪贴板条目列表">
    {#if entries.length === 0}
      <div class="empty-state">
        <p>{searchQuery ? '未找到匹配记录' : '剪贴板历史为空，复制任意内容即自动收录'}</p>
      </div>
    {:else}
      {#each entries as entry, idx (entry.id)}
        <div
          class="row-item"
          class:selected={idx === activeIndex}
          class:pinned={entry.pinned}
          role="option"
          tabindex="0"
          aria-selected={idx === activeIndex}
          aria-label={`选择并复制：${entry.previewText || '剪贴板图片'}`}
          onmouseenter={() => (activeIndex = idx)}
          onclick={(e) => {
            if (e.altKey && entry.kind !== 'image') {
              void handlePdfMergeCopy(entry);
            } else {
              void handleCopyAndHide(entry, e.shiftKey);
            }
          }}
          onkeydown={(e) => {
            if (e.key === 'Enter') void handleCopyAndHide(entry, e.shiftKey);
          }}
        >
          <span class="kind-pill kind-{entry.kind}">{KIND_TAG[entry.kind]}</span>
          <div class="row-main">
            {#if entry.kind === 'image'}
              <div class="row-img-wrap">
                <img src={thumbUrl(entry.frameId)} alt="剪贴板图片缩略图" class="row-thumb" />
                <div class="row-img-meta">
                  <span class="row-meta mono">{entry.imageWidth}×{entry.imageHeight}</span>
                  {#if entry.ocrText}
                    <span class="tag-ocr" title={entry.ocrText}>文 OCR 已索引</span>
                  {/if}
                </div>
              </div>
            {:else if entry.kind === 'color' && entry.colorHex}
              <div class="row-color">
                <span class="dot-swatch" style:background={entry.colorHex}></span>
                <span class="mono">{entry.textContent}</span>
              </div>
            {:else}
              <div class="row-text">{entry.previewText}</div>
            {/if}
            <div class="row-sub-tags">
              {#if entry.sourceApp}
                <span class="tag-src">{entry.sourceApp}</span>
              {/if}
              {#if entry.isSensitive}
                <span class="tag-sens">🔒 {entry.sensitiveLabel || '敏感'}</span>
              {/if}
              {#if entry.note}
                <span class="row-note">{entry.note}</span>
              {/if}
            </div>
          </div>

          <div class="row-actions">
            <button
              type="button"
              class="icon-act"
              title="加入顺序粘贴队列"
              aria-label="将此条目加入顺序粘贴队列"
              onclick={(e) => {
                e.stopPropagation();
                void handleEnqueue(entry);
              }}
            >
              +队
            </button>
            {#if entry.kind !== 'image'}
              <button
                type="button"
                class="icon-act"
                title="送入录屏隐形提词器"
                aria-label="将此文本送入录屏隐形提词器"
                onclick={(e) => {
                  e.stopPropagation();
                  void handleSendToTeleprompter(entry);
                }}
              >
                🎬
              </button>
            {/if}
            <button
              type="button"
              class="icon-act"
              title="移入侧边分屏停靠栏 (D)"
              aria-label="将此条目加入侧边分屏停靠栏"
              onclick={(e) => {
                e.stopPropagation();
                void handleSendToSplitDock(entry);
              }}
            >
              ◫
            </button>
            {#if entry.kind === 'image'}
              <button
                type="button"
                class="icon-act"
                title="双图分屏 / 卷帘对比"
                aria-label="以此剪贴板图片发起双图分屏对比"
                onclick={(e) => {
                  e.stopPropagation();
                  void handleCompareEntry(entry);
                }}
              >
                ⇄
              </button>
            {/if}
            <button
              type="button"
              class="icon-act"
              title="置顶贴图 (P)"
              aria-label="将此条目置顶贴图"
              onclick={(e) => {
                e.stopPropagation();
                void handlePinEntry(entry);
              }}
            >
              📌
            </button>
            <button
              type="button"
              class="icon-act"
              class:starred={entry.pinned}
              title={entry.pinned ? '取消收藏 (S)' : '收藏置顶 (S)'}
              aria-label={entry.pinned ? '取消收藏此条目' : '收藏此条目'}
              onclick={(e) => {
                e.stopPropagation();
                void handleToggleStar(entry);
              }}
            >
              {entry.pinned ? '★' : '☆'}
            </button>
            <button
              type="button"
              class="icon-act del"
              title="删除"
              aria-label="删除此条目"
              onclick={(e) => {
                e.stopPropagation();
                void handleDelete(entry);
              }}
            >
              ✕
            </button>
          </div>
        </div>
      {/each}
    {/if}
  </div>

  {#if toastText}
    <div class="popup-toast" role="status">{toastText}</div>
  {/if}

  <footer class="popup-foot mono">
    <span>↑↓ 选择</span>
    <span>Enter 复制</span>
    <span>Shift 纯文本</span>
    <span>Alt 去断行</span>
    <span>Ctrl+Alt+V 出队</span>
  </footer>
</div>

<style>
  .popup-shell {
    width: 100%;
    height: 100%;
    background: #0f172a;
    color: #f8fafc;
    display: flex;
    flex-direction: column;
    border: 1px solid rgba(148, 163, 184, 0.24);
    overflow: hidden;
  }

  .popup-head {
    padding: 10px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: rgba(30, 41, 59, 0.9);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    cursor: grab;
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  .head-count {
    padding: 1px 6px;
    border-radius: 99px;
    font-size: 11px;
    background: rgba(56, 189, 248, 0.2);
    color: #7dd3fc;
  }

  .head-btns {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .mini-btn {
    height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.1);
  }

  .mini-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }

  .mini-btn.warn {
    background: rgba(245, 158, 11, 0.28);
    color: #fde68a;
  }

  .mini-btn.queue-on {
    background: rgba(16, 185, 129, 0.28);
    color: #6ee7b7;
  }

  .mini-btn.pop-btn {
    background: #2563eb;
    color: #ffffff;
  }

  .mini-btn.close {
    color: #fca5a5;
  }

  .search-row {
    padding: 10px 12px 8px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }

  .popup-search {
    width: 100%;
    height: 34px;
    padding: 0 10px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.28);
    background: #1e293b;
    color: #f8fafc;
    font-size: 12.5px;
  }

  .popup-search:focus {
    outline: none;
    border-color: #38bdf8;
  }

  .chips {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .f-chip {
    height: 22px;
    padding: 0 8px;
    border-radius: 99px;
    font-size: 11px;
    font-weight: 600;
    color: #cbd5e1;
    background: rgba(255, 255, 255, 0.07);
  }

  .f-chip.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .list-body {
    flex: 1;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .empty-state {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 24px;
    font-size: 12.5px;
    color: #94a3b8;
  }

  .row-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 9px;
    border-radius: 8px;
    background: rgba(30, 41, 59, 0.65);
    border: 1px solid transparent;
    cursor: pointer;
  }

  .row-item.selected {
    background: rgba(29, 92, 224, 0.26);
    border-color: rgba(56, 189, 248, 0.65);
  }

  .row-item.pinned {
    border-left: 3px solid #f59e0b;
  }

  .kind-pill {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    background: rgba(56, 189, 248, 0.18);
    color: #7dd3fc;
  }

  .kind-pill.kind-image {
    background: rgba(16, 185, 129, 0.22);
    color: #6ee7b7;
  }

  .kind-pill.kind-color {
    background: rgba(168, 85, 247, 0.24);
    color: #d8b4fe;
  }

  .kind-pill.kind-code {
    background: rgba(245, 158, 11, 0.22);
    color: #fcd34d;
  }

  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .row-text {
    font-size: 12.5px;
    line-height: 1.4;
    color: #f1f5f9;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    word-break: break-word;
  }

  .row-note {
    font-size: 10.5px;
    color: #93c5fd;
  }

  .row-sub-tags {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .tag-src {
    font-size: 9.5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgba(148, 163, 184, 0.18);
    color: #cbd5e1;
  }

  .tag-ocr {
    font-size: 9.5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgba(56, 189, 248, 0.18);
    color: #7dd3fc;
  }

  .tag-sens {
    font-size: 9.5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgba(239, 68, 68, 0.25);
    color: #fca5a5;
  }

  .row-img-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-img-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .row-thumb {
    width: 56px;
    height: 36px;
    object-fit: cover;
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.15);
  }

  .row-meta {
    font-size: 11px;
    color: #94a3b8;
  }

  .row-color {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }

  .dot-swatch {
    width: 16px;
    height: 16px;
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.5);
  }

  .row-actions {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .icon-act {
    width: 24px;
    height: 24px;
    border-radius: 5px;
    font-size: 12px;
    color: #cbd5e1;
    background: rgba(255, 255, 255, 0.08);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .icon-act:hover {
    background: rgba(255, 255, 255, 0.2);
    color: #ffffff;
  }

  .icon-act.starred {
    color: #fbbf24;
  }

  .icon-act.del:hover {
    background: rgba(239, 68, 68, 0.35);
    color: #fecaca;
  }

  .popup-toast {
    padding: 5px 12px;
    background: #1d5ce0;
    color: #ffffff;
    font-size: 11.5px;
    text-align: center;
  }

  .popup-foot {
    padding: 6px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10.5px;
    color: #94a3b8;
    background: rgba(15, 23, 42, 0.96);
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }
</style>
