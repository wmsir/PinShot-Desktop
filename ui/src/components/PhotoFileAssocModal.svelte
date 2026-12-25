<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { isTauriRuntime } from '../lib/api';
  import { modalFocus } from '../lib/uiUtils';

  export interface FileAssociationStatusDto {
    registeredExtensions: string[];
    contextMenuInstalled: boolean;
    supportedExtensions: string[];
    platformHint: string;
  }

  interface Props {
    onClose: () => void;
    onNotify: (msg: string) => void;
    loadStatus?: () => Promise<FileAssociationStatusDto>;
    onRegister?: (
      extensions: string[],
      registerContextMenu: boolean
    ) => Promise<FileAssociationStatusDto>;
    onUnregister?: () => Promise<FileAssociationStatusDto>;
    onOpenSystemSettings?: () => Promise<void>;
  }

  let {
    onClose,
    onNotify,
    loadStatus,
    onRegister,
    onUnregister,
    onOpenSystemSettings,
  }: Props = $props();

  interface FormatChipGroup {
    id: string;
    label: string;
    exts: string[];
    common: boolean;
  }

  const FORMAT_GROUPS: readonly FormatChipGroup[] = [
    { id: 'jpg', label: 'JPG', exts: ['jpg', 'jpeg'], common: true },
    { id: 'png', label: 'PNG', exts: ['png'], common: true },
    { id: 'webp', label: 'WebP', exts: ['webp'], common: true },
    { id: 'gif', label: 'GIF', exts: ['gif'], common: true },
    { id: 'bmp', label: 'BMP', exts: ['bmp'], common: true },
    { id: 'tiff', label: 'TIFF', exts: ['tif', 'tiff'], common: true },
    { id: 'heic', label: 'HEIC', exts: ['heic', 'heif'], common: true },
    { id: 'avif', label: 'AVIF', exts: ['avif'], common: true },
    { id: 'raw', label: 'RAW', exts: ['dng', 'cr2', 'cr3', 'nef', 'arw'], common: false },
    { id: 'psd', label: 'PSD', exts: ['psd'], common: false },
    { id: 'svg', label: 'SVG', exts: ['svg'], common: false },
    { id: 'ico', label: 'ICO', exts: ['ico'], common: false },
    { id: 'dxf', label: 'DXF', exts: ['dxf'], common: false },
  ];

  let status = $state<FileAssociationStatusDto | null>(null);
  let selectedGroupIds = $state<string[]>(
    FORMAT_GROUPS.filter((g) => g.common).map((g) => g.id)
  );
  let registerContextMenu = $state(true);
  let loading = $state(true);
  let busy = $state(false);
  let errorMsg = $state('');

  const selectedExtensions = $derived.by(() => {
    const out: string[] = [];
    for (const grp of FORMAT_GROUPS) {
      if (selectedGroupIds.includes(grp.id)) {
        for (const ext of grp.exts) {
          if (!out.includes(ext)) out.push(ext);
        }
      }
    }
    return out;
  });

  const registeredCount = $derived(status?.registeredExtensions.length ?? 0);

  function syncSelectionFromStatus(st: FileAssociationStatusDto): void {
    status = st;
    if (st.registeredExtensions.length > 0) {
      const regSet = new Set(st.registeredExtensions.map((e) => e.toLowerCase()));
      selectedGroupIds = FORMAT_GROUPS.filter((g) => g.exts.some((e) => regSet.has(e))).map(
        (g) => g.id
      );
      registerContextMenu = st.contextMenuInstalled;
    }
  }

  async function fetchCurrentStatus(): Promise<void> {
    loading = true;
    errorMsg = '';
    try {
      let res: FileAssociationStatusDto;
      if (loadStatus) {
        res = await loadStatus();
      } else if (isTauriRuntime()) {
        res = await invoke<FileAssociationStatusDto>('get_photo_file_association_status');
      } else {
        res = {
          registeredExtensions: [],
          contextMenuInstalled: false,
          supportedExtensions: FORMAT_GROUPS.flatMap((g) => g.exts),
          platformHint: '勾选常用图片格式后点击「设为默认看图软件」，即可快捷关联系统看图入口。',
        };
      }
      syncSelectionFromStatus(res);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void fetchCurrentStatus();
  });

  function toggleGroup(id: string): void {
    if (selectedGroupIds.includes(id)) {
      selectedGroupIds = selectedGroupIds.filter((g) => g !== id);
    } else {
      selectedGroupIds = [...selectedGroupIds, id];
    }
  }

  function selectCommon(): void {
    selectedGroupIds = FORMAT_GROUPS.filter((g) => g.common).map((g) => g.id);
  }

  function selectAll(): void {
    selectedGroupIds = FORMAT_GROUPS.map((g) => g.id);
  }

  function clearSelection(): void {
    selectedGroupIds = [];
  }

  async function handleApplyAssociations(): Promise<void> {
    if (selectedExtensions.length === 0) {
      errorMsg = '请至少勾选 1 种图片格式';
      return;
    }
    busy = true;
    errorMsg = '';
    try {
      let res: FileAssociationStatusDto;
      if (onRegister) {
        res = await onRegister(selectedExtensions, registerContextMenu);
      } else if (isTauriRuntime()) {
        res = await invoke<FileAssociationStatusDto>('register_photo_file_associations', {
          extensions: selectedExtensions,
          registerContextMenu,
        });
      } else {
        res = {
          registeredExtensions: [...selectedExtensions],
          contextMenuInstalled: registerContextMenu,
          supportedExtensions: FORMAT_GROUPS.flatMap((g) => g.exts),
          platformHint: '已登记默认看图格式偏好。',
        };
      }
      syncSelectionFromStatus(res);
      onNotify(`已成功关联 ${res.registeredExtensions.length} 项图片格式为默认看图候选`);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  async function handleUnregister(): Promise<void> {
    busy = true;
    errorMsg = '';
    try {
      let res: FileAssociationStatusDto;
      if (onUnregister) {
        res = await onUnregister();
      } else if (isTauriRuntime()) {
        res = await invoke<FileAssociationStatusDto>('unregister_photo_file_associations');
      } else {
        res = {
          registeredExtensions: [],
          contextMenuInstalled: false,
          supportedExtensions: FORMAT_GROUPS.flatMap((g) => g.exts),
          platformHint: '已取消所有图片格式关联。',
        };
      }
      status = res;
      registerContextMenu = false;
      onNotify('已取消瞬贴默认看图软件关联');
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  async function handleOpenOsSettings(): Promise<void> {
    errorMsg = '';
    try {
      if (onOpenSystemSettings) {
        await onOpenSystemSettings();
      } else if (isTauriRuntime()) {
        await invoke<void>('open_os_default_apps_settings');
      }
      onNotify('已为您打开系统默认应用设置');
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    }
  }
</script>

<div
  class="fa-backdrop studio-modal-scrim"
  role="dialog"
  aria-modal="true"
  aria-label="默认看图软件与右键菜单关联"
  tabindex="-1"
  use:modalFocus
  onclick={(e) => {
    if (e.target === e.currentTarget && !busy) onClose();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && !busy) onClose();
  }}
>
  <div class="fa-modal studio-modal-card">
    <header class="fa-head">
      <div class="fa-head-title">
        <Icon name="image" size={18} />
        <div>
          <h2>设为默认看图软件</h2>
          <p>一键接管本地照片与专业图纸格式，双击即可极速预览</p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        disabled={busy}
        aria-label="关闭默认看图设置弹窗"
        onclick={onClose}
      >
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="fa-body">
      <div class="fa-status-card">
        <div class="fa-status-row">
          <span class="fa-status-label">当前关联状态</span>
          {#if loading}
            <span class="fa-pill">正在检测…</span>
          {:else if registeredCount > 0}
            <span class="fa-pill fa-pill-ok">
              <Icon name="check" size={12} />
              已关联 {registeredCount} 项格式
            </span>
          {:else}
            <span class="fa-pill">尚未关联</span>
          {/if}
        </div>
        {#if status?.platformHint}
          <p class="fa-hint">{status.platformHint}</p>
        {/if}
      </div>

      <section class="fa-section">
        <div class="fa-sec-head">
          <strong>选择要关联的图片与图纸格式 ({selectedGroupIds.length}/{FORMAT_GROUPS.length})</strong>
          <div class="fa-quick-acts">
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={busy}
              aria-label="勾选常用照片格式"
              onclick={selectCommon}
            >
              常用格式
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={busy}
              aria-label="全选所有支持的图片与图纸格式"
              onclick={selectAll}
            >
              全选
            </button>
            <button
              type="button"
              class="btn btn-sm btn-ghost"
              disabled={busy}
              aria-label="清空已勾选格式"
              onclick={clearSelection}
            >
              清空
            </button>
          </div>
        </div>

        <div class="fa-chips">
          {#each FORMAT_GROUPS as grp (grp.id)}
            {@const checked = selectedGroupIds.includes(grp.id)}
            <button
              type="button"
              class="fa-chip mono"
              class:active={checked}
              disabled={busy}
              aria-pressed={checked}
              aria-label={`选择 ${grp.label} 格式关联`}
              onclick={() => toggleGroup(grp.id)}
            >
              {#if checked}
                <Icon name="check" size={12} />
              {/if}
              {grp.label}
            </button>
          {/each}
        </div>
      </section>

      <label class="fa-check-row">
        <input
          type="checkbox"
          bind:checked={registerContextMenu}
          disabled={busy}
          aria-label="在系统文件右键菜单中添加用瞬贴极速看图打开入口"
        />
        <div>
          <strong>添加系统右键菜单快捷入口</strong>
          <span>在任意图片上右键即可选择「用瞬贴极速看图打开」</span>
        </div>
      </label>

      {#if errorMsg}
        <div class="fa-error">{errorMsg}</div>
      {/if}
    </div>

    <footer class="fa-foot">
      <div class="fa-foot-left">
        <button
          type="button"
          class="btn btn-sm btn-danger"
          disabled={busy || (registeredCount === 0 && !status?.contextMenuInstalled)}
          aria-label="取消全部默认看图格式关联"
          onclick={handleUnregister}
        >
          取消关联
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={busy}
          aria-label="打开操作系统默认应用设置页面"
          onclick={handleOpenOsSettings}
        >
          <Icon name="external-link" size={13} />
          打开系统默认应用设置
        </button>
      </div>

      <div class="fa-foot-right">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy}
          aria-label="关闭窗口"
          onclick={onClose}
        >
          关闭
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || selectedExtensions.length === 0}
          aria-label="应用所选格式并设为默认看图软件"
          onclick={handleApplyAssociations}
        >
          {#if busy}
            <Icon name="loader" size={14} />
            正在应用…
          {:else}
            <Icon name="check" size={14} />
            设为默认看图软件
          {/if}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .fa-backdrop {
    z-index: 130;
  }

  .fa-modal {
    width: min(580px, 100%);
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .fa-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .fa-head-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .fa-head-title h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }

  .fa-head-title p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .fa-body {
    padding: 16px 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .fa-status-card {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .fa-status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .fa-status-label {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .fa-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: var(--bg-card);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  .fa-pill-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
  }

  .fa-hint {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-secondary);
  }

  .fa-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .fa-sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .fa-quick-acts {
    display: inline-flex;
    gap: 5px;
  }

  .fa-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }

  .fa-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 6px 11px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .fa-chip:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .fa-chip.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .fa-check-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    cursor: pointer;
  }

  .fa-check-row input {
    margin-top: 3px;
  }

  .fa-check-row div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .fa-check-row strong {
    font-size: 12.5px;
    font-weight: 600;
  }

  .fa-check-row span {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .fa-error {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
  }

  .fa-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 12px 18px;
    border-top: 1px solid var(--border-subtle);
  }

  .fa-foot-left,
  .fa-foot-right {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
</style>
