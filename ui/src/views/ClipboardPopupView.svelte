<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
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
  let listBodyEl = $state<HTMLDivElement | null>(null);
  // Ignores results of older refreshes that resolve after a newer one (fast typing / event storms).
  let refreshSeq = 0;

  const IS_MAC =
    typeof navigator !== 'undefined' && /mac|darwin/i.test(navigator.platform || navigator.userAgent);
  const QUICK_KEY_LABEL = IS_MAC ? '⌘' : 'Ctrl+';
  const QUICK_PASTE_SLOTS = 9;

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

  async function refreshData(keepSelection = true): Promise<void> {
    const seq = ++refreshSeq;
    const activeId = keepSelection ? (entries[activeIndex]?.id ?? null) : null;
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
      if (seq !== refreshSeq) return;
      entries = list;
      status = st;
      vaultCount = vst.activeMappingCount;
      // Keep the same item selected when the list reorders (e.g. a new copy lands on top).
      const keptIndex = activeId ? list.findIndex((item) => item.id === activeId) : -1;
      if (keptIndex >= 0) {
        activeIndex = keptIndex;
      } else if (!keepSelection) {
        activeIndex = 0;
      } else if (activeIndex >= entries.length) {
        activeIndex = Math.max(0, entries.length - 1);
      }
    } catch {
      // Non-fatal in headless preview
    }
  }

  async function refreshListOnly(keepSelection = false): Promise<void> {
    const seq = ++refreshSeq;
    const activeId = keepSelection ? (entries[activeIndex]?.id ?? null) : null;
    try {
      const list = await listClipboardEntries({
        query: searchQuery,
        kind: kindFilter === 'all' || kindFilter === 'pinned' ? null : kindFilter,
        pinnedOnly: kindFilter === 'pinned',
      });
      if (seq !== refreshSeq) return;
      entries = list;
      const keptIndex = activeId ? list.findIndex((item) => item.id === activeId) : -1;
      if (keptIndex >= 0) {
        activeIndex = keptIndex;
      } else if (!keepSelection) {
        activeIndex = 0;
      } else if (activeIndex >= entries.length) {
        activeIndex = Math.max(0, entries.length - 1);
      }
    } catch {
      // Non-fatal in headless preview
    }
  }

  let initialFilterSynced = false;
  $effect(() => {
    const query = searchQuery;
    void kindFilter;
    // Skip duplicate initial fetch on mount (onMount already calls refreshData(false)).
    if (!initialFilterSynced) {
      initialFilterSynced = true;
      return;
    }
    // A new query or filter starts from the best match at the top; typing is debounced so a
    // burst of keystrokes triggers a single list query without redundant status/vault IPCs.
    activeIndex = 0;
    const timer = setTimeout(() => void refreshListOnly(false), query ? 90 : 0);
    return () => clearTimeout(timer);
  });

  // Keep the keyboard-selected row visible while moving with the arrow keys.
  $effect(() => {
    const idx = activeIndex;
    void entries.length;
    const row = listBodyEl?.querySelector<HTMLElement>(`[data-row-index="${idx}"]`);
    row?.scrollIntoView({ block: 'nearest' });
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
      await refreshData(false);
      focusSearch();
      const subs = await Promise.all([
        subscribeEvent('clipboard-updated', () => {
          if (!disposed) void refreshData();
        }),
        subscribeEvent('clipboard-popup-opened', () => {
          if (!disposed) {
            activeIndex = 0;
            void refreshData(false);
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
    // Ctrl/Cmd + 1..9 copies the Nth visible item straight away (Shift = plain text).
    if ((e.ctrlKey || e.metaKey) && !e.altKey && /^Digit[1-9]$/.test(e.code)) {
      const slot = Number(e.code.slice(5)) - 1;
      const target = entries[slot];
      e.preventDefault();
      if (target) {
        void handleCopyAndHide(target, e.shiftKey);
      }
      return;
    }
    const active = entries[activeIndex];
    if (!active) return;

    if (e.key === 'Enter') {
      const target = e.target as HTMLElement | null;
      if (target && target.closest('button, a')) {
        return;
      }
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
      <span class="head-icon"><Icon name="clipboard" size={14} /></span>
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
        <Icon name="shield-check" size={12} />
        脱敏
      </button>
      {#if vaultCount > 0}
        <button
          type="button"
          class="mini-btn pop-btn"
          title="将剪贴板中的占位符还原为真实信息（零落盘）"
          aria-label="还原剪贴板中的脱敏占位符"
          onclick={handleQuickVaultRestore}
        >
          <Icon name="unlock" size={12} />
          还原({vaultCount})
        </button>
      {/if}
      <button
        type="button"
        class="mini-btn"
        class:queue-on={Boolean(status.queueMode)}
        title="开启后每次复制自动加入顺序粘贴队列，按 Ctrl+Alt+V 依次出队"
        aria-label={status.queueMode ? '关闭队列顺序粘贴录制模式' : '开启队列顺序粘贴录制模式'}
        onclick={() => {
          void setClipboardQueueMode(!status.queueMode)
            .then((st) => (status = st))
            .catch((err) => flash(String(err)));
        }}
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
            try {
              await popPasteStackNext();
              await closeClipboardPopup();
            } catch (err) {
              flash(String(err));
            }
          }}
        >
          <Icon name="zap" size={11} />
          出队
        </button>
      {/if}
      <button
        type="button"
        class="mini-btn"
        class:warn={status.paused}
        title={status.paused ? '已暂停监听，点击恢复' : '暂停后台记录（隐私保护）'}
        aria-label={status.paused ? '恢复剪贴板自动记录' : '暂停剪贴板自动记录'}
        onclick={() => {
          void setClipboardPaused(!status.paused)
            .then((st) => (status = st))
            .catch((err) => flash(String(err)));
        }}
      >
        <Icon name={status.paused ? 'play' : 'pause'} size={11} />
        {status.paused ? '恢复' : '暂停'}
      </button>
      <button
        type="button"
        class="mini-btn"
        title="打开主界面管理全部记录"
        aria-label="打开瞬贴主窗口"
        onclick={async () => {
          try {
            await closeClipboardPopup();
            await showMainWindow();
          } catch (err) {
            flash(String(err));
          }
        }}
      >
        管理
      </button>
      <button
        type="button"
        class="mini-btn close"
        title="关闭 (Esc)"
        aria-label="关闭快速剪贴板面板"
        onclick={() => void closeClipboardPopup().catch(() => {})}
      >
        <Icon name="x" size={13} />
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

  <div class="list-body" role="listbox" aria-label="剪贴板条目列表" bind:this={listBodyEl}>
    {#if entries.length === 0}
      <div class="empty-state">
        <p>{searchQuery ? '未找到匹配记录' : '剪贴板历史为空，复制任意内容即自动收录'}</p>
      </div>
    {:else}
      {#each entries as entry, idx (entry.id)}
        <div
          class="row-item"
          data-row-index={idx}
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
            if (e.isComposing || e.keyCode === 229) return;
            if (e.key === 'Enter' && e.target === e.currentTarget) {
              e.preventDefault();
              e.stopPropagation();
              void handleCopyAndHide(entry, e.shiftKey);
            }
          }}
        >
          <span class="kind-pill kind-{entry.kind}">{KIND_TAG[entry.kind]}</span>
          {#if idx < QUICK_PASTE_SLOTS}
            <span class="quick-key mono" title={`${QUICK_KEY_LABEL}${idx + 1} 直接复制`}
              >{QUICK_KEY_LABEL}{idx + 1}</span
            >
          {/if}
          <div class="row-main">
            {#if entry.kind === 'image'}
              <div class="row-img-wrap">
                <img
                  src={thumbUrl(entry.frameId)}
                  alt="剪贴板图片缩略图"
                  class="row-thumb"
                  loading="lazy"
                  decoding="async"
                />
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
                <span class="tag-sens"><Icon name="lock" size={10} /> {entry.sensitiveLabel || '敏感'}</span>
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
              <Icon name="layers" size={12} />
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
                <Icon name="teleprompter" size={12} />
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
              <Icon name="split" size={12} />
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
                <Icon name="compare" size={12} />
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
              <Icon name="pin" size={12} />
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
              <Icon name="star" size={12} />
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
              <Icon name="x" size={12} />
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
    <span>{QUICK_KEY_LABEL}1-9 直选</span>
    <span>Shift 纯文本</span>
    <span>Alt 去断行</span>
    <span>Ctrl+Alt+V 出队</span>
  </footer>
</div>

<style>
  .popup-shell {
    width: 100%;
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-strong);
    overflow: hidden;
  }

  .popup-head {
    padding: 8px 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    flex-wrap: wrap;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    cursor: grab;
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  .head-icon {
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
  }

  .head-count {
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .head-btns {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
  }

  .mini-btn.close {
    flex-shrink: 0;
  }

  .mini-btn {
    height: 25px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .mini-btn:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .mini-btn.warn {
    background: var(--status-warning-bg);
    border-color: color-mix(in srgb, var(--status-warning) 35%, transparent);
    color: var(--status-warning);
  }

  .mini-btn.queue-on {
    background: var(--status-success-bg);
    border-color: color-mix(in srgb, var(--status-success) 35%, transparent);
    color: var(--status-success);
  }

  .mini-btn.pop-btn {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .mini-btn.close {
    width: 25px;
    padding: 0;
    justify-content: center;
    color: var(--text-muted);
  }

  .mini-btn.close:hover {
    background: var(--status-danger-bg);
    border-color: color-mix(in srgb, var(--status-danger) 35%, transparent);
    color: var(--status-danger);
  }

  .search-row {
    padding: 10px 12px 8px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .popup-search {
    width: 100%;
    height: 34px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .popup-search:focus,
  .popup-search:focus-visible {
    outline: none;
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 3px var(--brand-ring);
  }

  .chips {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
  }

  .f-chip {
    height: 23px;
    padding: 0 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .f-chip:hover {
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .f-chip.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .list-body {
    flex: 1;
    overflow-y: auto;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .empty-state {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 24px;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .row-item {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-size: auto 58px;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .row-item:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
  }

  .row-item.selected {
    background: var(--brand-soft);
    border-color: color-mix(in srgb, var(--brand-primary) 50%, var(--border-subtle));
  }

  .row-item.pinned {
    border-color: color-mix(in srgb, var(--status-warning) 44%, var(--border-subtle));
  }

  .kind-pill {
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .quick-key {
    flex-shrink: 0;
    min-width: 30px;
    padding: 1px 4px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    font-size: 10px;
    text-align: center;
    color: var(--text-muted);
  }

  .row-item.selected .quick-key {
    color: var(--brand-text);
    border-color: color-mix(in srgb, var(--brand-primary) 40%, var(--border-subtle));
  }

  .kind-pill.kind-image {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .kind-pill.kind-color {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
  }

  .kind-pill.kind-code {
    background: var(--status-warning-bg);
    color: var(--status-warning);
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
    color: var(--text-primary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    word-break: break-word;
  }

  .row-note {
    font-size: 10.5px;
    color: var(--brand-text);
  }

  .row-sub-tags {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .tag-src {
    font-size: 10px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .tag-ocr {
    font-size: 10px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .tag-sens {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 10px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--status-danger-bg);
    color: var(--status-danger);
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
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
  }

  .row-meta {
    font-size: 11px;
    color: var(--text-muted);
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
    border: 1px solid var(--border-strong);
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
    border-radius: var(--radius-xs);
    font-size: 12px;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .icon-act:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .icon-act.starred {
    color: var(--status-warning);
    background: var(--status-warning-bg);
  }

  .icon-act.del:hover {
    background: var(--status-danger-bg);
    border-color: color-mix(in srgb, var(--status-danger) 35%, transparent);
    color: var(--status-danger);
  }

  .popup-toast {
    padding: 6px 12px;
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-size: 11.5px;
    font-weight: 600;
    text-align: center;
  }

  .popup-foot {
    padding: 6px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 10.5px;
    color: var(--text-muted);
    background: var(--bg-card);
    border-top: 1px solid var(--border-subtle);
  }
</style>
