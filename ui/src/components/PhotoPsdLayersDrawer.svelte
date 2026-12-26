<script lang="ts">
  import Icon from './Icon.svelte';
  import { photoRevealInFolder, pickSaveFilePath, isTauriRuntime } from '../lib/api';
  import {
    photoExportPsdLayerPng,
    photoRenderPsdLayers,
    type PsdCompositeResponse,
    type PsdLayerItem,
  } from '../lib/apiPhotoUltimate';
  import { formatFileSize } from '../lib/types';

  interface Props {
    filePath: string;
    fileName: string;
    onCompositeUpdated: (composite: PsdCompositeResponse) => void;
    onNotify: (msg: string) => void;
    onClose: () => void;
  }

  let {
    filePath,
    fileName,
    onCompositeUpdated,
    onNotify,
    onClose,
  }: Props = $props();

  let layers = $state<PsdLayerItem[]>([]);
  let initialVisibility = $state<number[]>([]);
  let activeVisibleSet = $state<number[]>([]);
  let docWidth = $state(0);
  let docHeight = $state(0);
  let loading = $state(false);
  let exportingIdx = $state<number | null>(null);
  let searchQuery = $state('');
  let lastLoadedPath = '';

  // Display top-most visual layers first (matching professional design layer stacks)
  const displayLayers = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    const reversed = [...layers].reverse();
    if (!q) return reversed;
    return reversed.filter((l) => l.name.toLowerCase().includes(q));
  });

  async function loadInitialPsdLayers(targetPath: string): Promise<void> {
    if (!targetPath || !isTauriRuntime()) return;
    loading = true;
    try {
      const res = await photoRenderPsdLayers(targetPath, null, 2560);
      layers = res.layers;
      docWidth = res.docWidth;
      docHeight = res.docHeight;
      const vis = res.layers.filter((l) => l.visible).map((l) => l.index);
      initialVisibility = vis;
      activeVisibleSet = vis;
    } catch (err) {
      onNotify(`读取 PSD 图层树失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      loading = false;
    }
  }

  async function applyVisibleLayerIndices(nextIndices: number[]): Promise<void> {
    if (!filePath || loading) return;
    activeVisibleSet = nextIndices;
    loading = true;
    try {
      const res = await photoRenderPsdLayers(filePath, nextIndices, 2560);
      layers = res.layers;
      docWidth = res.docWidth;
      docHeight = res.docHeight;
      onCompositeUpdated(res);
    } catch (err) {
      onNotify(`重绘 PSD 图层失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      loading = false;
    }
  }

  function toggleLayerVisibility(layerIndex: number): void {
    const exists = activeVisibleSet.includes(layerIndex);
    const next = exists
      ? activeVisibleSet.filter((i) => i !== layerIndex)
      : [...activeVisibleSet, layerIndex].sort((a, b) => a - b);
    void applyVisibleLayerIndices(next);
  }

  function soloLayer(layerIndex: number): void {
    if (activeVisibleSet.length === 1 && activeVisibleSet[0] === layerIndex) {
      void applyVisibleLayerIndices([...initialVisibility]);
    } else {
      void applyVisibleLayerIndices([layerIndex]);
    }
  }

  async function handleExportSingleLayer(layer: PsdLayerItem): Promise<void> {
    if (!filePath || exportingIdx !== null) return;
    if (layer.width === 0 || layer.height === 0) {
      onNotify(`图层「${layer.name}」为空白辅助层，无可导出的像素内容`);
      return;
    }
    const cleanLayerName = layer.name.replace(/[<>:"/\\|?*]+/g, '_').trim() || `layer_${layer.index + 1}`;
    const slash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
    const dirPrefix = slash > 0 ? `${filePath.slice(0, slash + 1)}` : '';
    const savePath = await pickSaveFilePath(
      `${dirPrefix}${cleanLayerName}.png`,
      '透明背景 PNG 图层',
      ['png']
    );
    if (!savePath) return;

    exportingIdx = layer.index;
    try {
      const res = await photoExportPsdLayerPng(filePath, layer.index, savePath);
      onNotify(
        `已导出图层「${res.layerName}」(${res.width}×${res.height} · ${formatFileSize(res.bytesWritten)})`
      );
      void photoRevealInFolder(res.savedPath).catch(() => {});
    } catch (err) {
      onNotify(`导出单图层失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      exportingIdx = null;
    }
  }

  $effect(() => {
    const p = filePath;
    if (p && p !== lastLoadedPath) {
      lastLoadedPath = p;
      void loadInitialPsdLayers(p);
    }
  });
</script>

<aside class="psd-drawer" aria-label="PSD 图层显隐重绘与单图层切图导出抽屉">
  <div class="psd-head">
    <div class="psd-title">
      <Icon name="layers" size={15} />
      <div>
        <h3>PSD 分层控制与切图</h3>
        {#if docWidth > 0}
          <span class="mono">{docWidth}×{docHeight} · 共 {layers.length} 层</span>
        {/if}
      </div>
    </div>

    <button
      type="button"
      class="btn btn-sm btn-ghost"
      aria-label="关闭 PSD 图层抽屉"
      onclick={onClose}
    >
      <Icon name="x" size={14} />
    </button>
  </div>

  <div class="psd-toolbar">
    <input
      type="search"
      class="psd-search"
      bind:value={searchQuery}
      placeholder="搜索图层名称…"
      aria-label="按名称过滤 PSD 图层"
    />
    <div class="psd-quick-btns">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={loading || layers.length === 0}
        aria-label="开启全部 PSD 图层显示"
        onclick={() => void applyVisibleLayerIndices(layers.map((l) => l.index))}
      >
        全显
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={loading || layers.length === 0}
        aria-label="隐藏全部 PSD 图层"
        onclick={() => void applyVisibleLayerIndices([])}
      >
        全隐
      </button>
      <button
        type="button"
        class="btn btn-sm btn-soft"
        disabled={loading || layers.length === 0}
        aria-label="恢复源文件默认可见图层状态"
        onclick={() => void applyVisibleLayerIndices([...initialVisibility])}
      >
        恢复默认
      </button>
    </div>
  </div>

  <div class="psd-list" role="list" aria-label={`图层列表：${fileName}`}>
    {#if loading && layers.length === 0}
      <div class="psd-empty">
        <Icon name="loader" size={18} />
        <span>正在解析图层通道与混合参数…</span>
      </div>
    {:else if displayLayers.length === 0}
      <div class="psd-empty">
        <span>未找到可切换的独立像素图层（可能为合并平面稿）</span>
      </div>
    {:else}
      {#each displayLayers as layer (layer.index)}
        {@const isVis = activeVisibleSet.includes(layer.index)}
        {@const isSolo = activeVisibleSet.length === 1 && activeVisibleSet[0] === layer.index}
        <div class="psd-item" class:off={!isVis} role="listitem">
          <button
            type="button"
            class="psd-eye"
            class:active={isVis}
            disabled={loading}
            title={isVis ? '点击隐藏该图层并实时重绘' : '点击显示该图层并实时重绘'}
            aria-label={`${isVis ? '隐藏' : '显示'}图层 ${layer.name}`}
            onclick={() => toggleLayerVisibility(layer.index)}
          >
            <Icon name={isVis ? 'eye' : 'eye-off'} size={13} />
          </button>

          <div class="psd-meta">
            <strong class="psd-name" title={layer.name}>{layer.name}</strong>
            <span class="psd-sub mono">
              #{layer.index + 1} · {layer.width}×{layer.height} · 不透明度 {Math.round((layer.opacity / 255) * 100)}%
            </span>
          </div>

          <button
            type="button"
            class="psd-act-btn"
            class:solo={isSolo}
            disabled={loading}
            title="单独预览此图层（再次点击恢复默认）"
            aria-label={`单独预览图层 ${layer.name}`}
            onclick={() => soloLayer(layer.index)}
          >
            独显
          </button>

          <button
            type="button"
            class="psd-act-btn export"
            disabled={exportingIdx !== null || layer.width === 0 || layer.height === 0}
            title="将该图层单独导出为无损透明 PNG 切图"
            aria-label={`将图层 ${layer.name} 导出为透明 PNG`}
            onclick={() => void handleExportSingleLayer(layer)}
          >
            <Icon name="download" size={12} />
            PNG
          </button>
        </div>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .psd-drawer {
    width: 320px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-card);
    border-inline-start: 1px solid var(--border-subtle);
    color: var(--text-primary);
    overflow: hidden;
  }

  .psd-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .psd-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .psd-title h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
  }

  .psd-title span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .psd-toolbar {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .psd-search {
    height: 30px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .psd-quick-btns {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .psd-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .psd-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    transition: opacity 120ms ease;
  }

  .psd-item.off {
    opacity: 0.55;
  }

  .psd-eye {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .psd-eye.active {
    color: var(--brand-primary);
    border-color: color-mix(in srgb, var(--brand-primary) 35%, transparent);
  }

  .psd-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .psd-name {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .psd-sub {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .psd-act-btn {
    height: 24px;
    padding: 0 7px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .psd-act-btn.solo {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #fff;
  }

  .psd-act-btn.export:hover:not(:disabled) {
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .psd-empty {
    padding: 28px 14px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    text-align: center;
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
