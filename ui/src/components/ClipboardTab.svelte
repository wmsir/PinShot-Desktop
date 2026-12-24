<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import {
    anonymizeTextWithVault,
    clearPrivacyVault,
    getPrivacyVaultStatus,
    restoreTextWithVault,
    setPrivacyVaultCustomTerms,
    subscribeEvent,
    thumbUrl,
  } from '../lib/api';
  import {
    formatFileSize,
    type ClipboardEntry,
    type ClipboardItemKind,
    type ClipboardMonitorStatus,
    type ClipboardTextTransform,
    type PrivacyVaultStatus,
  } from '../lib/types';

  interface Props {
    entries: ClipboardEntry[];
    queueItems?: ClipboardEntry[];
    status: ClipboardMonitorStatus;
    frameUrl?: (id: string) => string;
    onSearch?: (params: {
      query?: string;
      kind?: ClipboardItemKind | null;
      pinnedOnly?: boolean;
      sourceApp?: string | null;
    }) => Promise<ClipboardEntry[]>;
    onCopy: (entry: ClipboardEntry, plainText?: boolean) => void;
    onTransformCopy?: (entry: ClipboardEntry, transform: ClipboardTextTransform) => void;
    onMergeCopy?: (entryIds: string[], separator: string) => void;
    onToggleQueueMode?: (enabled: boolean) => void;
    onEnqueueEntries?: (entryIds: string[]) => void;
    onRemoveQueueItem?: (entryId: string) => void;
    onClearQueue?: () => void;
    onPopQueueNext?: () => void;
    onSendToTeleprompter?: (entry: ClipboardEntry) => void;
    onSendToSplitDock?: (entry: ClipboardEntry) => void;
    onCompareEntry?: (entry: ClipboardEntry) => void;
    onBulkSendToSplitDock?: (entryIds: string[]) => void;
    onAddToShelf?: (entry: ClipboardEntry) => void;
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
    queueItems = [],
    status,
    onSearch,
    onCopy,
    onTransformCopy,
    onMergeCopy,
    onToggleQueueMode,
    onEnqueueEntries,
    onRemoveQueueItem,
    onClearQueue,
    onPopQueueNext,
    onSendToTeleprompter,
    onSendToSplitDock,
    onCompareEntry,
    onBulkSendToSplitDock,
    onAddToShelf,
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
  let sourceAppFilter = $state('');
  let pinnedOnly = $state(false);
  let showAddForm = $state(false);
  let newSnippetText = $state('');
  let newSnippetNote = $state('');
  let newSnippetPinned = $state(true);
  let editingId = $state<string | null>(null);
  let editNoteDraft = $state('');
  let editTextDraft = $state('');
  let selectedIds = $state<string[]>([]);
  let openCleanerId = $state<string | null>(null);
  let revealedIds = $state<Record<string, boolean>>({});
  let remoteFiltered = $state<ClipboardEntry[] | null>(null);
  let searchSeq = 0;

  // Local RAM-only Bidirectional Privacy Redaction Vault state
  let vaultStatus = $state<PrivacyVaultStatus>({
    activeMappingCount: 0,
    customTerms: [],
    previews: [],
  });
  let vaultCustomInput = $state('');
  let vaultBusy = $state(false);
  let vaultNotice = $state('');
  let vaultExpanded = $state(false);

  let vaultNoticeTimer: ReturnType<typeof setTimeout> | null = null;
  let relTimeTick = $state(Date.now());
  let burnTick = $state(Date.now());
  let clearUnpinnedArmed = $state(false);
  let clearUnpinnedTimer: ReturnType<typeof setTimeout> | null = null;

  function handleClearUnpinnedClick(): void {
    if (!hasUnpinnedEntries) return;
    if (!clearUnpinnedArmed) {
      clearUnpinnedArmed = true;
      if (clearUnpinnedTimer) clearTimeout(clearUnpinnedTimer);
      clearUnpinnedTimer = setTimeout(() => {
        clearUnpinnedArmed = false;
        clearUnpinnedTimer = null;
      }, 4000);
      return;
    }
    clearUnpinnedArmed = false;
    if (clearUnpinnedTimer) {
      clearTimeout(clearUnpinnedTimer);
      clearUnpinnedTimer = null;
    }
    onClearUnpinned();
  }

  function showVaultNotice(msg: string): void {
    vaultNotice = msg;
    if (vaultNoticeTimer) clearTimeout(vaultNoticeTimer);
    vaultNoticeTimer = setTimeout(() => {
      vaultNoticeTimer = null;
      if (vaultNotice === msg) vaultNotice = '';
    }, 3200);
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      try {
        const st = await getPrivacyVaultStatus();
        if (!disposed) {
          vaultStatus = st;
          vaultCustomInput = st.customTerms.join('，');
        }
      } catch {
        // Ignore preview error
      }
      const fn = await subscribeEvent<PrivacyVaultStatus>('privacy-vault-updated', (st) => {
        if (!disposed && st) {
          vaultStatus = st;
        }
      });
      if (disposed) fn();
      else unlisten = fn;
    })();
    let burnTimer: ReturnType<typeof setInterval> | null = null;
    let relTimer: ReturnType<typeof setInterval> | null = null;
    if (typeof window !== 'undefined') {
      burnTimer = setInterval(() => {
        if (typeof document !== 'undefined' && document.hidden) return;
        const now = Date.now();
        if (entries.some((e) => Boolean(e.expiresAt && e.expiresAt > now))) {
          burnTick = now;
        }
      }, 1000);
      relTimer = setInterval(() => {
        if (typeof document !== 'undefined' && document.hidden) return;
        relTimeTick = Date.now();
      }, 60_000);
    }
    return () => {
      disposed = true;
      if (burnTimer) clearInterval(burnTimer);
      if (relTimer) clearInterval(relTimer);
      if (clearUnpinnedTimer) clearTimeout(clearUnpinnedTimer);
      if (vaultNoticeTimer) clearTimeout(vaultNoticeTimer);
      if (unlisten) unlisten();
    };
  });

  async function handleSaveVaultTerms(): Promise<void> {
    const terms = vaultCustomInput
      .split(/[,，;\n；]+/)
      .map((s) => s.trim())
      .filter((s) => s.length >= 2);
    try {
      vaultStatus = await setPrivacyVaultCustomTerms(terms);
      showVaultNotice(`已保存 ${vaultStatus.customTerms.length} 个自定义脱敏词（仅存内存）`);
    } catch (err) {
      showVaultNotice(`保存失败：${String(err)}`);
    }
  }

  async function handleVaultAnonymize(rawText?: string | null): Promise<void> {
    if (vaultBusy) return;
    vaultBusy = true;
    try {
      const res = await anonymizeTextWithVault(rawText ?? null, true);
      vaultStatus = res.status;
      if (res.replacementCount > 0) {
        showVaultNotice(`已替换 ${res.replacementCount} 处敏感信息为占位符并写入剪贴板`);
      } else {
        showVaultNotice('未检测到匹配的敏感字段（可添加自定义人名/公司名）');
      }
    } catch (err) {
      showVaultNotice(String(err));
    } finally {
      vaultBusy = false;
    }
  }

  async function handleVaultRestore(): Promise<void> {
    if (vaultBusy) return;
    vaultBusy = true;
    try {
      const res = await restoreTextWithVault(null, true);
      vaultStatus = res.status;
      if (res.restoredCount > 0) {
        showVaultNotice(`已本地还原 ${res.restoredCount} 处占位符并写入剪贴板（零落盘留痕）`);
      } else {
        showVaultNotice('当前剪贴板中未匹配到可还原的占位符');
      }
    } catch (err) {
      showVaultNotice(String(err));
    } finally {
      vaultBusy = false;
    }
  }

  async function handleVaultClear(): Promise<void> {
    try {
      vaultStatus = await clearPrivacyVault(false);
      showVaultNotice('已清空本次会话的内存映射表');
    } catch (err) {
      showVaultNotice(String(err));
    }
  }

  const TEXT_TRANSFORMS: Array<{ id: ClipboardTextTransform; label: string }> = [
    { id: 'pdf_merge_lines', label: 'PDF 去断行' },
    { id: 'json_pretty', label: 'JSON 美化' },
    { id: 'json_minify', label: 'JSON 压缩' },
    { id: 'remove_empty_lines', label: '去除空行' },
    { id: 'base64_decode', label: 'Base64 解码' },
    { id: 'base64_encode', label: 'Base64 编码' },
    { id: 'timestamp_convert', label: '时间戳互转' },
    { id: 'uppercase', label: '转大写' },
    { id: 'lowercase', label: '转小写' },
  ];

  const SNIPPET_VARS = ['{{date}}', '{{time}}', '{{datetime}}', '{{weekday}}'];

  const sourceApps = $derived.by(() => {
    const set = new Set<string>();
    for (const item of entries) {
      if (item.sourceApp && item.sourceApp.trim()) {
        set.add(item.sourceApp.trim());
      }
    }
    return Array.from(set).sort();
  });

  $effect(() => {
    const q = searchQuery.trim();
    const k = kindFilter;
    const p = pinnedOnly;
    const src = sourceAppFilter;
    if (!onSearch || (!q && !src)) {
      remoteFiltered = null;
      return;
    }
    const entriesRevision = entries
      .map((e) => `${e.id}:${e.pinned ? 1 : 0}:${e.createdAt}:${e.note.length}:${(e.ocrText ?? '').length}`)
      .join('|');
    void entriesRevision;
    const seq = ++searchSeq;
    const timer = setTimeout(() => {
      void onSearch({
        query: q,
        kind: k === 'all' ? null : k,
        pinnedOnly: p,
        sourceApp: src || null,
      })
        .then((res) => {
          if (seq === searchSeq) remoteFiltered = res;
        })
        .catch(() => {
          if (seq === searchSeq) remoteFiltered = null;
        });
    }, 100);
    return () => clearTimeout(timer);
  });

  const selectedIdSet = $derived(new Set(selectedIds));
  const hasUnpinnedEntries = $derived(entries.some((e) => !e.pinned));

  // Prune stale selectedIds whenever entries are deleted or auto-burned.
  $effect(() => {
    if (selectedIds.length === 0) return;
    const liveIds = new Set(entries.map((e) => e.id));
    const pruned = selectedIds.filter((id) => liveIds.has(id));
    if (pruned.length !== selectedIds.length) {
      selectedIds = pruned;
    }
  });

  function toggleSelected(id: string): void {
    if (selectedIdSet.has(id)) {
      selectedIds = selectedIds.filter((x) => x !== id);
    } else {
      selectedIds = [...selectedIds, id];
    }
  }

  function formatRemainingBurn(expiresAt?: number | null): string {
    if (!expiresAt) return '';
    const remSec = Math.max(0, Math.ceil((expiresAt - burnTick) / 1000));
    if (remSec < 60) return `${remSec}秒后焚毁`;
    return `${Math.ceil(remSec / 60)}分钟后焚毁`;
  }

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

  const CLIPBOARD_PAGE_SIZE = 60;
  let visibleLimit = $state(CLIPBOARD_PAGE_SIZE);

  $effect(() => {
    void searchQuery;
    void kindFilter;
    void sourceAppFilter;
    void pinnedOnly;
    visibleLimit = CLIPBOARD_PAGE_SIZE;
  });

  const filteredEntries = $derived.by(() => {
    if (remoteFiltered !== null) {
      return remoteFiltered;
    }
    const terms = searchQuery
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);
    return entries.filter((item) => {
      if (pinnedOnly && !item.pinned) return false;
      if (kindFilter !== 'all' && item.kind !== kindFilter) return false;
      if (sourceAppFilter && (item.sourceApp ?? '').toLowerCase() !== sourceAppFilter.toLowerCase()) {
        return false;
      }
      if (terms.length === 0) return true;
      const hay = `${item.textContent} ${item.previewText} ${item.note} ${item.colorHex ?? ''} ${item.ocrText ?? ''} ${item.sourceApp ?? ''}`.toLowerCase();
      return terms.every((t) => hay.includes(t));
    });
  });

  const visibleEntries = $derived(filteredEntries.slice(0, visibleLimit));
  const remainingEntryCount = $derived(Math.max(0, filteredEntries.length - visibleEntries.length));

  function formatRelativeTime(epochMs: number): string {
    if (!epochMs) return '刚刚';
    const diffSec = Math.max(0, Math.floor((relTimeTick - epochMs) / 1000));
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
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">剪贴板管理</h2>
      <p class="studio-header-sub">
        自动离线记录复制的文本、图片、色值、链接与代码片段 · 支持收藏置顶、搜索过滤与一键贴图
      </p>
    </div>

    <div class="studio-header-actions">
      <button
        type="button"
        class="btn btn-sm btn-primary"
        aria-label="打开全局悬浮剪贴板快捷面板"
        onclick={onOpenPopup}
      >
        <Icon name="zap" size={13} />
        悬浮面板 (Ctrl+Shift+V)
      </button>
      <button
        type="button"
        class="btn btn-sm {status.paused ? 'btn-primary' : 'btn-secondary'}"
        aria-label={status.paused ? '恢复后台自动记录剪贴板' : '暂停后台自动记录剪贴板以保护隐私'}
        onclick={() => onTogglePaused(!status.paused)}
      >
        <Icon name={status.paused ? 'play' : 'pause'} size={12} />
        {status.paused ? '恢复记录' : '隐私暂停'}
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="新增自定义常用文本片段"
        onclick={() => (showAddForm = !showAddForm)}
      >
        <Icon name="plus" size={13} />
        常用片段
      </button>
      <button
        type="button"
        class="btn btn-sm btn-danger"
        disabled={!hasUnpinnedEntries}
        aria-label={clearUnpinnedArmed ? '再次点击确认清空全部未收藏剪贴板记录' : '清空全部未收藏的剪贴板历史记录'}
        onclick={handleClearUnpinnedClick}
      >
        {clearUnpinnedArmed ? '确认清空未收藏？' : '清空未收藏'}
      </button>
    </div>
  </header>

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
      <span class="stat-inline"><Icon name="star" size={12} /> 收藏 {status.pinnedItems} 条</span>
      {#if (status.autoBurnSeconds ?? 0) > 0}
        <span>·</span>
        <span class="stat-inline"><Icon name="lock" size={12} /> 敏感 {Math.round((status.autoBurnSeconds ?? 300) / 60)}分焚毁</span>
      {/if}
    </div>
  </div>

  <!-- Paste Stack (FIFO Sequential Queue Paste) Bar -->
  <div class="queue-strip card" class:queue-active={Boolean(status.queueMode)}>
    <div class="queue-top">
      <div class="queue-left">
        <strong class="strip-heading"><Icon name="layers" size={14} /> 队列顺序粘贴（Paste Stack）</strong>
        <span class="queue-desc">
          {status.queueMode
            ? '录制中：每次 Ctrl+C 自动入队，切到目标表格连续按 Ctrl+Alt+V 依次吐出'
            : '一次性复制多个字段，按 Ctrl+Alt+V 先进先出依次填入表单，告别反复切屏'}
        </span>
      </div>
      <div class="queue-btns">
        {#if onToggleQueueMode}
          <button
            type="button"
            class="btn btn-sm {status.queueMode ? 'btn-primary' : 'btn-secondary'}"
            aria-label={status.queueMode ? '关闭队列自动入队模式' : '开启队列顺序粘贴自动入队模式'}
            onclick={() => onToggleQueueMode(!status.queueMode)}
          >
            {status.queueMode ? '队列录制中' : '开启队列录制'}
          </button>
        {/if}
        {#if onPopQueueNext && queueItems.length > 0}
          <button
            type="button"
            class="btn btn-sm btn-primary"
            aria-label="弹出队列下一条到剪贴板"
            onclick={onPopQueueNext}
          >
            <Icon name="zap" size={12} />
            出队下一条 ({queueItems.length})
          </button>
        {/if}
        {#if onClearQueue && queueItems.length > 0}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="清空当前粘贴队列"
            onclick={onClearQueue}
          >
            清空队列
          </button>
        {/if}
      </div>
    </div>
    {#if queueItems.length > 0}
      <div class="queue-chips">
        {#each queueItems as qi, idx (qi.id)}
          <span class="q-chip">
            <span class="q-idx mono">{idx + 1}</span>
            <span class="q-txt">{qi.kind === 'image' ? `[图 ${qi.imageWidth}×${qi.imageHeight}]` : qi.previewText.slice(0, 26)}</span>
            {#if onRemoveQueueItem}
              <button
                type="button"
                class="q-del"
                aria-label={`从粘贴队列移除第 ${idx + 1} 项`}
                onclick={() => onRemoveQueueItem(qi.id)}
              >
                ✕
              </button>
            {/if}
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Local Bidirectional Privacy Redaction Vault (In-Memory Only) -->
  <div class="vault-strip card">
    <div class="queue-top">
      <div class="queue-left">
        <strong class="strip-heading"><Icon name="shield-check" size={14} /> 双向隐私脱敏保险箱（纯内存 · 零落盘）</strong>
        <span class="queue-desc">
          发送合同、财报或代码给外部工具前，纯离线把手机号/身份证/金额/密钥/自定义人名替换为 [PHONE_1] 占位符；拿到回复后一键还原真实信息。
        </span>
      </div>
      <div class="queue-btns">
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={vaultBusy}
          aria-label="离线将当前系统剪贴板文本中的敏感信息替换为占位符"
          onclick={() => handleVaultAnonymize(null)}
        >
          <Icon name="lock" size={12} />
          脱敏当前剪贴板
        </button>
        <button
          type="button"
          class="btn btn-sm btn-soft"
          disabled={vaultBusy || vaultStatus.activeMappingCount === 0}
          aria-label="将当前系统剪贴板中的占位符一键还原为真实信息"
          onclick={handleVaultRestore}
        >
          <Icon name="unlock" size={12} />
          一键还原 ({vaultStatus.activeMappingCount})
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label={vaultExpanded ? '收起脱敏自定义词与映射预览' : '展开配置自定义脱敏词与映射预览'}
          onclick={() => (vaultExpanded = !vaultExpanded)}
        >
          {vaultExpanded ? '收起配置' : '自定义词 / 映射'}
        </button>
        {#if vaultStatus.activeMappingCount > 0}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="清空内存中的脱敏映射记录"
            onclick={handleVaultClear}
          >
            清空映射
          </button>
        {/if}
      </div>
    </div>

    {#if vaultNotice}
      <div class="vault-notice" role="status">{vaultNotice}</div>
    {/if}

    {#if vaultExpanded}
      <div class="vault-body">
        <div class="vault-terms-row">
          <input
            type="text"
            class="note-input"
            bind:value={vaultCustomInput}
            placeholder="输入需替换的人名、公司名、项目代号（用逗号分隔，如：星辰科技，张三，ProjectX）"
            aria-label="输入双向隐私脱敏的自定义词列表"
          />
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="保存自定义隐私脱敏词列表"
            onclick={handleSaveVaultTerms}
          >
            应用词表
          </button>
        </div>
        {#if vaultStatus.previews.length > 0}
          <div class="vault-pills">
            {#each vaultStatus.previews as item (item.placeholder)}
              <span class="v-pill mono" title={`${item.category}（原值已脱敏遮罩）`}>
                <span class="v-tag">{item.placeholder}</span>
                <span class="v-arrow">→</span>
                <span>{item.maskedOriginal}</span>
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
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
        placeholder={'输入常用回复、邮箱、命令、色值或代码模板…支持动态变量如 {{date}} {{time}} {{weekday}}'}
        aria-label="输入常用片段正文内容"
      ></textarea>
      <div class="var-chips">
        <span class="var-hint">插入动态变量：</span>
        {#each SNIPPET_VARS as v (v)}
          <button
            type="button"
            class="var-btn mono"
            aria-label={`插入动态变量 ${v}`}
            onclick={() => (newSnippetText = `${newSnippetText}${v}`)}
          >
            {v}
          </button>
        {/each}
      </div>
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
      placeholder="搜正文/备注/图片内 OCR 文字，支持中文拼音首字母（如 sfz 身份证、yhk 银行卡）…"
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
      {#if sourceApps.length > 0}
        <select
          class="src-select"
          bind:value={sourceAppFilter}
          aria-label="按复制来源应用筛选剪贴板记录"
        >
          <option value="">全部来源应用</option>
          {#each sourceApps as appName (appName)}
            <option value={appName}>来自 {appName}</option>
          {/each}
        </select>
      {/if}
    </div>
  </div>

  {#if selectedIds.length > 0}
    <div class="bulk-bar card" role="region" aria-label="批量操作选中剪贴板条目">
      <strong class="mono">已选 {selectedIds.length} 条</strong>
      <div class="bulk-btns">
        {#if onMergeCopy}
          <button
            type="button"
            class="btn btn-sm btn-primary"
            aria-label="将选中文本按换行符合并复制"
            onclick={() => {
              onMergeCopy(selectedIds, '\n');
              selectedIds = [];
            }}
          >
            合并复制 (换行)
          </button>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="将选中文本按逗号合并复制"
            onclick={() => {
              onMergeCopy(selectedIds, ', ');
              selectedIds = [];
            }}
          >
            合并复制 (逗号)
          </button>
        {/if}
        {#if onEnqueueEntries}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="将选中条目按顺序加入粘贴队列"
            onclick={() => {
              onEnqueueEntries(selectedIds);
              selectedIds = [];
            }}
          >
            ⚡ 批量入队
          </button>
        {/if}
        {#if onBulkSendToSplitDock}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="将选中剪贴板条目批量放入侧边分屏停靠栏"
            onclick={() => {
              onBulkSendToSplitDock(selectedIds);
              selectedIds = [];
            }}
          >
            ◫ 批量入分屏栏
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="取消多选状态"
          onclick={() => (selectedIds = [])}
        >
          取消选择
        </button>
      </div>
    </div>
  {/if}

  <!-- Entries List -->
  {#if filteredEntries.length === 0}
    <div class="card empty-box">
      <span class="empty-icon-tile"><Icon name="clipboard" size={22} /></span>
      <strong>{entries.length === 0 ? '暂无剪贴板历史记录' : '没有匹配的剪贴板条目'}</strong>
      <p>
        {entries.length === 0
          ? '正常在任意软件中复制文字、截图、颜色或链接即可自动归档；随时按 Ctrl+Shift+V 快速呼出粘贴。'
          : '请尝试清空搜索词或切换上方分类筛选条件。'}
      </p>
    </div>
  {:else}
    <div class="entries-list">
      {#each visibleEntries as entry (entry.id)}
        <article class="card entry-card" class:is-pinned={entry.pinned}>
          <div class="entry-top">
            <div class="entry-badges">
              <input
                type="checkbox"
                checked={selectedIdSet.has(entry.id)}
                aria-label={`多选此剪贴板条目：${entry.previewText.slice(0, 20)}`}
                onchange={() => toggleSelected(entry.id)}
              />
              <span class="kind-badge kind-{entry.kind}">{KIND_LABELS[entry.kind]}</span>
              {#if entry.pinned}
                <span class="pin-badge">★ 收藏</span>
              {/if}
              {#if entry.sourceApp}
                <span class="src-badge" title={entry.sourceTitle || entry.sourceApp}>
                  来源：{entry.sourceApp}
                </span>
              {/if}
              {#if entry.kind === 'image' && entry.ocrText}
                <span class="ocr-badge" title={entry.ocrText}>文 OCR 已索引</span>
              {/if}
              {#if entry.isSensitive}
                <span class="sens-badge">
                  🔒 {entry.sensitiveLabel || '敏感内容'}
                  {#if entry.expiresAt}
                    · {formatRemainingBurn(entry.expiresAt)}
                  {/if}
                </span>
              {/if}
              {#if entry.note}
                <span class="note-badge" data-i18n-skip>{entry.note}</span>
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
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="edit-box"
              onkeydown={(e) => {
                if (e.isComposing || e.keyCode === 229) return;
                if (e.key === 'Escape') {
                  e.preventDefault();
                  e.stopPropagation();
                  editingId = null;
                } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  void saveEdit(entry);
                }
              }}
            >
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
                  取消 (Esc)
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  aria-label="保存剪贴板条目修改"
                  onclick={() => saveEdit(entry)}
                >
                  保存修改 (Ctrl+Enter)
                </button>
              </div>
            </div>
          {:else if entry.kind === 'image'}
            <div class="image-preview-wrap">
              <img
                src={thumbUrl(entry.frameId)}
                alt="剪贴板图片预览"
                class="entry-thumb"
                loading="lazy"
                decoding="async"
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
            <pre class="code-preview mono selectable">{entry.isSensitive && !revealedIds[entry.id] ? entry.previewText : entry.textContent}</pre>
          {:else}
            <div class="text-preview selectable" data-i18n-skip class:link-preview={entry.kind === 'link'}>
              {entry.isSensitive && !revealedIds[entry.id] ? entry.previewText : entry.textContent}
            </div>
          {/if}

          {#if entry.kind !== 'image' && openCleanerId === entry.id && onTransformCopy}
            <div class="cleaner-drawer">
              {#each TEXT_TRANSFORMS as tf (tf.id)}
                <button
                  type="button"
                  class="var-btn"
                  aria-label={`执行 ${tf.label} 并复制到剪贴板`}
                  onclick={() => {
                    onTransformCopy(entry, tf.id);
                    openCleanerId = null;
                  }}
                >
                  {tf.label}
                </button>
              {/each}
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
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                title="离线替换其中敏感字段为占位符并写入剪贴板，稍后可一键还原"
                aria-label="双向隐私脱敏并复制此条目"
                onclick={() => handleVaultAnonymize(entry.textContent)}
              >
                🛡️ 脱敏复制
              </button>
              {#if entry.isSensitive}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label={revealedIds[entry.id] ? '重新遮罩敏感内容' : '临时明文查看敏感内容'}
                  onclick={() =>
                    (revealedIds = { ...revealedIds, [entry.id]: !revealedIds[entry.id] })}
                >
                  {revealedIds[entry.id] ? '🙈 遮罩' : '👁 明文'}
                </button>
              {/if}
              {#if onTransformCopy}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="展开文本清洗与格式转换工具"
                  onclick={() => (openCleanerId = openCleanerId === entry.id ? null : entry.id)}
                >
                  🧹 清洗
                </button>
              {/if}
              {#if onSendToTeleprompter}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  title="送入录屏隐形悬浮提词器（仅自己可见，不入视频）"
                  aria-label="将此文本送入录屏隐形提词器"
                  onclick={() => onSendToTeleprompter(entry)}
                >
                  🎬 提词
                </button>
              {/if}
            {/if}
            {#if onEnqueueEntries}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                title="加入粘贴队列，按 Ctrl+Alt+V 依次出队"
                aria-label="将此条目加入顺序粘贴队列"
                onclick={() => onEnqueueEntries([entry.id])}
              >
                +入队
              </button>
            {/if}
            {#if onAddToShelf}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                title="放入中转暂存篮"
                aria-label="将此条目放入中转暂存篮"
                onclick={() => onAddToShelf(entry)}
              >
                🧺 暂存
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
            {#if onSendToSplitDock}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="将此剪贴板条目加入侧边分屏停靠栏"
                onclick={() => onSendToSplitDock(entry)}
              >
                ◫ 分屏栏
              </button>
            {/if}
            {#if entry.kind === 'image' && onCompareEntry}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="以此剪贴板图片打开双图分屏对比"
                onclick={() => onCompareEntry(entry)}
              >
                ⇄ 双图对比
              </button>
            {/if}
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
    {#if remainingEntryCount > 0}
      <div class="load-more-row">
        <button
          type="button"
          class="btn btn-secondary"
          aria-label={`再加载 ${Math.min(CLIPBOARD_PAGE_SIZE, remainingEntryCount)} 条剪贴板记录`}
          onclick={() => (visibleLimit += CLIPBOARD_PAGE_SIZE)}
        >
          加载更多（剩余 {remainingEntryCount} 条）
        </button>
        <button
          type="button"
          class="btn btn-soft"
          aria-label={`展开全部 ${filteredEntries.length} 条剪贴板记录`}
          onclick={() => (visibleLimit = filteredEntries.length)}
        >
          全部展开
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  .strip-heading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .stat-inline {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .empty-icon-tile {
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 13px;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .search-input:focus {
    outline: none;
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 3px var(--brand-soft);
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
    background: var(--brand-primary);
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
    content-visibility: auto;
    contain-intrinsic-size: auto 180px;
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
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .kind-badge.kind-color {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
  }

  .kind-badge.kind-link {
    background: color-mix(in srgb, var(--brand-primary) 14%, transparent);
    color: var(--brand-text);
  }

  .kind-badge.kind-code {
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .pin-badge {
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 700;
    background: var(--status-warning-bg);
    color: var(--status-warning);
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
    color: var(--text-muted);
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

  .queue-strip {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .queue-strip.queue-active {
    border-color: var(--status-success);
    background: color-mix(in srgb, var(--status-success) 6%, var(--bg-card));
  }

  .queue-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .queue-left {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }

  .queue-desc {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .queue-btns {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .queue-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .q-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border-radius: 99px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
  }

  .q-idx {
    font-weight: 700;
    color: var(--brand-text);
  }

  .q-del {
    color: var(--text-muted);
    font-size: 10.5px;
  }

  .q-del:hover {
    color: var(--status-danger);
  }

  .var-chips,
  .cleaner-drawer {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .var-hint {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .var-btn {
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 11px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .var-btn:hover {
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .src-select {
    height: 28px;
    padding: 0 8px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .bulk-bar {
    padding: 9px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    border-color: var(--brand-primary);
  }

  .bulk-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .src-badge {
    padding: 1px 7px;
    border-radius: 99px;
    font-size: 11px;
    background: var(--bg-input);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  .ocr-badge {
    padding: 1px 7px;
    border-radius: 99px;
    font-size: 11px;
    background: color-mix(in srgb, var(--brand-primary) 14%, transparent);
    color: var(--brand-text);
    font-weight: 600;
  }

  .sens-badge {
    padding: 1px 7px;
    border-radius: 99px;
    font-size: 11px;
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-weight: 600;
  }

  .vault-strip {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    border-left: 3px solid var(--brand-primary);
  }

  .vault-notice {
    font-size: 12px;
    padding: 6px 10px;
    border-radius: 7px;
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .vault-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px dashed var(--border-subtle);
  }

  .vault-terms-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .vault-terms-row .note-input {
    flex: 1;
  }

  .vault-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .v-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border-radius: 99px;
    font-size: 11px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .v-tag {
    color: var(--brand-text);
    font-weight: 700;
  }

  .v-arrow {
    color: var(--text-muted);
  }

  .load-more-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 8px 0 4px;
  }

  .q-txt {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
