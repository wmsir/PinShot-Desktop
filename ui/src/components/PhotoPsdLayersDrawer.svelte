<script lang="ts">
  import Icon from './Icon.svelte';
  import {
    copyTextToClipboard,
    photoRevealInFolder,
    pickSaveFilePath,
    isTauriRuntime,
  } from '../lib/api';
  import {
    photoExportPsdLayerPng,
    type PsdCompositeResponse,
  } from '../lib/apiPhotoUltimate';
  import {
    collectPsdDescendantIndices,
    isPsdNodeHiddenByCollapsedAncestor,
    photoRenderPsdLayersV17,
    psdColorModeLabel,
    type PsdLayerNodeV17,
  } from '../lib/apiPhotoV17';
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

  let nodes = $state<PsdLayerNodeV17[]>([]);
  let initialVisibility = $state<number[]>([]);
  let activeVisibleSet = $state<number[]>([]);
  let collapsedGroups = $state<Set<number>>(new Set());
  let docWidth = $state(0);
  let docHeight = $state(0);
  let docColorLabel = $state('');
  let loading = $state(false);
  let exportingIdx = $state<number | null>(null);
  let searchQuery = $state('');
  let lastLoadedPath = '';

  const nodeMap = $derived.by(() => {
    const m = new Map<number, PsdLayerNodeV17>();
    for (const n of nodes) m.set(n.index, n);
    return m;
  });

  // Display top-most visual layers first (matching design stack order) with group collapse support
  const displayNodes = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    const reversed = [...nodes].reverse();
    if (q) {
      return reversed.filter(
        (n) =>
          n.name.toLowerCase().includes(q) ||
          (n.textContent && n.textContent.toLowerCase().includes(q)) ||
          n.blendModeLabel.toLowerCase().includes(q)
      );
    }
    return reversed.filter((n) => !isPsdNodeHiddenByCollapsedAncestor(n, nodeMap, collapsedGroups));
  });

  async function loadInitialPsdLayers(targetPath: string): Promise<void> {
    if (!targetPath || !isTauriRuntime()) return;
    loading = true;
    try {
      const res = await photoRenderPsdLayersV17(targetPath, null, 2560);
      nodes = res.nodes;
      docWidth = res.docWidth;
      docHeight = res.docHeight;
      docColorLabel = psdColorModeLabel(res.colorMode, res.depth);
      const vis = res.layers.filter((l) => l.visible).map((l) => l.index);
      initialVisibility = vis;
      activeVisibleSet = vis;
      const initCollapsed = new Set<number>();
      for (const n of res.nodes) {
        if (n.kind === 'group' && !n.expandedDefault) {
          initCollapsed.add(n.index);
        }
      }
      collapsedGroups = initCollapsed;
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
      const res = await photoRenderPsdLayersV17(filePath, nextIndices, 2560);
      nodes = res.nodes;
      docWidth = res.docWidth;
      docHeight = res.docHeight;
      docColorLabel = psdColorModeLabel(res.colorMode, res.depth);
      onCompositeUpdated({
        frameId: res.frameId,
        pngDataUrl: res.pngDataUrl,
        width: res.width,
        height: res.height,
        docWidth: res.docWidth,
        docHeight: res.docHeight,
        layers: res.layers,
      });
    } catch (err) {
      onNotify(`重绘 PSD 图层失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      loading = false;
    }
  }

  function toggleGroupCollapse(groupIndex: number): void {
    const next = new Set(collapsedGroups);
    if (next.has(groupIndex)) {
      next.delete(groupIndex);
    } else {
      next.add(groupIndex);
    }
    collapsedGroups = next;
  }

  function toggleLayerVisibility(node: PsdLayerNodeV17): void {
    const exists = activeVisibleSet.includes(node.index);
    const affected =
      node.kind === 'group'
        ? [node.index, ...collectPsdDescendantIndices(nodes, node.index)]
        : [node.index];
    const nextSet = new Set(activeVisibleSet);
    if (exists) {
      for (const id of affected) nextSet.delete(id);
    } else {
      for (const id of affected) nextSet.add(id);
      // Also ensure ancestor groups are visible so the layer appears immediately
      let p = node.parentIndex;
      let guard = 0;
      while (p !== null && guard < 32) {
        nextSet.add(p);
        p = nodeMap.get(p)?.parentIndex ?? null;
        guard += 1;
      }
    }
    void applyVisibleLayerIndices([...nextSet].sort((a, b) => a - b));
  }

  function soloLayer(node: PsdLayerNodeV17): void {
    if (activeVisibleSet.length === 1 && activeVisibleSet[0] === node.index) {
      void applyVisibleLayerIndices([...initialVisibility]);
      return;
    }
    const required = new Set<number>([node.index]);
    if (node.kind === 'group') {
      for (const childId of collectPsdDescendantIndices(nodes, node.index)) {
        required.add(childId);
      }
    }
    let p = node.parentIndex;
    let guard = 0;
    while (p !== null && guard < 32) {
      required.add(p);
      p = nodeMap.get(p)?.parentIndex ?? null;
      guard += 1;
    }
    void applyVisibleLayerIndices([...required].sort((a, b) => a - b));
  }

  async function handleCopyLayerText(node: PsdLayerNodeV17): Promise<void> {
    if (!node.textContent) return;
    try {
      await copyTextToClipboard(node.textContent);
      onNotify(`已复制文字图层「${node.name}」正文内容（${node.textContent.length} 字符）`);
    } catch (err) {
      onNotify(`复制图层文字失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }

  async function handleExportSingleLayer(layer: PsdLayerNodeV17): Promise<void> {
    if (!filePath || exportingIdx !== null) return;
    if (layer.width === 0 || layer.height === 0) {
      onNotify(`图层「${layer.name}」为空白或分组层，无可导出的像素内容`);
      return;
    }
    const cleanLayerName =
      layer.name.replace(/[<>:"/\\|?*]+/g, '_').trim() || `layer_${layer.index + 1}`;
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

<aside class="psd-drawer" aria-label="PSD 嵌套图层树、混合模式、文字提取与切图导出抽屉">
  <div class="psd-head">
    <div class="psd-title">
      <Icon name="layers" size={15} />
      <div>
        <h3>PSD 分层控制与切图</h3>
        {#if docWidth > 0}
          <span class="mono">
            {docWidth}×{docHeight} · {docColorLabel} · 共 {nodes.length} 项
          </span>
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
      placeholder="搜索图层名、混合模式或文字内容…"
      aria-label="按名称、混合模式或文字内容过滤 PSD 图层"
    />
    <div class="psd-quick-btns">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={loading || nodes.length === 0}
        aria-label="开启全部 PSD 图层显示"
        onclick={() => void applyVisibleLayerIndices(nodes.map((l) => l.index))}
      >
        全显
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={loading || nodes.length === 0}
        aria-label="隐藏全部 PSD 图层"
        onclick={() => void applyVisibleLayerIndices([])}
      >
        全隐
      </button>
      <button
        type="button"
        class="btn btn-sm btn-soft"
        disabled={loading || nodes.length === 0}
        aria-label="恢复源文件默认可见图层状态"
        onclick={() => void applyVisibleLayerIndices([...initialVisibility])}
      >
        恢复默认
      </button>
    </div>
  </div>

  <div class="psd-list" role="tree" aria-label={`嵌套图层树：${fileName}`}>
    {#if loading && nodes.length === 0}
      <div class="psd-empty">
        <Icon name="loader" size={18} />
        <span>正在解析图层分组、蒙版、混合模式与文字层…</span>
      </div>
    {:else if displayNodes.length === 0}
      <div class="psd-empty">
        <span>未找到可切换的独立像素图层（可能为合并平面稿）</span>
      </div>
    {:else}
      {#each displayNodes as layer (layer.index)}
        {@const isVis = activeVisibleSet.includes(layer.index)}
        {@const isSolo = activeVisibleSet.length === 1 && activeVisibleSet[0] === layer.index}
        {@const isCollapsed = collapsedGroups.has(layer.index)}
        <div
          class="psd-item"
          class:off={!isVis || !layer.effectiveVisible}
          class:is-group={layer.kind === 'group'}
          style:margin-inline-start={`${Math.min(5, layer.depth) * 14}px`}
          role="treeitem"
          aria-selected={isVis}
          aria-expanded={layer.kind === 'group' ? !isCollapsed : undefined}
        >
          <div class="psd-row-main">
            {#if layer.kind === 'group'}
              <button
                type="button"
                class="psd-chevron"
                aria-label={`${isCollapsed ? '展开' : '折叠'}图层组 ${layer.name}`}
                onclick={() => toggleGroupCollapse(layer.index)}
              >
                <Icon name={isCollapsed ? 'chevron-right' : 'chevron-down'} size={12} />
              </button>
            {/if}

            <button
              type="button"
              class="psd-eye"
              class:active={isVis}
              disabled={loading}
              title={isVis ? '点击隐藏该图层并实时重绘' : '点击显示该图层并实时重绘'}
              aria-label={`${isVis ? '隐藏' : '显示'}图层 ${layer.name}`}
              onclick={() => toggleLayerVisibility(layer)}
            >
              <Icon name={isVis ? 'eye' : 'eye-off'} size={13} />
            </button>

            <div class="psd-meta">
              <div class="psd-name-line">
                {#if layer.kind === 'group'}
                  <Icon name="folder" size={12} />
                {:else if layer.kind === 'text'}
                  <span class="psd-kind-badge text">T</span>
                {/if}
                <strong class="psd-name" title={layer.name}>{layer.name}</strong>
              </div>
              <div class="psd-badges">
                <span class="psd-blend-badge" title={`混合模式：${layer.blendModeLabel} (${layer.blendMode})`}>
                  {layer.blendModeLabel}
                </span>
                {#if layer.hasMask}
                  <span class="psd-mask-badge" class:disabled={!layer.maskEnabled}>
                    {layer.maskEnabled ? '蒙版' : '蒙版关'}
                  </span>
                {/if}
                <span class="psd-sub mono">
                  {#if layer.kind === 'group'}
                    {layer.childrenCount} 项 · {Math.round((layer.opacity / 255) * 100)}%
                  {:else}
                    {layer.width}×{layer.height} · {Math.round((layer.effectiveOpacity / 255) * 100)}%
                  {/if}
                </span>
              </div>
            </div>

            <button
              type="button"
              class="psd-act-btn"
              class:solo={isSolo}
              disabled={loading}
              title="单独预览此图层（再次点击恢复默认）"
              aria-label={`单独预览图层 ${layer.name}`}
              onclick={() => soloLayer(layer)}
            >
              独显
            </button>

            {#if layer.kind !== 'group'}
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
            {/if}
          </div>

          {#if layer.textContent}
            <div class="psd-text-strip">
              <span class="psd-text-snippet" title={layer.textContent}>{layer.textContent}</span>
              <button
                type="button"
                class="psd-copy-btn"
                aria-label={`复制文字图层 ${layer.name} 提取的文字内容`}
                onclick={() => void handleCopyLayerText(layer)}
              >
                <Icon name="copy" size={11} />
                复制文字
              </button>
            </div>
          {/if}
        </div>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .psd-drawer {
    width: 348px;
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
    flex-direction: column;
    gap: 5px;
    padding: 6px 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    transition: opacity 120ms ease;
  }

  .psd-item.is-group {
    background: color-mix(in srgb, var(--brand-soft) 45%, var(--bg-surface-subtle));
    border-color: color-mix(in srgb, var(--brand-primary) 26%, var(--border-subtle));
  }

  .psd-item.off {
    opacity: 0.52;
  }

  .psd-row-main {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .psd-chevron {
    width: 20px;
    height: 22px;
    border-radius: 5px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .psd-eye {
    width: 24px;
    height: 24px;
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

  .psd-name-line {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .psd-kind-badge.text {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    border-radius: 4px;
    background: var(--brand-primary);
    color: #fff;
    font-size: 10px;
    font-weight: 800;
    flex-shrink: 0;
  }

  .psd-name {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .psd-badges {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .psd-blend-badge {
    padding: 0 5px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 600;
    background: color-mix(in srgb, var(--brand-primary) 16%, transparent);
    color: var(--brand-text);
  }

  .psd-mask-badge {
    padding: 0 5px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 600;
    background: rgba(16, 185, 129, 0.16);
    color: #10b981;
  }

  .psd-mask-badge.disabled {
    background: rgba(148, 163, 184, 0.18);
    color: var(--text-muted);
  }

  .psd-sub {
    font-size: 10px;
    color: var(--text-muted);
  }

  .psd-act-btn {
    height: 23px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 10.5px;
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

  .psd-text-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 7px;
    border-radius: 6px;
    background: var(--bg-card);
    border: 1px dashed var(--border-subtle);
  }

  .psd-text-snippet {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .psd-copy-btn {
    height: 22px;
    padding: 0 7px;
    border-radius: 5px;
    border: 1px solid color-mix(in srgb, var(--brand-primary) 40%, transparent);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 10.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    cursor: pointer;
    flex-shrink: 0;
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
