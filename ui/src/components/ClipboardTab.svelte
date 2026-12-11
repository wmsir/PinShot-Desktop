<script lang="ts">
  import { formatFileSize, type ClipboardEntry, type ClipboardItemKind, type ClipboardMonitorStatus } from '../lib/types';

  interface Props {
    entries: ClipboardEntry[];
    status: ClipboardMonitorStatus;
    frameUrl: (id: string) => string;
    onCopy: (entry: ClipboardEntry, plainText?: boolean) => void;
    onPin: (entry: ClipboardEntry) => void;
    onReAnnotate: (entry: ClipboardEntry) => void;
    onTogglePinned: (entry: ClipboardEntry) => void;
    onUpdateNote: (entryId: string, note: string, textContent?: string | null) => Promise<void> | void;
    onAddSnippet: (text: string, note: string, pinned: boolean) => Promise<boolean> | boolean;
    onDelete: (entry: ClipboardEntry) => void;
    onClearUnpinned: () => void;
    onTogglePaused: (paused: boolean) => void;
    onOpenPopup: () => void;
    onOpenUrl: (url: string) => void;
  }

  let {
    entries,
    status,
    frameUrl,
    onCopy,
    onPin,
    onReAnnotate,
    onTogglePinned,
    onUpdateNote,
    onAddSnippet,
    onDelete,
    onClearUnpinned,
    onTogglePaused,
    onOpenPopup,
    onOpenUrl,
  }: Props = $props();

  let searchQuery = $state('');
  let kindFilter = $state<ClipboardItemKind | 'all'>('all');
  let pinnedOnly = $state(false);
  let showAddForm = $state(false);
  let newSnippetText = $state('');
  let newSnippetNote = $state('');
  let newSnippetPinned = $state(true);
  let editingId = $state<string | null>(null);
  let editNoteDraft = $state('');
  let editTextDraft = $state('');

  const KIND_CHIPS: Array<{ id: ClipboardItemKind | 'all'; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'text', label: '文本' },
    { id: 'image', label: '图片' },
    { id: 'link', label: '链接' },
    { id: 'color', label: '色值' },
    { id: 'code', label: '代码' },
  ];

  const KIND_LABELS: Record<ClipboardItemKind, string> = {
    text: '文本',
    image: '图片',
    link: '链接',
    color: '色值',
    code: '代码',
  };

  const filteredEntries = $derived.by(() => {
    const terms = searchQuery
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);
    return entries.filter((item) => {
      if (pinnedOnly && !item.pinned) return false;
      if (kindFilter !== 'all' && item.kind !== kindFilter) return false;
      if (terms.length === 0) return true;
      const hay = `${item.textContent} ${item.previewText} ${item.note} ${item.colorHex ?? ''}`.toLowerCase();
      return terms.every((t) => hay.includes(t));
    });
  });

  function formatRelativeTime(epochMs: number): string {
    if (!epochMs) return '刚刚';
    const diffSec = Math.max(0, Math.floor((Date.now() - epochMs) / 1000));
    if (diffSec < 60) return '刚刚';
    if (diffSec < 3600) return `${Math.floor(diffSec / 60)} 分钟前`;
    if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} 小时前`;
    const d = new Date(epochMs);
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }

  function startEdit(entry: ClipboardEntry): void {
    editingId = entry.id;
    editNoteDraft = entry.note ?? '';
    editTextDraft = entry.textContent ?? '';
  }

  async function saveEdit(entry: ClipboardEntry): Promise<void> {
    await onUpdateNote(
      entry.id,
      editNoteDraft,
      entry.kind === 'image' ? null : editTextDraft
    );
    editingId = null;
  }

  async function submitNewSnippet(): Promise<void> {
    if (!newSnippetText.trim()) return;
    const ok = await onAddSnippet(newSnippetText, newSnippetNote, newSnippetPinned);
    if (ok !== false) {
      newSnippetText = '';
      newSnippetNote = '';
      newSnippetPinned = true;
      showAddForm = false;
    }
  }
</script>

<div class="tab-wrap">
  <div class="head-row">
    <div>
      <h2>剪贴板管理</h2>
      <p class="subtitle">
        自动离线记录复制的文本、图片、色值、链接与代码片段 · 支持收藏置顶、搜索过滤与一键贴图
      </p>
    </div>

    <div class="head-actions">
      <button
        type="button"
        class="btn btn-sm btn-primary"
        aria-label="打开全局悬浮剪贴板快捷面板"
        onclick={onOpenPopup}
      >
        ⚡ 悬浮面板 (Ctrl+Shift+V)
      </button>
      <button
        type="button"
        class="btn btn-sm {status.paused ? 'btn-primary' : 'btn-secondary'}"
        aria-label={status.paused ? '恢复后台自动记录剪贴板' : '暂停后台自动记录剪贴板以保护隐私'}
        onclick={() => onTogglePaused(!status.paused)}
      >
        {status.paused ? '▶ 恢复记录' : '⏸ 隐私暂停'}
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="新增自定义常用文本片段"
        onclick={() => (showAddForm = !showAddForm)}
      >
        ＋ 常用片段
      </button>
      <button
        type="button"
        class="btn btn-sm btn-danger"
        disabled={entries.filter((e) => !e.pinned).length === 0}
        aria-label="清空全部未收藏的剪贴板历史记录"
        onclick={onClearUnpinned}
      >
        清空未收藏
      </button>
    </div>
  </div>

  <!-- Monitor Status Banner -->
  <div class="status-strip card">
    <div class="status-left">
      <span class="dot" class:ok={status.enabled && !status.paused} class:paused={status.paused}></span>
      <strong>
        {#if !status.enabled}
          剪贴板历史已关闭（可在设置中心重新开启）
        {:else if status.paused}
          已暂停监听（复制密码等敏感内容不会被记录）
        {:else}
          离线监听运行中（免锁低功耗，绝不上传云端）
        {/if}
      </strong>
    </div>
    <div class="status-stats mono">
      <span>共 {status.totalItems} / {status.maxItems} 条</span>
      <span>·</span>
      <span>★ 收藏 {status.pinnedItems} 条</span>
    </div>
  </div>

  <!-- Add Manual Snippet Form -->
  {#if showAddForm}
    <div class="card add-form">
      <div class="add-form-head">
        <strong>新增常用片段 / 快捷模板</strong>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="收起新增常用片段表单"
          onclick={() => (showAddForm = false)}
        >
          收起
        </button>
      </div>
      <textarea
        class="snippet-textarea"
        rows={3}
        bind:value={newSnippetText}
        placeholder="输入常用回复、邮箱、命令、色值或代码模板…"
        aria-label="输入常用片段正文内容"
      ></textarea>
      <div class="add-form-foot">
        <input
          type="text"
          class="note-input"
          bind:value={newSnippetNote}
          placeholder="可选备注标签（如：发票抬头、常用 SQL）"
          aria-label="输入常用片段备注标签"
        />
        <label class="pin-check">
          <input
            type="checkbox"
            bind:checked={newSnippetPinned}
            aria-label="将新建片段设为收藏置顶"
          />
          <span>★ 收藏置顶</span>
        </label>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={!newSnippetText.trim()}
          aria-label="保存新建常用片段"
          onclick={submitNewSnippet}
        >
          保存片段
        </button>
      </div>
    </div>
  {/if}

  <!-- Search & Type Filter Bar -->
  <div class="filter-bar card">
    <input
      type="search"
      class="search-input"
      bind:value={searchQuery}
      placeholder="搜索剪贴板正文、备注标签或色值（支持多关键词空格分词）…"
      aria-label="搜索剪贴板历史记录"
    />
    <div class="filter-chips" role="group" aria-label="按类型筛选剪贴板记录">
      {#each KIND_CHIPS as chip (chip.id)}
        <button
          type="button"
          class="chip-btn"
          class:active={kindFilter === chip.id}
          aria-label={`筛选${chip.label}类型记录`}
          aria-pressed={kindFilter === chip.id}
          onclick={() => (kindFilter = chip.id)}
        >
          {chip.label}
        </button>
      {/each}
      <button
        type="button"
        class="chip-btn star-chip"
        class:active={pinnedOnly}
        aria-label="仅查看已收藏置顶的记录"
        aria-pressed={pinnedOnly}
        onclick={() => (pinnedOnly = !pinnedOnly)}
      >
        ★ 仅看收藏
      </button>
    </div>
  </div>

  <!-- Entries List -->
  {#if filteredEntries.length === 0}
    <div class="card empty-box">
      <div class="empty-icon">📋</div>
      <strong>{entries.length === 0 ? '暂无剪贴板历史记录' : '没有匹配的剪贴板条目'}</strong>
      <p>
        {entries.length === 0
          ? '正常在任意软件中复制文字、截图、颜色或链接即可自动归档；随时按 Ctrl+Shift+V 快速呼出粘贴。'
          : '请尝试清空搜索词或切换上方分类筛选条件。'}
      </p>
    </div>
  {:else}
    <div class="entries-list">
      {#each filteredEntries as entry (entry.id)}
        <article class="card entry-card" class:is-pinned={entry.pinned}>
          <div class="entry-top">
            <div class="entry-badges">
              <span class="kind-badge kind-{entry.kind}">{KIND_LABELS[entry.kind]}</span>
              {#if entry.pinned}
                <span class="pin-badge">★ 收藏</span>
              {/if}
              {#if entry.note}
                <span class="note-badge">{entry.note}</span>
              {/if}
            </div>
            <div class="entry-meta mono">
              {#if entry.kind === 'image'}
                <span>{entry.imageWidth}×{entry.imageHeight}</span>
                <span>·</span>
                <span>{formatFileSize(entry.byteSize)}</span>
              {:else}
                <span>{entry.charCount} 字</span>
                {#if entry.lineCount > 1}
                  <span>· {entry.lineCount} 行</span>
                {/if}
              {/if}
              {#if entry.copyCount > 1}
                <span>· {entry.copyCount}次</span>
              {/if}
              <span>· {formatRelativeTime(entry.updatedAt)}</span>
            </div>
          </div>

          <!-- Content Preview or Inline Edit -->
          {#if editingId === entry.id}
            <div class="edit-box">
              <input
                type="text"
                class="note-input"
                bind:value={editNoteDraft}
                placeholder="编辑备注标签…"
                aria-label="编辑剪贴板条目备注"
              />
              {#if entry.kind !== 'image'}
                <textarea
                  class="snippet-textarea"
                  rows={3}
                  bind:value={editTextDraft}
                  aria-label="编辑剪贴板条目文本正文"
                ></textarea>
              {/if}
              <div class="edit-actions">
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="取消编辑剪贴板条目"
                  onclick={() => (editingId = null)}
                >
                  取消
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  aria-label="保存剪贴板条目修改"
                  onclick={() => saveEdit(entry)}
                >
                  保存修改
                </button>
              </div>
            </div>
          {:else if entry.kind === 'image'}
            <div class="image-preview-wrap">
              <img
                src={frameUrl(entry.frameId)}
                alt="剪贴板图片预览"
                class="entry-thumb"
                loading="lazy"
              />
            </div>
          {:else if entry.kind === 'color' && entry.colorHex}
            <div class="color-preview-row">
              <span class="color-swatch" style:background={entry.colorHex}></span>
              <div class="color-info">
                <code class="mono color-val selectable">{entry.textContent}</code>
                <span class="mono color-hex">{entry.colorHex}</span>
              </div>
            </div>
          {:else if entry.kind === 'code'}
            <pre class="code-preview mono selectable">{entry.previewText}</pre>
          {:else}
            <div class="text-preview selectable" class:link-preview={entry.kind === 'link'}>
              {entry.previewText}
            </div>
          {/if}

          <div class="entry-actions">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              aria-label="复制此剪贴板条目"
              onclick={() => onCopy(entry, false)}
            >
              📋 复制
            </button>
            {#if entry.kind !== 'image'}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="以纯文本格式复制此条目"
                onclick={() => onCopy(entry, true)}
              >
                纯文本
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="将此剪贴板条目置顶贴图到桌面"
              onclick={() => onPin(entry)}
            >
              📌 贴图
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="进入标注画布编辑此条目"
              onclick={() => onReAnnotate(entry)}
            >
              ✏ 标注
            </button>
            {#if entry.kind === 'link'}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="在默认浏览器中打开此链接"
                onclick={() => onOpenUrl(entry.textContent.trim())}
              >
                打开 ↗
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="编辑此条目的备注或文本内容"
              onclick={() => startEdit(entry)}
            >
              ✎ 备注
            </button>
            <button
              type="button"
              class="btn btn-sm {entry.pinned ? 'btn-soft' : 'btn-secondary'}"
              aria-label={entry.pinned ? '取消收藏置顶' : '收藏并置顶此条目'}
              onclick={() => onTogglePinned(entry)}
            >
              {entry.pinned ? '★ 已收藏' : '☆ 收藏'}
            </button>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              aria-label="删除此剪贴板条目"
              onclick={() => onDelete(entry)}
            >
              删除
            </button>
          </div>
        </article>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .head-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
  }

  .subtitle {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .status-strip {
    padding: 10px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .status-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dot {
    width: 9px;
    height: 9px;
    border-radius: 99px;
    background: #94a3b8;
  }

  .dot.ok {
    background: #10b981;
    box-shadow: 0 0 0 3px rgba(16, 185, 129, 0.22);
  }

  .dot.paused {
    background: #f59e0b;
    box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.22);
  }

  .status-stats {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .add-form {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .add-form-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
  }

  .snippet-textarea {
    width: 100%;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: var(--font-sans);
    font-size: 13px;
    resize: vertical;
  }

  .add-form-foot {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .note-input {
    flex: 1;
    min-width: 180px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .pin-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .filter-bar {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .search-input {
    width: 100%;
    height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 13px;
  }

  .filter-chips {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip-btn {
    height: 28px;
    padding: 0 11px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .chip-btn.active {
    background: var(--brand);
    color: #ffffff;
    border-color: transparent;
  }

  .chip-btn.star-chip.active {
    background: #d97706;
  }

  .empty-box {
    padding: 40px 24px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .empty-icon {
    font-size: 32px;
  }

  .empty-box p {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
    max-width: 460px;
  }

  .entries-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .entry-card {
    padding: 13px 15px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .entry-card.is-pinned {
    border-color: rgba(245, 158, 11, 0.52);
  }

  .entry-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .entry-badges {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .kind-badge {
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 700;
    background: rgba(8, 80, 224, 0.14);
    color: var(--brand-text);
  }

  .kind-badge.kind-image {
    background: rgba(16, 185, 129, 0.16);
    color: #059669;
  }

  .kind-badge.kind-color {
    background: rgba(168, 85, 247, 0.16);
    color: #9333ea;
  }

  .kind-badge.kind-link {
    background: rgba(14, 165, 233, 0.16);
    color: #0284c7;
  }

  .kind-badge.kind-code {
    background: rgba(245, 158, 11, 0.16);
    color: #b45309;
  }

  .pin-badge {
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 700;
    background: rgba(245, 158, 11, 0.18);
    color: #d97706;
  }

  .note-badge {
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 11px;
    background: var(--bg-input);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
  }

  .entry-meta {
    font-size: 11.5px;
    color: var(--text-tertiary);
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .text-preview {
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text-primary);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 110px;
    overflow: hidden;
  }

  .text-preview.link-preview {
    color: var(--brand-text);
    text-decoration: underline;
  }

  .code-preview {
    margin: 0;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-primary);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 120px;
    overflow: auto;
  }

  .color-preview-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .color-swatch {
    width: 40px;
    height: 40px;
    border-radius: 8px;
    border: 1.5px solid var(--border-strong);
    flex-shrink: 0;
  }

  .color-info {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .color-val {
    font-size: 13.5px;
    font-weight: 700;
  }

  .color-hex {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .image-preview-wrap {
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    padding: 8px;
    display: flex;
    align-items: center;
    justify-content: flex-start;
  }

  .entry-thumb {
    max-width: 100%;
    max-height: 160px;
    border-radius: 5px;
    object-fit: contain;
    display: block;
  }

  .edit-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .edit-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }

  .entry-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-top: 4px;
    border-top: 1px solid var(--border-subtle);
  }
</style>
