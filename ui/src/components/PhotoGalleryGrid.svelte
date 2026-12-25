<script lang="ts">
  import Icon from './Icon.svelte';
  import { photoThumbUrl } from '../lib/api';
  import {
    formatTimestampLocal,
    sortAndFilterSiblings,
    type ViewerSortField,
  } from '../lib/photoViewer';
  import { formatFileSize, type PhotoSiblingEntry } from '../lib/types';

  interface Props {
    siblings: PhotoSiblingEntry[];
    activePath: string | null;
    folderPath: string | null;
    sortField: ViewerSortField;
    sortAsc: boolean;
    favoritePaths?: string[];
    onSortChange: (field: ViewerSortField, asc: boolean) => void;
    onOpenPhoto: (path: string) => void;
    onOpenBatchWithPaths: (paths: string[]) => void;
    onComparePair: (leftPath: string, rightPath: string) => void;
    onToggleFavorite?: (path: string) => void;
    onOpenDuplicateFinder?: () => void;
    onPrintSelected?: (paths: string[]) => void;
    onCloseGallery: () => void;
  }

  let {
    siblings,
    activePath,
    folderPath,
    sortField,
    sortAsc,
    favoritePaths = [],
    onSortChange,
    onOpenPhoto,
    onOpenBatchWithPaths,
    onComparePair,
    onToggleFavorite,
    onOpenDuplicateFinder,
    onPrintSelected,
    onCloseGallery,
  }: Props = $props();

  let searchQuery = $state('');
  let favoritesOnly = $state(false);
  let selectedPaths = $state<string[]>([]);

  const favoriteSet = $derived(new Set(favoritePaths));
  const visibleList = $derived.by(() => {
    const base = sortAndFilterSiblings(siblings, sortField, sortAsc, searchQuery);
    return favoritesOnly ? base.filter((s) => favoriteSet.has(s.path)) : base;
  });
  const selectedSet = $derived(new Set(selectedPaths));

  function toggleSelect(path: string, e: MouseEvent): void {
    e.stopPropagation();
    if (selectedSet.has(path)) {
      selectedPaths = selectedPaths.filter((p) => p !== path);
    } else {
      selectedPaths = [...selectedPaths, path];
    }
  }

  function handleSelectAllVisible(): void {
    if (selectedPaths.length === visibleList.length && visibleList.length > 0) {
      selectedPaths = [];
    } else {
      selectedPaths = visibleList.map((s) => s.path);
    }
  }
</script>

<div class="pg-shell" aria-label="文件夹图库缩略图网格视图">
  <div class="pg-toolbar">
    <div class="pg-tool-left">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="返回单图极速看图视图"
        onclick={onCloseGallery}
      >
        <Icon name="image" size={13} />
        返回单图
      </button>
      <div class="pg-folder-title">
        <strong>相册图库 ({visibleList.length} / {siblings.length})</strong>
        {#if folderPath}
          <span class="pg-folder-path mono" title={folderPath}>{folderPath}</span>
        {/if}
      </div>
    </div>

    <div class="pg-tool-right">
      <div class="pg-search-wrap">
        <Icon name="search" size={13} />
        <input
          type="search"
          bind:value={searchQuery}
          placeholder="搜索文件名或格式…"
          aria-label="按文件名或格式筛选当前文件夹图片"
        />
      </div>

      <select
        class="pg-select"
        value={sortField}
        aria-label="选择图库排序方式"
        onchange={(e) =>
          onSortChange((e.currentTarget as HTMLSelectElement).value as ViewerSortField, sortAsc)}
      >
        <option value="name">按文件名</option>
        <option value="modified">按修改时间</option>
        <option value="size">按文件大小</option>
        <option value="format">按格式类型</option>
      </select>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title={sortAsc ? '当前升序，点击切降序' : '当前降序，点击切升序'}
        aria-label="切换升序或降序排列"
        onclick={() => onSortChange(sortField, !sortAsc)}
      >
        {sortAsc ? '↑ 升序' : '↓ 降序'}
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="全选或取消全选图库图片"
        onclick={handleSelectAllVisible}
      >
        {selectedPaths.length > 0 && selectedPaths.length === visibleList.length ? '取消全选' : '全选'}
      </button>

      <button
        type="button"
        class="btn btn-sm"
        class:btn-soft={favoritesOnly}
        class:btn-secondary={!favoritesOnly}
        aria-label="仅筛选已收藏照片"
        onclick={() => (favoritesOnly = !favoritesOnly)}
      >
        <Icon name="star" size={12} />
        仅收藏
      </button>

      {#if onOpenDuplicateFinder && folderPath}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="扫描当前目录相似与重复图片"
          onclick={onOpenDuplicateFinder}
        >
          <Icon name="search" size={12} />
          相似去重
        </button>
      {/if}

      {#if onPrintSelected && selectedPaths.length >= 1}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="将选中图片进行一页多张排版打印"
          onclick={() => onPrintSelected(selectedPaths)}
        >
          <Icon name="file-text" size={12} />
          拼版打印 ({selectedPaths.length})
        </button>
      {/if}

      {#if selectedPaths.length === 2}
        <button
          type="button"
          class="btn btn-sm btn-soft"
          aria-label="将选中的两张图片送入双图对比"
          onclick={() => onComparePair(selectedPaths[0], selectedPaths[1])}
        >
          <Icon name="compare" size={13} />
          双图对比
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sm btn-primary"
        disabled={visibleList.length === 0}
        aria-label="打开批量图片处理工具箱"
        onclick={() =>
          onOpenBatchWithPaths(
            selectedPaths.length > 0 ? selectedPaths : visibleList.map((v) => v.path)
          )}
      >
        <Icon name="layers" size={13} />
        批量处理{selectedPaths.length > 0 ? ` (${selectedPaths.length})` : ''}
      </button>
    </div>
  </div>

  <div class="pg-grid-scroll">
    {#if visibleList.length === 0}
      <div class="pg-empty">
        <Icon name="image" size={28} />
        <strong>未找到匹配的图片</strong>
        <span>请调整搜索关键词或打开其他包含图片的文件夹</span>
      </div>
    {:else}
      <div class="pg-grid">
        {#each visibleList as item (item.path)}
          {@const isActive = item.path === activePath}
          {@const isSelected = selectedSet.has(item.path)}
          <div
            class="pg-card"
            class:active={isActive}
            class:selected={isSelected}
            role="button"
            tabindex="0"
            aria-label={`打开查看图片 ${item.fileName}`}
            onclick={() => onOpenPhoto(item.path)}
            onkeydown={(e) => {
              if (e.isComposing || e.keyCode === 229) return;
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                onOpenPhoto(item.path);
              }
            }}
          >
            <div class="pg-thumb-wrap">
              {#if item.thumbToken}
                <img
                  src={photoThumbUrl(item.thumbToken)}
                  alt={item.fileName}
                  class="pg-thumb-img"
                  loading="lazy"
                  decoding="async"
                />
              {:else}
                <div class="pg-thumb-fallback">
                  <Icon name="image" size={24} />
                </div>
              {/if}

              <button
                type="button"
                class="pg-check-btn"
                class:checked={isSelected}
                aria-label={isSelected ? `取消勾选 ${item.fileName}` : `勾选 ${item.fileName}`}
                onclick={(e) => toggleSelect(item.path, e)}
              >
                {#if isSelected}
                  <Icon name="check" size={11} />
                {/if}
              </button>

              {#if onToggleFavorite}
                <button
                  type="button"
                  class="pg-fav-btn"
                  class:starred={favoriteSet.has(item.path)}
                  aria-label={favoriteSet.has(item.path) ? `取消收藏 ${item.fileName}` : `收藏 ${item.fileName}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    onToggleFavorite(item.path);
                  }}
                >
                  <Icon name="star" size={12} />
                </button>
              {/if}

              <span class="pg-fmt-pill mono">{item.formatLabel}</span>
            </div>

            <div class="pg-meta">
              <div class="pg-name" title={item.fileName}>{item.fileName}</div>
              <div class="pg-sub mono">
                <span>{item.fileSizeBytes > 0 ? formatFileSize(item.fileSizeBytes) : '—'}</span>
                {#if item.modifiedAtMs > 0}
                  <span>{formatTimestampLocal(item.modifiedAtMs).slice(0, 10)}</span>
                {/if}
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .pg-shell {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-canvas);
    overflow: hidden;
  }

  .pg-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 16px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .pg-tool-left,
  .pg-tool-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .pg-folder-title {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .pg-folder-title strong {
    font-size: 13px;
  }

  .pg-folder-path {
    font-size: 11px;
    color: var(--text-secondary);
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pg-search-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 9px;
    height: 29px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-canvas);
    color: var(--text-secondary);
  }

  .pg-search-wrap input {
    border: none;
    outline: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    width: 150px;
  }

  .pg-select {
    height: 29px;
    padding: 0 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-canvas);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pg-grid-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 16px;
  }

  .pg-empty {
    height: 100%;
    min-height: 260px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .pg-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 12px;
  }

  .pg-card {
    display: flex;
    flex-direction: column;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-size: 168px 188px;
    transition: border-color 120ms ease, transform 120ms ease, box-shadow 120ms ease;
  }

  .pg-card:hover {
    border-color: var(--brand-primary);
    transform: translateY(-2px);
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.14);
  }

  .pg-card.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.25);
  }

  .pg-card.selected {
    border-color: #10b981;
  }

  .pg-thumb-wrap {
    position: relative;
    aspect-ratio: 4 / 3;
    background: #141821;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .pg-thumb-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .pg-thumb-fallback {
    color: rgba(148, 163, 184, 0.5);
  }

  .pg-check-btn {
    position: absolute;
    top: 6px;
    left: 6px;
    width: 20px;
    height: 20px;
    border-radius: 6px;
    border: 1.5px solid rgba(255, 255, 255, 0.85);
    background: rgba(15, 23, 42, 0.55);
    color: #fff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    transition: opacity 120ms ease, background 120ms ease;
  }

  .pg-card:hover .pg-check-btn,
  .pg-card:focus-within .pg-check-btn,
  .pg-check-btn.checked {
    opacity: 1;
  }

  .pg-check-btn.checked {
    background: #10b981;
    border-color: #10b981;
  }

  .pg-fav-btn {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.28);
    background: rgba(15, 23, 42, 0.62);
    color: rgba(248, 250, 252, 0.72);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }

  .pg-fav-btn.starred {
    background: rgba(245, 158, 11, 0.92);
    border-color: #fbbf24;
    color: #0f172a;
  }

  .pg-fmt-pill {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(15, 23, 42, 0.78);
    color: #f8fafc;
  }

  .pg-meta {
    padding: 8px 9px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pg-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pg-sub {
    display: flex;
    justify-content: space-between;
    font-size: 10.5px;
    color: var(--text-secondary);
  }
</style>
