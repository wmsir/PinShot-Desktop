<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import { openExternalUrl } from '../lib/api';
  import {
    DEFAULT_VAULT_SERVER_URL,
    DEFAULT_VAULT_WEB_PORTAL_URL,
    createVaultEventPoller,
    formatVaultBytes,
    splitHighlightSegments,
    vaultV17BatchZip,
    vaultV17CreateShare,
    vaultV17DownloadItem,
    vaultV17GetQuota,
    vaultV17GetVersions,
    vaultV17List,
    vaultV17Mkdir,
    vaultV17Move,
    vaultV17Purge,
    vaultV17Rename,
    vaultV17Restore,
    vaultV17RestoreVersion,
    vaultV17Search,
    vaultV17Trash,
    vaultV17UpdateOcrIndex,
    vaultV17UploadChunked,
    type VaultEventPoller,
    type VaultV17ClientConfig,
    type VaultV17Event,
    type VaultV17Item,
    type VaultV17Quota,
    type VaultV17SearchHit,
    type VaultV17ShareResult,
    type VaultV17UploadProgress,
    type VaultV17VersionEntry,
  } from '../lib/apiVaultV17';

  export interface Props {
    open?: boolean;
    accessToken?: string;
    serverUrl?: string;
    initialFolder?: string;
    sourceDevice?: string;
    webPortalUrl?: string;
    onClose?: () => void;
    onNotify?: (msg: string) => void;
    onOpenItem?: (item: VaultV17Item, bytes: Uint8Array) => void;
    onSaveZip?: (bytes: Uint8Array, suggestedName: string) => Promise<void> | void;
    onEvents?: (events: VaultV17Event[]) => void;
  }

  let {
    open = false,
    accessToken = '',
    serverUrl = DEFAULT_VAULT_SERVER_URL,
    initialFolder = '/',
    sourceDevice = 'PinShot Desktop',
    webPortalUrl = DEFAULT_VAULT_WEB_PORTAL_URL,
    onClose,
    onNotify,
    onOpenItem,
    onSaveZip,
    onEvents,
  }: Props = $props();

  let currentFolder = $state('/');
  let viewTrash = $state(false);
  let allFolders = $state<string[]>(['/']);
  let items = $state<VaultV17Item[]>([]);
  let quota = $state<VaultV17Quota | null>(null);
  let loading = $state(false);
  let busyText = $state('');
  let errorText = $state('');

  // Search state
  let searchQuery = $state('');
  let searchScoped = $state(false);
  let searchResults = $state<VaultV17SearchHit[] | null>(null);
  let searching = $state(false);

  // Selection & batch actions
  let selectedIds = $state<string[]>([]);
  let showMoveModal = $state(false);
  let moveTargetIds = $state<string[]>([]);
  let moveTargetFolder = $state('/');

  // Folder creation
  let showMkdir = $state(false);
  let newFolderName = $state('');

  // Chunked upload state
  let dragActive = $state(false);
  let uploadProgress = $state<VaultV17UploadProgress | null>(null);
  let uploadFileName = $state('');
  let uploadAbortCtrl: AbortController | null = null;
  let lastInstantDedupBanner = $state('');
  let fileInputEl = $state<HTMLInputElement | null>(null);

  // Rename modal
  let renameTarget = $state<VaultV17Item | null>(null);
  let renameDraft = $state('');

  // Version history modal
  let versionsTarget = $state<VaultV17Item | null>(null);
  let versionsList = $state<VaultV17VersionEntry[]>([]);
  let loadingVersions = $state(false);

  // Public share link modal
  let shareTarget = $state<VaultV17Item | null>(null);
  let sharePassword = $state('');
  let shareExpiresHours = $state(168);
  let shareMaxViews = $state(0);
  let shareResult = $state<VaultV17ShareResult | null>(null);

  // Folder / Multi-File Collection Share modal
  interface VaultCollectionShareEntry {
    shareId: string;
    shareUrl: string;
    title: string;
    folderPath: string;
    hasPassword: boolean;
    createdAt: number;
    expiresAt: number;
    itemCount: number;
    viewCount?: number;
  }
  let showColShareModal = $state(false);
  let colShareFolder = $state('/');
  let colShareItemIds = $state<string[]>([]);
  let colShareTitle = $state('');
  let colSharePassword = $state('');
  let colShareExpiresHours = $state(168);
  let colShareResult = $state<VaultCollectionShareEntry | null>(null);
  let colShareList = $state<VaultCollectionShareEntry[]>([]);
  let loadingColShares = $state(false);

  // OCR / Tags metadata modal
  let metaTarget = $state<VaultV17Item | null>(null);
  let metaOcrDraft = $state('');
  let metaTagsDraft = $state('');

  // Live delta events
  let recentEvents = $state<VaultV17Event[]>([]);
  let poller: VaultEventPoller | null = null;

  const clientCfg = $derived<VaultV17ClientConfig>({
    accessToken,
    serverUrl,
  });

  const quotaPercent = $derived.by(() => {
    if (!quota || quota.quotaBytes <= 0) return 0;
    return Math.min(100, Math.round((quota.usedBytes / quota.quotaBytes) * 100));
  });

  const displayedItems = $derived<Array<VaultV17Item | VaultV17SearchHit>>(
    searchResults !== null ? searchResults : items
  );

  const selectedSet = $derived(new Set(selectedIds));

  function notify(msg: string): void {
    onNotify?.(msg);
  }

  function formatTime(ms: number): string {
    if (!ms || !Number.isFinite(ms)) return '—';
    const d = new Date(ms);
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }

  async function refreshVault(targetFolder = currentFolder): Promise<void> {
    if (!accessToken) {
      items = [];
      quota = null;
      return;
    }
    loading = true;
    errorText = '';
    try {
      const [q, list] = await Promise.all([
        vaultV17GetQuota(clientCfg),
        vaultV17List(clientCfg, {
          folder: targetFolder,
          trashOnly: viewTrash,
          includeTrash: false,
        }),
      ]);
      quota = q;
      currentFolder = list.folder;
      allFolders = list.allFolders.length > 0 ? list.allFolders : ['/'];
      items = list.items;
      selectedIds = selectedIds.filter((id) => list.items.some((i) => i.id === id));
    } catch (err) {
      errorText = err instanceof Error ? err.message : '加载云文档空间失败';
    } finally {
      loading = false;
    }
  }

  function stopPoller(): void {
    if (poller) {
      poller.stop();
      poller = null;
    }
  }

  function startPoller(): void {
    stopPoller();
    if (!open || !accessToken) return;
    poller = createVaultEventPoller(clientCfg, {
      intervalMs: 12000,
      onEvents: (evs) => {
        recentEvents = [...evs.slice().reverse(), ...recentEvents].slice(0, 12);
        onEvents?.(evs);
        const remoteUpload = evs.find(
          (e) => e.type === 'upload' && e.sourceDevice && e.sourceDevice !== sourceDevice
        );
        if (remoteUpload) {
          notify(`收到来自「${remoteUpload.sourceDevice}」的新云端文档：${remoteUpload.itemName}`);
        }
        void refreshVault(currentFolder);
      },
    });
    poller.start();
  }

  $effect(() => {
    if (open) {
      currentFolder = initialFolder || '/';
      viewTrash = false;
      searchResults = null;
      searchQuery = '';
      if (accessToken) {
        void refreshVault(initialFolder || '/');
        startPoller();
      }
    } else {
      stopPoller();
    }
  });

  onDestroy(() => {
    stopPoller();
    uploadAbortCtrl?.abort();
  });

  function handleKeydown(e: KeyboardEvent): void {
    if (!open) return;
    if (e.key === 'Escape') {
      if (showColShareModal) {
        showColShareModal = false;
        return;
      }
      if (shareTarget) {
        shareTarget = null;
        return;
      }
      if (versionsTarget) {
        versionsTarget = null;
        return;
      }
      if (renameTarget) {
        renameTarget = null;
        return;
      }
      if (metaTarget) {
        metaTarget = null;
        return;
      }
      if (showMoveModal) {
        showMoveModal = false;
        return;
      }
      onClose?.();
    }
  }

  async function selectFolder(folder: string): Promise<void> {
    viewTrash = false;
    searchResults = null;
    currentFolder = folder;
    selectedIds = [];
    await refreshVault(folder);
  }

  async function openRecycleBin(): Promise<void> {
    viewTrash = true;
    searchResults = null;
    selectedIds = [];
    await refreshVault('/');
  }

  async function submitMkdir(): Promise<void> {
    const clean = newFolderName.trim().replace(/^\/+|\/+$/g, '');
    if (!clean) return;
    const fullPath = currentFolder === '/' ? `/${clean}` : `${currentFolder}/${clean}`;
    busyText = '正在新建文件夹…';
    errorText = '';
    try {
      const res = await vaultV17Mkdir(clientCfg, fullPath);
      allFolders = res.allFolders;
      newFolderName = '';
      showMkdir = false;
      notify(`已创建文件夹 ${res.folderPath}`);
      await selectFolder(res.folderPath);
    } catch (err) {
      errorText = err instanceof Error ? err.message : '创建文件夹失败';
    } finally {
      busyText = '';
    }
  }

  async function runSearch(): Promise<void> {
    const q = searchQuery.trim();
    if (!q) {
      searchResults = null;
      return;
    }
    searching = true;
    errorText = '';
    try {
      const res = await vaultV17Search(
        clientCfg,
        q,
        searchScoped ? currentFolder : '/',
        viewTrash
      );
      searchResults = res.results;
    } catch (err) {
      errorText = err instanceof Error ? err.message : '全文搜索失败';
    } finally {
      searching = false;
    }
  }

  function clearSearch(): void {
    searchQuery = '';
    searchResults = null;
  }

  async function uploadSelectedFiles(files: FileList | File[]): Promise<void> {
    const list = [...files];
    if (list.length === 0) return;
    errorText = '';
    lastInstantDedupBanner = '';
    for (const file of list) {
      uploadAbortCtrl = new AbortController();
      uploadFileName = file.name;
      try {
        const res = await vaultV17UploadChunked(clientCfg, {
          file,
          fileName: file.name,
          folder: viewTrash ? '/' : currentFolder,
          mimeType: file.type || undefined,
          sourceDevice,
          signal: uploadAbortCtrl.signal,
          onProgress: (p) => {
            uploadProgress = p;
          },
        });
        quota = res.quota;
        if (res.instantDedup) {
          lastInstantDedupBanner = `⚡ 秒传成功：${res.item.name}（零流量瞬间入库）`;
          notify(lastInstantDedupBanner);
        } else {
          notify(`已上传至云文档空间：${res.item.name}`);
        }
      } catch (err) {
        errorText = err instanceof Error ? err.message : `上传 ${file.name} 失败`;
        break;
      } finally {
        uploadAbortCtrl = null;
      }
    }
    uploadProgress = null;
    uploadFileName = '';
    await refreshVault(currentFolder);
  }

  function handleFileInputChange(e: Event): void {
    const input = e.currentTarget as HTMLInputElement;
    if (input.files && input.files.length > 0) {
      void uploadSelectedFiles(input.files);
      input.value = '';
    }
  }

  function handleDrop(e: DragEvent): void {
    e.preventDefault();
    dragActive = false;
    if (e.dataTransfer?.files && e.dataTransfer.files.length > 0) {
      void uploadSelectedFiles(e.dataTransfer.files);
    }
  }

  function toggleSelect(itemId: string): void {
    if (selectedSet.has(itemId)) {
      selectedIds = selectedIds.filter((id) => id !== itemId);
    } else {
      selectedIds = [...selectedIds, itemId];
    }
  }

  function toggleSelectAll(): void {
    if (selectedIds.length === displayedItems.length && displayedItems.length > 0) {
      selectedIds = [];
    } else {
      selectedIds = displayedItems.map((i) => i.id);
    }
  }

  async function handleDownloadOrOpen(item: VaultV17Item): Promise<void> {
    busyText = `正在拉取 ${item.name}…`;
    errorText = '';
    try {
      const res = await vaultV17DownloadItem(clientCfg, item.id);
      if (onOpenItem) {
        onOpenItem(item, res.bytes);
      } else {
        notify(`已拉取 ${item.name}（${formatVaultBytes(res.bytes.byteLength)}）`);
      }
    } catch (err) {
      errorText = err instanceof Error ? err.message : '拉取文档失败';
    } finally {
      busyText = '';
    }
  }

  async function handleBatchZip(): Promise<void> {
    if (selectedIds.length === 0) return;
    busyText = `正在打包 ${selectedIds.length} 份云文档为 ZIP…`;
    errorText = '';
    try {
      const zipBytes = await vaultV17BatchZip(clientCfg, selectedIds);
      const suggested = `pinshot-vault-batch-${selectedIds.length}files.zip`;
      if (onSaveZip) {
        await onSaveZip(zipBytes, suggested);
      }
      notify(`已完成 ${selectedIds.length} 份文档 ZIP 打包（${formatVaultBytes(zipBytes.byteLength)}）`);
    } catch (err) {
      errorText = err instanceof Error ? err.message : '批量打包下载失败';
    } finally {
      busyText = '';
    }
  }

  function openRenameModal(item: VaultV17Item): void {
    renameTarget = item;
    renameDraft = item.name;
  }

  async function submitRename(): Promise<void> {
    if (!renameTarget || !renameDraft.trim()) return;
    busyText = '正在重命名…';
    errorText = '';
    try {
      const res = await vaultV17Rename(clientCfg, renameTarget.id, renameDraft.trim());
      notify(`已重命名为 ${res.item.name}`);
      renameTarget = null;
      await refreshVault(currentFolder);
      if (searchResults !== null) await runSearch();
    } catch (err) {
      errorText = err instanceof Error ? err.message : '重命名失败';
    } finally {
      busyText = '';
    }
  }

  function openMoveModal(ids: string[]): void {
    moveTargetIds = [...ids];
    moveTargetFolder = currentFolder;
    showMoveModal = true;
  }

  async function submitMove(): Promise<void> {
    if (moveTargetIds.length === 0) return;
    busyText = '正在移动文档…';
    errorText = '';
    try {
      const res = await vaultV17Move(clientCfg, moveTargetIds, moveTargetFolder);
      notify(`已将 ${res.movedCount} 份文档移动至 ${res.targetFolder}`);
      showMoveModal = false;
      selectedIds = [];
      await refreshVault(currentFolder);
    } catch (err) {
      errorText = err instanceof Error ? err.message : '移动文档失败';
    } finally {
      busyText = '';
    }
  }

  async function openVersionsModal(item: VaultV17Item): Promise<void> {
    versionsTarget = item;
    versionsList = [];
    loadingVersions = true;
    errorText = '';
    try {
      const res = await vaultV17GetVersions(clientCfg, item.id);
      versionsList = res.versions;
    } catch (err) {
      errorText = err instanceof Error ? err.message : '获取历史版本失败';
    } finally {
      loadingVersions = false;
    }
  }

  async function handleRestoreVersion(ver: VaultV17VersionEntry): Promise<void> {
    if (!versionsTarget) return;
    busyText = '正在回滚历史版本…';
    errorText = '';
    try {
      const res = await vaultV17RestoreVersion(clientCfg, versionsTarget.id, ver.versionId);
      quota = res.quota;
      notify(`已将 ${res.item.name} 回滚至所选历史版本`);
      await openVersionsModal(res.item);
      await refreshVault(currentFolder);
    } catch (err) {
      errorText = err instanceof Error ? err.message : '回滚历史版本失败';
    } finally {
      busyText = '';
    }
  }

  function openShareModal(item: VaultV17Item): void {
    shareTarget = item;
    sharePassword = '';
    shareExpiresHours = 168;
    shareMaxViews = 0;
    shareResult = null;
  }

  async function submitShare(): Promise<void> {
    if (!shareTarget) return;
    busyText = '正在生成云端分享链接…';
    errorText = '';
    try {
      shareResult = await vaultV17CreateShare(clientCfg, shareTarget.id, {
        password: sharePassword.trim(),
        expiresInHours: Number(shareExpiresHours || 168),
        maxViews: Number(shareMaxViews || 0),
        title: shareTarget.name,
      });
      notify('已生成公开分享链接（无需重新上传）');
    } catch (err) {
      errorText = err instanceof Error ? err.message : '创建分享链接失败';
    } finally {
      busyText = '';
    }
  }

  async function copyShareUrl(): Promise<void> {
    if (!shareResult?.shareUrl) return;
    try {
      await navigator.clipboard.writeText(shareResult.shareUrl);
      notify('已复制公开分享链接');
    } catch {
      notify(`分享链接：${shareResult.shareUrl}`);
    }
  }

  function resolveApiBase(): string {
    return String(serverUrl || DEFAULT_VAULT_SERVER_URL).trim().replace(/\/+$/, '');
  }

  async function refreshCollectionShares(): Promise<void> {
    if (!accessToken) return;
    loadingColShares = true;
    try {
      const res = await fetch(`${resolveApiBase()}/api/v1/vault/collections`, {
        method: 'GET',
        headers: {
          Accept: 'application/json',
          Authorization: `Bearer ${accessToken}`,
        },
        cache: 'no-store',
      });
      const data = (await res.json()) as {
        ok?: boolean;
        collections?: VaultCollectionShareEntry[];
      };
      if (res.ok && data.ok !== false && Array.isArray(data.collections)) {
        colShareList = data.collections;
      }
    } catch {
      // ignore transient refresh failure
    } finally {
      loadingColShares = false;
    }
  }

  function openCollectionShareModal(folderPath: string, explicitItemIds: string[] = []): void {
    colShareFolder = folderPath || '/';
    colShareItemIds = [...explicitItemIds];
    colShareTitle =
      explicitItemIds.length > 0
        ? `云空间精选合集（${explicitItemIds.length} 份文档）`
        : folderPath === '/'
          ? '云空间根目录合集'
          : `${folderPath.split('/').filter(Boolean).pop() || '文件夹'} 合集`;
    colSharePassword = '';
    colShareExpiresHours = 168;
    colShareResult = null;
    showColShareModal = true;
    void refreshCollectionShares();
  }

  async function submitCollectionShare(): Promise<void> {
    if (!accessToken) return;
    busyText = '正在创建文件夹合集分享链接…';
    errorText = '';
    try {
      const res = await fetch(`${resolveApiBase()}/api/v1/vault/collections/share`, {
        method: 'POST',
        headers: {
          Accept: 'application/json',
          'Content-Type': 'application/json',
          Authorization: `Bearer ${accessToken}`,
        },
        body: JSON.stringify({
          folderPath: colShareFolder,
          itemIds: colShareItemIds.length > 0 ? colShareItemIds : undefined,
          title: colShareTitle.trim() || undefined,
          password: colSharePassword.trim() || undefined,
          expiresInHours: Number(colShareExpiresHours || 168),
        }),
        cache: 'no-store',
      });
      const data = (await res.json()) as VaultCollectionShareEntry & {
        ok?: boolean;
        error?: string;
      };
      if (!res.ok || data.ok === false) {
        throw new Error(data.error || `创建合集分享失败（HTTP ${res.status}）`);
      }
      colShareResult = data;
      notify(`已生成合集分享链接（包含 ${data.itemCount} 份文档）`);
      void refreshCollectionShares();
    } catch (err) {
      errorText = err instanceof Error ? err.message : '创建合集分享失败';
    } finally {
      busyText = '';
    }
  }

  async function copyCollectionShareLink(entry: VaultCollectionShareEntry, withPwd = false): Promise<void> {
    const lines = [`${entry.title}`, `网页预览与打包链接：${entry.shareUrl}`];
    if (withPwd && colSharePassword.trim()) {
      lines.push(`提取码：${colSharePassword.trim()}`);
    }
    const text = withPwd && colSharePassword.trim() ? lines.join('\n') : entry.shareUrl;
    try {
      await navigator.clipboard.writeText(text);
      notify(withPwd && colSharePassword.trim() ? '已复制合集链接与提取码' : '已复制合集分享链接');
    } catch {
      notify(`合集链接：${entry.shareUrl}`);
    }
  }

  async function revokeCollectionShare(shareId: string): Promise<void> {
    if (!accessToken || !shareId) return;
    busyText = '正在取消合集分享…';
    errorText = '';
    try {
      const res = await fetch(
        `${resolveApiBase()}/api/v1/vault/collections/${encodeURIComponent(shareId)}`,
        {
          method: 'DELETE',
          headers: {
            Accept: 'application/json',
            Authorization: `Bearer ${accessToken}`,
          },
          cache: 'no-store',
        }
      );
      const data = (await res.json()) as { ok?: boolean; error?: string };
      if (!res.ok || data.ok === false) {
        throw new Error(data.error || '取消合集分享失败');
      }
      if (colShareResult?.shareId === shareId) {
        colShareResult = null;
      }
      notify('已取消该合集分享链接');
      await refreshCollectionShares();
    } catch (err) {
      errorText = err instanceof Error ? err.message : '取消合集分享失败';
    } finally {
      busyText = '';
    }
  }

  function openMetaModal(item: VaultV17Item): void {
    metaTarget = item;
    metaOcrDraft = item.ocrText || '';
    metaTagsDraft = (item.tags || []).join(', ');
  }

  async function submitMeta(): Promise<void> {
    if (!metaTarget) return;
    busyText = '正在更新检索标签与识字正文…';
    errorText = '';
    try {
      const parsedTags = metaTagsDraft
        .split(/[,，;\n]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      await vaultV17UpdateOcrIndex(clientCfg, metaTarget.id, {
        ocrText: metaOcrDraft,
        tags: parsedTags,
      });
      notify('已更新云文档全文检索索引与标签');
      metaTarget = null;
      await refreshVault(currentFolder);
      if (searchResults !== null) await runSearch();
    } catch (err) {
      errorText = err instanceof Error ? err.message : '更新文档索引失败';
    } finally {
      busyText = '';
    }
  }

  async function handleTrashAction(item: VaultV17Item, action: 'trash' | 'restore' | 'purge'): Promise<void> {
    busyText = action === 'trash' ? '正在移入回收站…' : action === 'restore' ? '正在还原文档…' : '正在彻底删除…';
    errorText = '';
    try {
      if (action === 'trash') {
        const r = await vaultV17Trash(clientCfg, item.id);
        quota = r;
        notify(`已移入回收站：${item.name}`);
      } else if (action === 'restore') {
        const r = await vaultV17Restore(clientCfg, item.id);
        quota = r;
        notify(`已从回收站还原：${item.name}`);
      } else {
        const r = await vaultV17Purge(clientCfg, item.id);
        quota = r;
        notify(`已彻底删除：${item.name}`);
      }
      await refreshVault(currentFolder);
    } catch (err) {
      errorText = err instanceof Error ? err.message : '操作失败';
    } finally {
      busyText = '';
    }
  }

  async function openWebPortal(): Promise<void> {
    try {
      await openExternalUrl(webPortalUrl);
    } catch {
      notify(`网页版地址：${webPortalUrl}`);
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <div
    class="vault-drawer-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose?.();
    }}
  >
    <div
      class="vault-drawer-sheet"
      role="dialog"
      aria-modal="true"
      aria-label="个人云文档空间"
    >
      <header class="vault-drawer-head">
        <div class="head-title">
          <span class="head-icon"><Icon name="cloud" size={18} /></span>
          <div>
            <h2>个人云文档空间</h2>
            <p class="head-sub">大文件断点续传 · 秒传去重 · 历史版本回滚 · 跨文件夹全文检索</p>
          </div>
        </div>
        <div class="head-actions">
          <button
            type="button"
            class="btn btn-soft btn-sm"
            onclick={openWebPortal}
            aria-label="在浏览器打开网页版个人云文档空间"
          >
            <Icon name="external-link" size={13} />
            <span>网页版云空间</span>
          </button>
          <button
            type="button"
            class="btn-icon"
            onclick={() => void refreshVault(currentFolder)}
            disabled={loading || !accessToken}
            aria-label="刷新云文档列表"
          >
            <Icon name={loading ? 'loader' : 'refresh'} size={15} />
          </button>
          <button
            type="button"
            class="btn-icon"
            onclick={() => onClose?.()}
            aria-label="关闭个人云文档空间"
          >
            <Icon name="x" size={16} />
          </button>
        </div>
      </header>

      {#if !accessToken}
        <div class="vault-empty-auth">
          <Icon name="lock" size={28} />
          <h3>请先登录官方账号</h3>
          <p>登录官方账号后即可畅享个人云文档空间、多端实时同步、大文件秒传与网页版随时随地访问。</p>
          <button type="button" class="btn btn-primary" onclick={openWebPortal}>
            前往网页版云空间
          </button>
        </div>
      {:else}
        <!-- Quota & Global Search Bar -->
        <div class="vault-top-strip">
          <div class="quota-box">
            <div class="quota-row">
              <span class="quota-badge" class:pro={quota?.isPro}>
                {quota?.isPro ? '专业版 5 GB' : '免费版 500 MB'}
              </span>
              <span class="mono quota-nums">
                {formatVaultBytes(quota?.usedBytes ?? 0)} / {formatVaultBytes(quota?.quotaBytes ?? 0)}
              </span>
              <span class="quota-meta">
                {quota?.itemCount ?? 0} 份文档 · 回收站 {quota?.trashCount ?? 0}
              </span>
            </div>
            <div class="quota-bar-track" role="progressbar" aria-valuenow={quotaPercent} aria-valuemin={0} aria-valuemax={100}>
              <div class="quota-bar-fill" style={`width:${quotaPercent}%`}></div>
            </div>
          </div>

          <search class="vault-search-box">
            <form
              class="search-form"
              onsubmit={(e) => {
                e.preventDefault();
                void runSearch();
              }}
            >
              <Icon name="search" size={14} />
              <input
                type="search"
                class="search-input"
                placeholder="全局搜索文件名、标签或扫描识字全文…"
                aria-label="搜索云文档文件名、标签与识字正文"
                bind:value={searchQuery}
              />
              <label class="scope-check">
                <input type="checkbox" bind:checked={searchScoped} />
                <span>仅当前目录</span>
              </label>
              {#if searchResults !== null}
                <button type="button" class="btn btn-ghost btn-sm" onclick={clearSearch}>清除</button>
              {/if}
              <button type="submit" class="btn btn-primary btn-sm" disabled={searching}>
                {searching ? '搜索中…' : '搜索'}
              </button>
            </form>
          </search>
        </div>

        {#if errorText}
          <div class="vault-alert is-err" role="alert">
            <Icon name="alert-triangle" size={14} />
            <span>{errorText}</span>
          </div>
        {/if}

        {#if lastInstantDedupBanner}
          <div class="vault-alert is-ok">
            <Icon name="sparkles" size={14} />
            <span>{lastInstantDedupBanner}</span>
          </div>
        {/if}

        {#if busyText}
          <div class="vault-alert is-info">
            <Icon name="loader" size={14} />
            <span>{busyText}</span>
          </div>
        {/if}

        <div class="vault-body-grid">
          <!-- Left Sidebar: Folders & Recycle Bin -->
          <aside class="vault-sidebar" aria-label="云空间文件夹">
            <div class="side-head">
              <strong>文件夹目录</strong>
              <button
                type="button"
                class="btn-icon"
                onclick={() => (showMkdir = !showMkdir)}
                aria-label="新建文件夹"
              >
                <Icon name="plus" size={14} />
              </button>
            </div>

            {#if showMkdir}
              <form
                class="mkdir-form"
                onsubmit={(e) => {
                  e.preventDefault();
                  void submitMkdir();
                }}
              >
                <input
                  type="text"
                  class="mini-input"
                  placeholder="输入子文件夹名称"
                  bind:value={newFolderName}
                />
                <button type="submit" class="btn btn-primary btn-sm">创建</button>
              </form>
            {/if}

            <ul class="folder-list">
              {#each allFolders as fp (fp)}
                <li class="folder-row">
                  <button
                    type="button"
                    class="folder-btn"
                    class:active={!viewTrash && searchResults === null && currentFolder === fp}
                    onclick={() => void selectFolder(fp)}
                  >
                    <Icon name="folder" size={14} />
                    <span class="folder-label">{fp === '/' ? '全部文档根目录' : fp}</span>
                  </button>
                  <button
                    type="button"
                    class="btn-icon folder-share-btn"
                    onclick={() => openCollectionShareModal(fp)}
                    aria-label={`分享文件夹 ${fp === '/' ? '根目录' : fp} 合集`}
                    title="生成文件夹合集分享链接"
                  >
                    <Icon name="globe" size={12} />
                  </button>
                </li>
              {/each}
            </ul>

            <div class="side-divider"></div>

            <button
              type="button"
              class="folder-btn trash-nav"
              class:active={viewTrash}
              onclick={() => void openRecycleBin()}
            >
              <Icon name="trash" size={14} />
              <span>回收站 ({quota?.trashCount ?? 0})</span>
            </button>

            {#if recentEvents.length > 0}
              <div class="side-events">
                <div class="side-head"><strong>最近同步动态</strong></div>
                <ul class="event-mini-list">
                  {#each recentEvents.slice(0, 4) as ev (ev.seq)}
                    <li>
                      <span class="ev-type">{ev.type}</span>
                      <span class="ev-name">{ev.itemName || ev.folderPath}</span>
                    </li>
                  {/each}
                </ul>
              </div>
            {/if}
          </aside>

          <!-- Right Main Content: Upload Zone + Batch Bar + File Table -->
          <div class="vault-main">
            {#if !viewTrash}
              <div
                class="upload-dropzone"
                class:dragging={dragActive}
                role="region"
                aria-label="拖拽上传文档区域"
                ondragover={(e) => {
                  e.preventDefault();
                  dragActive = true;
                }}
                ondragleave={() => (dragActive = false)}
                ondrop={handleDrop}
              >
                <input
                  bind:this={fileInputEl}
                  type="file"
                  multiple
                  hidden
                  onchange={handleFileInputChange}
                />
                {#if uploadProgress}
                  <div class="upload-progress-wrap">
                    <div class="up-row">
                      <strong>
                        {#if uploadProgress.phase === 'hashing'}
                          正在校验指纹：{uploadFileName}
                        {:else if uploadProgress.phase === 'instant_dedup'}
                          ⚡ 秒传完成：{uploadFileName}
                        {:else}
                          分片上传 ({uploadProgress.chunkIndex}/{uploadProgress.totalChunks})：{uploadFileName}
                        {/if}
                      </strong>
                      <span class="mono">{uploadProgress.percent}%</span>
                    </div>
                    <div class="quota-bar-track">
                      <div class="quota-bar-fill" style={`width:${uploadProgress.percent}%`}></div>
                    </div>
                    <div class="up-foot">
                      <span class="mono">
                        {formatVaultBytes(uploadProgress.uploadedBytes)} / {formatVaultBytes(uploadProgress.totalBytes)}
                      </span>
                      <button
                        type="button"
                        class="btn btn-danger btn-sm"
                        onclick={() => uploadAbortCtrl?.abort()}
                      >
                        取消上传
                      </button>
                    </div>
                  </div>
                {:else}
                  <div class="drop-idle">
                    <Icon name="upload" size={18} />
                    <span>拖拽全格式文件到此上传至 <code>{currentFolder}</code>（文档/设计/CAD/RAW/音视频/压缩包 · 单文件最高 500 MB · 秒传）</span>
                    <button
                      type="button"
                      class="btn btn-primary btn-sm"
                      onclick={() => fileInputEl?.click()}
                    >
                      选择文件上传
                    </button>
                  </div>
                {/if}
              </div>
            {/if}

            <!-- Toolbar / Batch Actions -->
            <div class="list-toolbar">
              <label class="select-all-label">
                <input
                  type="checkbox"
                  checked={displayedItems.length > 0 && selectedIds.length === displayedItems.length}
                  onchange={toggleSelectAll}
                />
                <span>
                  {#if searchResults !== null}
                    搜索结果（{searchResults.length} 项）
                  {:else if viewTrash}
                    回收站文档（{items.length} 项）
                  {:else}
                    {currentFolder}（{items.length} 项）
                  {/if}
                </span>
              </label>

              <div class="batch-actions">
                {#if !viewTrash && selectedIds.length === 0}
                  <button
                    type="button"
                    class="btn btn-soft btn-sm"
                    onclick={() => openCollectionShareModal(currentFolder)}
                    aria-label="分享当前文件夹合集链接"
                  >
                    <Icon name="globe" size={12} />
                    <span>分享目录合集</span>
                  </button>
                {/if}
                {#if selectedIds.length > 0}
                  <span class="batch-count">已选 {selectedIds.length} 项</span>
                  {#if !viewTrash}
                    <button
                      type="button"
                      class="btn btn-soft btn-sm"
                      onclick={() => openCollectionShareModal(currentFolder, selectedIds)}
                      aria-label="生成选中文件合集分享链接"
                    >
                      <Icon name="globe" size={12} />
                      <span>分享选中合集</span>
                    </button>
                    <button
                      type="button"
                      class="btn btn-secondary btn-sm"
                      onclick={() => openMoveModal(selectedIds)}
                    >
                      <Icon name="folder" size={12} />
                      <span>批量移动</span>
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn btn-primary btn-sm"
                    onclick={() => void handleBatchZip()}
                  >
                    <Icon name="download" size={12} />
                    <span>批量打包 ZIP</span>
                  </button>
                {/if}
              </div>
            </div>

            <!-- File List -->
            {#if displayedItems.length === 0}
              <div class="list-empty">
                <Icon name="file-text" size={26} />
                <p>
                  {#if searchResults !== null}
                    未找到与「{searchQuery}」匹配的云端文档。
                  {:else if viewTrash}
                    回收站为空。
                  {:else}
                    当前目录暂无文档，可拖拽上传或从扫描工作台一键同步。
                  {/if}
                </p>
              </div>
            {:else}
              <ul class="item-list">
                {#each displayedItems as item (item.id)}
                  {@const hit = 'matchSnippet' in item ? (item as VaultV17SearchHit) : null}
                  <li class="item-row" class:selected={selectedSet.has(item.id)}>
                    <input
                      type="checkbox"
                      aria-label={`选择 ${item.name}`}
                      checked={selectedSet.has(item.id)}
                      onchange={() => toggleSelect(item.id)}
                    />
                    <div class="item-info">
                      <div class="item-name-line">
                        <strong class="item-name">{item.name}</strong>
                        {#if item.versionCount > 0}
                          <span class="mini-pill">v+{item.versionCount}</span>
                        {/if}
                        {#if item.sourceDevice}
                          <span class="mini-pill device">{item.sourceDevice}</span>
                        {/if}
                      </div>
                      <div class="item-meta-line mono">
                        <span>{item.folderPath}</span>
                        <span>·</span>
                        <span>{formatVaultBytes(item.sizeBytes)}</span>
                        <span>·</span>
                        <span>{formatTime(item.updatedAt)}</span>
                      </div>
                      {#if item.tags.length > 0}
                        <div class="tag-row">
                          {#each item.tags as tag (tag)}
                            <span class="tag-chip">#{tag}</span>
                          {/each}
                        </div>
                      {/if}
                      {#if hit && hit.matchSnippet}
                        <p class="snippet-line">
                          {#each splitHighlightSegments(hit.matchSnippet, searchQuery) as seg, sIdx (sIdx)}
                            {#if seg.highlighted}
                              <mark>{seg.text}</mark>
                            {:else}
                              {seg.text}
                            {/if}
                          {/each}
                        </p>
                      {/if}
                    </div>
                    <div class="item-actions">
                      {#if !viewTrash}
                        <button
                          type="button"
                          class="btn btn-secondary btn-sm"
                          onclick={() => void handleDownloadOrOpen(item)}
                          title="打开或下载"
                        >
                          <Icon name="eye" size={12} />
                          <span>打开</span>
                        </button>
                        <button
                          type="button"
                          class="btn-icon"
                          onclick={() => openRenameModal(item)}
                          aria-label={`重命名 ${item.name}`}
                          title="重命名"
                        >
                          <Icon name="edit" size={13} />
                        </button>
                        <button
                          type="button"
                          class="btn-icon"
                          onclick={() => openMoveModal([item.id])}
                          aria-label={`移动 ${item.name}`}
                          title="移动文件夹"
                        >
                          <Icon name="folder" size={13} />
                        </button>
                        <button
                          type="button"
                          class="btn-icon"
                          onclick={() => void openVersionsModal(item)}
                          aria-label={`查看 ${item.name} 历史版本`}
                          title="历史版本与回滚"
                        >
                          <Icon name="history" size={13} />
                        </button>
                        <button
                          type="button"
                          class="btn-icon"
                          onclick={() => openMetaModal(item)}
                          aria-label={`编辑 ${item.name} 检索正文与标签`}
                          title="编辑标签与全文索引"
                        >
                          <Icon name="file-text" size={13} />
                        </button>
                        <button
                          type="button"
                          class="btn-icon"
                          onclick={() => openShareModal(item)}
                          aria-label={`分享 ${item.name}`}
                          title="一键生成公开分享链接"
                        >
                          <Icon name="globe" size={13} />
                        </button>
                        <button
                          type="button"
                          class="btn-icon danger"
                          onclick={() => void handleTrashAction(item, 'trash')}
                          aria-label={`移入回收站 ${item.name}`}
                          title="移入回收站"
                        >
                          <Icon name="trash" size={13} />
                        </button>
                      {:else}
                        <button
                          type="button"
                          class="btn btn-secondary btn-sm"
                          onclick={() => void handleTrashAction(item, 'restore')}
                        >
                          还原
                        </button>
                        <button
                          type="button"
                          class="btn btn-danger btn-sm"
                          onclick={() => void handleTrashAction(item, 'purge')}
                        >
                          彻底删除
                        </button>
                      {/if}
                    </div>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: Rename -->
      {#if renameTarget}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) renameTarget = null; }}>
          <div class="sub-modal-card" role="dialog" aria-modal="true" aria-label="重命名文档">
            <h3>重命名文档</h3>
            <input type="text" class="modal-input" bind:value={renameDraft} />
            <div class="sub-modal-foot">
              <button type="button" class="btn btn-secondary btn-sm" onclick={() => (renameTarget = null)}>取消</button>
              <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitRename()}>保存名称</button>
            </div>
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: Move Folder -->
      {#if showMoveModal}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) showMoveModal = false; }}>
          <div class="sub-modal-card" role="dialog" aria-modal="true" aria-label="移动到目标文件夹">
            <h3>移动 {moveTargetIds.length} 份文档至</h3>
            <select class="modal-input" bind:value={moveTargetFolder}>
              {#each allFolders as fp (fp)}
                <option value={fp}>{fp === '/' ? '/（根目录）' : fp}</option>
              {/each}
            </select>
            <div class="sub-modal-foot">
              <button type="button" class="btn btn-secondary btn-sm" onclick={() => (showMoveModal = false)}>取消</button>
              <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitMove()}>确认移动</button>
            </div>
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: 5-Version History & Rollback -->
      {#if versionsTarget}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) versionsTarget = null; }}>
          <div class="sub-modal-card wide" role="dialog" aria-modal="true" aria-label="历史版本与一键回滚">
            <h3>历史版本 · {versionsTarget.name}</h3>
            <p class="modal-hint">每次覆盖上传自动保留最近 5 个历史修订版，可随时一键无损回滚。</p>
            {#if loadingVersions}
              <p class="modal-hint">正在读取历史版本…</p>
            {:else if versionsList.length === 0}
              <p class="modal-hint">当前文档尚无历史修订版本（覆盖同名文档时会自动生成快照）。</p>
            {:else}
              <ul class="ver-list">
                {#each versionsList as ver, idx (ver.versionId)}
                  <li class="ver-row">
                    <div>
                      <strong>历史版本 #{versionsList.length - idx}</strong>
                      <div class="mono ver-meta">
                        {formatTime(ver.createdAt)} · {formatVaultBytes(ver.sizeBytes)} · {ver.sha256.slice(0, 12)}
                      </div>
                    </div>
                    <button
                      type="button"
                      class="btn btn-soft btn-sm"
                      onclick={() => void handleRestoreVersion(ver)}
                    >
                      一键回滚到此版
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
            <div class="sub-modal-foot">
              <button type="button" class="btn btn-secondary btn-sm" onclick={() => (versionsTarget = null)}>关闭</button>
            </div>
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: 1-Click Cloud Share Link -->
      {#if shareTarget}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) shareTarget = null; }}>
          <div class="sub-modal-card wide" role="dialog" aria-modal="true" aria-label="一键生成公开分享链接">
            <h3>公开分享 · {shareTarget.name}</h3>
            <p class="modal-hint">直接基于云端原文件生成分享页，无需重新上传流量。</p>
            {#if !shareResult}
              <div class="field-stack">
                <label class="field-label">
                  <span>访问密码（留空为公开访问）</span>
                  <input type="text" class="modal-input" placeholder="选填，如 6 位提取码" bind:value={sharePassword} />
                </label>
                <div class="two-col">
                  <label class="field-label">
                    <span>有效时长（小时，1–720）</span>
                    <input type="number" min="1" max="720" class="modal-input" bind:value={shareExpiresHours} />
                  </label>
                  <label class="field-label">
                    <span>最大访问次数（0 为不限）</span>
                    <input type="number" min="0" max="100000" class="modal-input" bind:value={shareMaxViews} />
                  </label>
                </div>
              </div>
              <div class="sub-modal-foot">
                <button type="button" class="btn btn-secondary btn-sm" onclick={() => (shareTarget = null)}>取消</button>
                <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitShare()}>立即生成分享链接</button>
              </div>
            {:else}
              <div class="share-done-box">
                <div class="mono share-url-box selectable">{shareResult.shareUrl}</div>
                <div class="modal-hint">
                  有效期至 {formatTime(shareResult.expiresAt)}
                  {shareResult.hasPassword ? ' · 已启用密码保护' : ''}
                  {shareResult.maxViews > 0 ? ` · 限访问 ${shareResult.maxViews} 次` : ''}
                </div>
              </div>
              <div class="sub-modal-foot">
                <button type="button" class="btn btn-secondary btn-sm" onclick={() => (shareTarget = null)}>关闭</button>
                <button type="button" class="btn btn-primary btn-sm" onclick={() => void copyShareUrl()}>
                  <Icon name="copy" size={13} />
                  <span>复制链接</span>
                </button>
              </div>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: Folder / Multi-File Collection Share -->
      {#if showColShareModal}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) showColShareModal = false; }}>
          <div class="sub-modal-card wide" role="dialog" aria-modal="true" aria-label="文件夹与多文件合集分享">
            <h3>
              {colShareItemIds.length > 0
                ? `多文件合集分享（${colShareItemIds.length} 份）`
                : `文件夹合集分享 · ${colShareFolder}`}
            </h3>
            <p class="modal-hint">访客无需安装客户端，打开链接即可在浏览器免下载在线预览办公文档、图纸、音视频，并可一键打包下载全部 ZIP。</p>
            {#if !colShareResult}
              <div class="field-stack">
                <label class="field-label">
                  <span>合集标题</span>
                  <input type="text" class="modal-input" bind:value={colShareTitle} placeholder="输入分享合集标题" />
                </label>
                <div class="two-col">
                  <label class="field-label">
                    <span>提取码（留空为公开免密）</span>
                    <input type="text" class="modal-input" bind:value={colSharePassword} placeholder="选填，例如 4–8 位提取码" />
                  </label>
                  <label class="field-label">
                    <span>有效时长（小时，1–720）</span>
                    <input type="number" min="1" max="720" class="modal-input" bind:value={colShareExpiresHours} />
                  </label>
                </div>
              </div>
              <div class="sub-modal-foot">
                <button type="button" class="btn btn-secondary btn-sm" onclick={() => (showColShareModal = false)}>取消</button>
                <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitCollectionShare()}>生成合集分享链接</button>
              </div>
            {:else}
              <div class="share-done-box">
                <div class="mono share-url-box selectable">{colShareResult.shareUrl}</div>
                <div class="modal-hint">
                  共 {colShareResult.itemCount} 份文档 · 有效期至 {formatTime(colShareResult.expiresAt)}
                  {colShareResult.hasPassword ? ' · 已启用提取码保护' : ' · 公开免密'}
                </div>
              </div>
              <div class="sub-modal-foot">
                <button type="button" class="btn btn-secondary btn-sm" onclick={() => void openExternalUrl(colShareResult!.shareUrl)}>浏览器打开</button>
                {#if colSharePassword.trim()}
                  <button type="button" class="btn btn-soft btn-sm" onclick={() => void copyCollectionShareLink(colShareResult!, true)}>复制链接与提取码</button>
                {/if}
                <button type="button" class="btn btn-primary btn-sm" onclick={() => void copyCollectionShareLink(colShareResult!, false)}>
                  <Icon name="copy" size={13} />
                  <span>复制链接</span>
                </button>
              </div>
            {/if}

            {#if loadingColShares || colShareList.length > 0}
              <div class="col-manage-section">
                <div class="side-head">
                  <strong>已创建的有效合集分享（{colShareList.length}）</strong>
                </div>
                {#if loadingColShares}
                  <p class="modal-hint">正在加载合集分享记录…</p>
                {:else}
                  <ul class="ver-list">
                    {#each colShareList as col (col.shareId)}
                      <li class="ver-row">
                        <div>
                          <strong>{col.title}</strong>
                          <div class="mono ver-meta">
                            {col.folderPath} · {col.itemCount} 份 · 到期 {formatTime(col.expiresAt)}
                            {col.hasPassword ? ' · 需提取码' : ''}
                          </div>
                        </div>
                        <div style="display:flex;gap:6px;">
                          <button type="button" class="btn btn-soft btn-sm" onclick={() => void copyCollectionShareLink(col, false)}>复制</button>
                          <button type="button" class="btn btn-danger btn-sm" onclick={() => void revokeCollectionShare(col.shareId)}>撤销</button>
                        </div>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Sub-Modal: OCR Full-Text & Tags Editor -->
      {#if metaTarget}
        <div class="sub-modal-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) metaTarget = null; }}>
          <div class="sub-modal-card wide" role="dialog" aria-modal="true" aria-label="编辑标签与全文检索正文">
            <h3>标签与全文索引 · {metaTarget.name}</h3>
            <div class="field-stack">
              <label class="field-label">
                <span>自定义标签（逗号分隔）</span>
                <input type="text" class="modal-input" placeholder="如：财务, 2026合同, 重要" bind:value={metaTagsDraft} />
              </label>
              <label class="field-label">
                <span>识字全文检索正文（最多 64 KB）</span>
                <textarea rows="5" class="modal-textarea" bind:value={metaOcrDraft}></textarea>
              </label>
            </div>
            <div class="sub-modal-foot">
              <button type="button" class="btn btn-secondary btn-sm" onclick={() => (metaTarget = null)}>取消</button>
              <button type="button" class="btn btn-primary btn-sm" onclick={() => void submitMeta()}>保存索引</button>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .vault-drawer-backdrop {
    position: fixed;
    inset: 0;
    z-index: 1200;
    background: var(--bg-modal-scrim);
    display: flex;
    justify-content: flex-end;
  }

  .vault-drawer-sheet {
    position: relative;
    width: min(920px, 94vw);
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
    border-left: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .vault-drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .head-title h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
  }

  .head-sub {
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .head-icon {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .vault-empty-auth {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 32px;
    text-align: center;
    color: var(--text-secondary);
  }

  .vault-top-strip {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 18px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .quota-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .quota-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 12px;
  }

  .quota-badge {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .quota-badge.pro {
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
  }

  .quota-meta {
    margin-left: auto;
    color: var(--text-muted);
  }

  .quota-bar-track {
    height: 6px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    overflow: hidden;
  }

  .quota-bar-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--brand-primary);
    transition: width 180ms ease;
  }

  .search-form {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px 4px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .search-input {
    flex: 1;
    border: none;
    background: transparent;
    outline: none;
    min-width: 140px;
    height: 28px;
  }

  .scope-check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .vault-alert {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 18px 0;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 600;
  }

  .vault-alert.is-err {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .vault-alert.is-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .vault-alert.is-info {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .vault-body-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 210px 1fr;
  }

  .vault-sidebar {
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border-subtle);
    padding: 12px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .mkdir-form {
    display: flex;
    gap: 6px;
  }

  .mini-input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .folder-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .folder-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .folder-row .folder-btn {
    flex: 1;
    min-width: 0;
  }

  .folder-share-btn {
    opacity: 0.65;
    flex-shrink: 0;
  }

  .folder-row:hover .folder-share-btn {
    opacity: 1;
  }

  .col-manage-section {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .folder-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 9px;
    border-radius: 8px;
    font-size: 12px;
    text-align: left;
    color: var(--text-secondary);
  }

  .folder-btn:hover {
    background: var(--bg-card);
    color: var(--text-primary);
  }

  .folder-btn.active {
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 700;
  }

  .folder-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .side-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: 4px 0;
  }

  .side-events {
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .event-mini-list {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .event-mini-list li {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .ev-type {
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 10px;
  }

  .ev-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .vault-main {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 12px 16px;
    gap: 10px;
    overflow-y: auto;
  }

  .upload-dropzone {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    border: 1.5px dashed var(--border-strong);
    background: var(--bg-card);
  }

  .upload-dropzone.dragging {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .drop-idle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .upload-progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .up-row,
  .up-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }

  .list-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 12px;
  }

  .select-all-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }

  .batch-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .batch-count {
    font-weight: 700;
    color: var(--brand-text);
  }

  .list-empty {
    flex: 1;
    min-height: 180px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-muted);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 24px;
    text-align: center;
  }

  .item-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .item-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .item-row.selected {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .item-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .item-name-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .item-name {
    font-size: 13px;
    word-break: break-all;
  }

  .mini-pill {
    padding: 1px 6px;
    border-radius: 999px;
    font-size: 10.5px;
    font-weight: 600;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .mini-pill.device {
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
  }

  .item-meta-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    font-size: 11px;
    color: var(--text-muted);
  }

  .tag-row {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .tag-chip {
    padding: 1px 6px;
    border-radius: 5px;
    font-size: 10.5px;
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
  }

  .snippet-line {
    margin: 3px 0 0;
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .snippet-line mark {
    background: var(--status-warning-bg);
    color: var(--text-primary);
    padding: 0 2px;
    border-radius: 3px;
  }

  .item-actions {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .item-actions .danger:hover {
    color: var(--status-danger);
    background: var(--status-danger-bg);
  }

  .sub-modal-scrim {
    position: absolute;
    inset: 0;
    z-index: 40;
    background: var(--bg-modal-scrim);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .sub-modal-card {
    width: min(400px, 92%);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: 18px;
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sub-modal-card.wide {
    width: min(500px, 94%);
  }

  .sub-modal-card h3 {
    margin: 0;
    font-size: 15px;
  }

  .modal-hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .modal-input,
  .modal-textarea {
    width: 100%;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
  }

  .field-stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .field-label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    font-weight: 600;
  }

  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .ver-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 260px;
    overflow-y: auto;
  }

  .ver-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .ver-meta {
    font-size: 11px;
    color: var(--text-muted);
  }

  .share-done-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .share-url-box {
    padding: 10px;
    border-radius: 8px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    word-break: break-all;
    font-size: 12px;
  }

  .sub-modal-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  @media (max-width: 720px) {
    .vault-body-grid {
      grid-template-columns: 1fr;
    }
    .vault-sidebar {
      border-right: none;
      border-bottom: 1px solid var(--border-subtle);
      max-height: 180px;
    }
  }
</style>
