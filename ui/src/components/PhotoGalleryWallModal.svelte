<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { isTauriRuntime, photoThumbUrl, pickDirectoryPath } from '../lib/api';
  import { formatFileSize } from '../lib/types';

  export interface GalleryWallItem {
    path: string;
    fileName: string;
    formatLabel: string;
    fileSizeBytes: number;
    modifiedAtMs: number;
    thumbToken: string;
    rating: number;
    colorTag: string;
    gpsLat: number | null;
    gpsLon: number | null;
    gpsClusterId: string | null;
  }

  export interface GalleryGpsCluster {
    clusterId: string;
    label: string;
    centerLat: number;
    centerLon: number;
    photoCount: number;
  }

  export interface GalleryFolderScanResult {
    folderPath: string;
    totalCount: number;
    items: GalleryWallItem[];
    gpsClusters: GalleryGpsCluster[];
  }

  interface GalleryItemUserMeta {
    rating: number;
    colorTag: string;
  }

  interface Props {
    initialFolderPath: string | null;
    activePath: string | null;
    onOpenPhoto: (path: string) => void;
    onOpenBatchWithPaths: (paths: string[]) => void;
    onPrintSelected: (paths: string[]) => void;
    onNotify: (message: string) => void;
    onClose: () => void;
  }

  let {
    initialFolderPath,
    activePath,
    onOpenPhoto,
    onOpenBatchWithPaths,
    onPrintSelected,
    onNotify,
    onClose,
  }: Props = $props();

  const COLOR_TAGS: Array<{ id: string; label: string; hex: string }> = [
    { id: 'red', label: '红标', hex: '#EF4444' },
    { id: 'orange', label: '橙标', hex: '#F97316' },
    { id: 'yellow', label: '黄标', hex: '#EAB308' },
    { id: 'green', label: '绿标', hex: '#22C55E' },
    { id: 'blue', label: '蓝标', hex: '#3B82F6' },
    { id: 'purple', label: '紫标', hex: '#A855F7' },
  ];

  const ROW_HEIGHT = 204;
  const CARD_MIN_WIDTH = 178;
  const OVERSCAN_ROWS = 3;

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let scrollerEl = $state<HTMLDivElement | null>(null);
  let currentFolder = $state<string | null>(null);
  let allItems = $state<GalleryWallItem[]>([]);
  let gpsClusters = $state<GalleryGpsCluster[]>([]);
  let scanning = $state(false);
  let scanErr = $state('');

  // Filtering, rating, tagging & sorting
  let searchQuery = $state('');
  let minStars = $state(0);
  let filterColorTag = $state('');
  let filterGpsCluster = $state('');
  let sortBy = $state<'name' | 'modified' | 'size' | 'rating'>('name');
  let sortAsc = $state(true);
  let selectedPaths = $state<string[]>([]);

  // 60fps virtual scroll viewport metrics
  let scrollTop = $state(0);
  let viewportW = $state(1024);
  let viewportH = $state(620);

  const selectedSet = $derived(new Set(selectedPaths));

  const filteredItems = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    const list = allItems.filter((it) => {
      if (minStars > 0 && it.rating < minStars) return false;
      if (filterColorTag && it.colorTag !== filterColorTag) return false;
      if (filterGpsCluster === '__any_gps__' && it.gpsLat === null) return false;
      if (filterGpsCluster && filterGpsCluster !== '__any_gps__' && it.gpsClusterId !== filterGpsCluster) {
        return false;
      }
      if (q && !it.fileName.toLowerCase().includes(q) && !it.formatLabel.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });

    const dir = sortAsc ? 1 : -1;
    const sorted = [...list];
    if (sortBy === 'modified') {
      sorted.sort((a, b) => (a.modifiedAtMs - b.modifiedAtMs) * dir);
    } else if (sortBy === 'size') {
      sorted.sort((a, b) => (a.fileSizeBytes - b.fileSizeBytes) * dir);
    } else if (sortBy === 'rating') {
      sorted.sort((a, b) => (a.rating - b.rating) * dir || a.fileName.localeCompare(b.fileName));
    } else if (!sortAsc) {
      sorted.reverse();
    }
    return sorted;
  });

  const colCount = $derived(Math.max(2, Math.floor((viewportW - 28) / CARD_MIN_WIDTH)));
  const totalRows = $derived(Math.ceil(filteredItems.length / colCount));
  const totalScrollHeight = $derived(Math.max(viewportH, totalRows * ROW_HEIGHT));
  const startRow = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN_ROWS));
  const endRow = $derived(
    Math.min(totalRows, Math.ceil((scrollTop + viewportH) / ROW_HEIGHT) + OVERSCAN_ROWS)
  );

  const visibleRows = $derived.by(() => {
    const rows: Array<{ rowIndex: number; topPx: number; cells: GalleryWallItem[] }> = [];
    for (let r = startRow; r < endRow; r++) {
      const startIdx = r * colCount;
      rows.push({
        rowIndex: r,
        topPx: r * ROW_HEIGHT,
        cells: filteredItems.slice(startIdx, startIdx + colCount),
      });
    }
    return rows;
  });

  async function scanFolder(dirPath: string): Promise<void> {
    if (!dirPath || !isTauriRuntime()) return;
    scanning = true;
    scanErr = '';
    selectedPaths = [];
    scrollTop = 0;
    if (scrollerEl) scrollerEl.scrollTop = 0;
    try {
      const res = await invoke<GalleryFolderScanResult>('photo_scan_gallery_folder', {
        folderPath: dirPath,
      });
      currentFolder = res.folderPath;
      allItems = res.items;
      gpsClusters = res.gpsClusters;
    } catch (err) {
      scanErr = err instanceof Error ? err.message : String(err);
    } finally {
      scanning = false;
    }
  }

  async function handleChooseFolder(): Promise<void> {
    const picked = await pickDirectoryPath('选择要高速浏览的万图相册文件夹');
    if (picked) {
      await scanFolder(picked);
    }
  }

  async function updateRatingOrTag(
    item: GalleryWallItem,
    nextRating: number | null,
    nextTag: string | null,
    e: MouseEvent
  ): Promise<void> {
    e.stopPropagation();
    if (!isTauriRuntime()) return;
    const ratingToSend =
      nextRating !== null ? (item.rating === nextRating ? 0 : nextRating) : null;
    const tagToSend =
      nextTag !== null ? (item.colorTag === nextTag ? '' : nextTag) : null;
    try {
      const saved = await invoke<GalleryItemUserMeta>('photo_set_item_rating_tag', {
        filePath: item.path,
        rating: ratingToSend,
        colorTag: tagToSend,
      });
      allItems = allItems.map((it) =>
        it.path === item.path ? { ...it, rating: saved.rating, colorTag: saved.colorTag } : it
      );
    } catch (err) {
      onNotify(`保存星标或标签失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }

  function toggleSelectPath(path: string, e: MouseEvent): void {
    e.stopPropagation();
    if (selectedSet.has(path)) {
      selectedPaths = selectedPaths.filter((p) => p !== path);
    } else {
      selectedPaths = [...selectedPaths, path];
    }
  }

  function tagHexFor(id: string): string {
    return COLOR_TAGS.find((c) => c.id === id)?.hex ?? 'transparent';
  }

  $effect(() => {
    const dlg = dialogEl;
    if (dlg && !dlg.open) {
      dlg.showModal();
    }
  });

  onMount(() => {
    if (initialFolderPath) {
      void scanFolder(initialFolderPath);
    }
    let ro: ResizeObserver | null = null;
    if (scrollerEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          viewportW = Math.max(320, Math.round(entry.contentRect.width));
          viewportH = Math.max(240, Math.round(entry.contentRect.height));
        }
      });
      ro.observe(scrollerEl);
    }
    return () => {
      ro?.disconnect();
    };
  });
</script>

<dialog
  bind:this={dialogEl}
  class="gw-dialog"
  aria-labelledby="gw-title"
  onclose={() => onClose()}
>
  <div class="gw-shell">
    <!-- Top Header & Filter Controls -->
    <header class="gw-topbar">
      <div class="gw-title-block">
        <h1 id="gw-title">
          高速照片墙
          <span class="gw-count mono">{filteredItems.length} / {allItems.length} 张</span>
        </h1>
        {#if currentFolder}
          <span class="gw-folder mono" title={currentFolder}>{currentFolder}</span>
        {/if}
      </div>

      <div class="gw-top-acts">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="切换其他本地相册文件夹"
          onclick={() => void handleChooseFolder()}
        >
          <Icon name="folder" size={13} />
          切换相册目录
        </button>

        {#if selectedPaths.length > 0}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            onclick={() => onPrintSelected(selectedPaths)}
          >
            <Icon name="file-text" size={13} />
            排版打印 ({selectedPaths.length})
          </button>
          <button
            type="button"
            class="btn btn-sm btn-primary"
            onclick={() => onOpenBatchWithPaths(selectedPaths)}
          >
            <Icon name="layers" size={13} />
            批量处理 ({selectedPaths.length})
          </button>
        {/if}

        <button
          type="button"
          class="btn btn-sm btn-ghost"
          aria-label="关闭高速照片墙"
          onclick={() => dialogEl?.close()}
        >
          <Icon name="x" size={15} />
        </button>
      </div>
    </header>

    <!-- Stars, Color Tags, Search & Sort Filter Bar -->
    <div class="gw-filter-bar">
      <div class="gw-search">
        <Icon name="search" size={13} />
        <input
          type="search"
          bind:value={searchQuery}
          placeholder="搜索照片文件名或格式…"
          aria-label="搜索照片文件名或格式"
        />
      </div>

      <div class="gw-star-filter" role="group" aria-label="按星级筛选">
        <button
          type="button"
          class="gw-pill"
          class:active={minStars === 0}
          onclick={() => (minStars = 0)}
        >
          全部星级
        </button>
        {#each [1, 3, 4, 5] as st (st)}
          <button
            type="button"
            class="gw-pill"
            class:active={minStars === st}
            onclick={() => (minStars = minStars === st ? 0 : st)}
          >
            {st === 5 ? '5★ 精选' : `≥${st}★`}
          </button>
        {/each}
      </div>

      <div class="gw-color-filter" role="group" aria-label="按颜色标签筛选">
        {#each COLOR_TAGS as tag (tag.id)}
          <button
            type="button"
            class="gw-tag-dot"
            class:active={filterColorTag === tag.id}
            style:background={tag.hex}
            title={`筛选${tag.label}`}
            aria-label={`筛选${tag.label}`}
            onclick={() => (filterColorTag = filterColorTag === tag.id ? '' : tag.id)}
          ></button>
        {/each}
        {#if filterColorTag}
          <button type="button" class="gw-pill" onclick={() => (filterColorTag = '')}>清除色标</button>
        {/if}
      </div>

      <div class="gw-sort-group">
        <select bind:value={sortBy} aria-label="照片排序字段">
          <option value="name">按文件名</option>
          <option value="modified">按拍摄/修改时间</option>
          <option value="size">按文件大小</option>
          <option value="rating">按星级高低</option>
        </select>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          onclick={() => (sortAsc = !sortAsc)}
        >
          {sortAsc ? '↑ 升序' : '↓ 降序'}
        </button>
      </div>
    </div>

    <!-- EXIF GPS Location Cluster Strip -->
    {#if gpsClusters.length > 0}
      <div class="gw-gps-bar" role="toolbar" aria-label="拍摄地理位置聚类筛选">
        <span class="gw-gps-label">
          <Icon name="globe" size={13} />
          位置足迹聚类：
        </span>
        <button
          type="button"
          class="gw-pill"
          class:active={filterGpsCluster === ''}
          onclick={() => (filterGpsCluster = '')}
        >
          全部位置
        </button>
        <button
          type="button"
          class="gw-pill"
          class:active={filterGpsCluster === '__any_gps__'}
          onclick={() => (filterGpsCluster = filterGpsCluster === '__any_gps__' ? '' : '__any_gps__')}
        >
          仅含定位照片
        </button>
        {#each gpsClusters.slice(0, 14) as cl (cl.clusterId)}
          <button
            type="button"
            class="gw-pill"
            class:active={filterGpsCluster === cl.clusterId}
            onclick={() =>
              (filterGpsCluster = filterGpsCluster === cl.clusterId ? '' : cl.clusterId)}
          >
            {cl.label} ({cl.photoCount})
          </button>
        {/each}
      </div>
    {/if}

    <!-- 60fps Virtualized Grid Viewport (renders ONLY visible rows!) -->
    <div
      class="gw-viewport"
      bind:this={scrollerEl}
      onscroll={(e) => {
        scrollTop = (e.currentTarget as HTMLDivElement).scrollTop;
      }}
    >
      {#if scanning}
        <div class="gw-empty">
          <Icon name="loader" size={26} />
          <strong>正在高速索引相册目录与位置足迹…</strong>
        </div>
      {:else if scanErr}
        <div class="gw-empty">
          <Icon name="alert-triangle" size={24} />
          <strong>{scanErr}</strong>
          <button type="button" class="btn btn-primary" onclick={() => void handleChooseFolder()}>
            选择相册文件夹
          </button>
        </div>
      {:else if filteredItems.length === 0}
        <div class="gw-empty">
          <Icon name="image" size={28} />
          <strong>{currentFolder ? '当前筛选条件下没有匹配的照片' : '请选择一个相册文件夹开启万图高速浏览'}</strong>
          {#if !currentFolder}
            <button type="button" class="btn btn-primary" onclick={() => void handleChooseFolder()}>
              选择相册文件夹
            </button>
          {/if}
        </div>
      {:else}
        <div class="gw-virtual-spacer" style:height={`${totalScrollHeight}px`}>
          {#each visibleRows as row (row.rowIndex)}
            <div
              class="gw-virtual-row"
              style:transform={`translate3d(0, ${row.topPx}px, 0)`}
              style:grid-template-columns={`repeat(${colCount}, minmax(0, 1fr))`}
            >
              {#each row.cells as item (item.path)}
                {@const isSelected = selectedSet.has(item.path)}
                {@const isCurrent = activePath === item.path}
                <div
                  class="gw-card"
                  class:selected={isSelected}
                  class:current={isCurrent}
                  role="button"
                  tabindex="0"
                  onclick={() => {
                    onOpenPhoto(item.path);
                    dialogEl?.close();
                  }}
                  onkeydown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onOpenPhoto(item.path);
                      dialogEl?.close();
                    }
                  }}
                >
                  <div class="gw-thumb-box">
                    <img
                      src={photoThumbUrl(item.thumbToken)}
                      alt={item.fileName}
                      loading="lazy"
                      decoding="async"
                      class="gw-thumb-img"
                    />
                    <button
                      type="button"
                      class="gw-select-check"
                      class:checked={isSelected}
                      aria-label={`勾选照片 ${item.fileName}`}
                      onclick={(e) => toggleSelectPath(item.path, e)}
                    >
                      {isSelected ? '✓' : ''}
                    </button>
                    <span class="gw-fmt-badge mono">{item.formatLabel}</span>
                    {#if item.colorTag}
                      <span
                        class="gw-card-tag-ribbon"
                        style:background={tagHexFor(item.colorTag)}
                      ></span>
                    {/if}
                  </div>

                  <div class="gw-card-meta">
                    <div class="gw-fname" title={item.fileName}>{item.fileName}</div>
                    <div class="gw-sub-row">
                      <span class="mono">{formatFileSize(item.fileSizeBytes)}</span>
                      {#if item.gpsLat !== null}
                        <span class="gw-gps-dot" title={`北纬/南纬 ${item.gpsLat?.toFixed(3)}°, 东经/西经 ${item.gpsLon?.toFixed(3)}°`}>
                          定位
                        </span>
                      {/if}
                    </div>
                    <div class="gw-rate-row">
                      <div class="gw-stars">
                        {#each [1, 2, 3, 4, 5] as s (s)}
                          <button
                            type="button"
                            class="gw-star-btn"
                            class:lit={item.rating >= s}
                            aria-label={`设为 ${s} 星`}
                            onclick={(e) => void updateRatingOrTag(item, s, null, e)}
                          >
                            ★
                          </button>
                        {/each}
                      </div>
                      <div class="gw-mini-tags">
                        {#each COLOR_TAGS as ct (ct.id)}
                          <button
                            type="button"
                            class="gw-mini-dot"
                            class:active={item.colorTag === ct.id}
                            style:background={ct.hex}
                            aria-label={`标记${ct.label}`}
                            onclick={(e) => void updateRatingOrTag(item, null, ct.id, e)}
                          ></button>
                        {/each}
                      </div>
                    </div>
                  </div>
                </div>
              {/each}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</dialog>

<style>
  .gw-dialog {
    border: 1px solid var(--border-subtle);
    border-radius: 16px;
    padding: 0;
    width: min(1220px, 96vw);
    height: min(860px, 92vh);
    background: var(--bg-canvas);
    color: var(--text-primary);
    box-shadow: var(--shadow-lg);
  }

  .gw-dialog:modal {
    overscroll-behavior: contain;
  }

  .gw-dialog::backdrop {
    background: rgba(15, 23, 42, 0.68);
    backdrop-filter: blur(4px);
    overflow: hidden;
    overscroll-behavior: contain;
  }

  .gw-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .gw-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .gw-title-block {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .gw-title-block h1 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
  }

  .gw-count {
    font-size: 12px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .gw-folder {
    font-size: 11.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 420px;
  }

  .gw-top-acts {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-shrink: 0;
  }

  .gw-filter-bar,
  .gw-gps-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 16px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  .gw-search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    min-width: 200px;
  }

  .gw-search input {
    border: none;
    outline: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    width: 100%;
  }

  .gw-star-filter,
  .gw-color-filter,
  .gw-sort-group {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .gw-sort-group {
    margin-left: auto;
  }

  .gw-sort-group select {
    height: 30px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .gw-pill {
    padding: 4px 9px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    cursor: pointer;
    white-space: nowrap;
  }

  .gw-pill.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .gw-tag-dot {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
  }

  .gw-tag-dot.active {
    box-shadow: 0 0 0 2px var(--bg-card), 0 0 0 4px var(--text-primary);
  }

  .gw-gps-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .gw-viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 10px 14px;
    position: relative;
  }

  .gw-virtual-spacer {
    position: relative;
    width: 100%;
  }

  .gw-virtual-row {
    position: absolute;
    left: 0;
    right: 0;
    height: 194px;
    display: grid;
    gap: 10px;
    contain: layout style paint;
  }

  .gw-card {
    display: flex;
    flex-direction: column;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
    cursor: pointer;
    contain: layout style paint;
  }

  .gw-card:hover {
    border-color: var(--border-strong);
  }

  .gw-card.selected,
  .gw-card.current {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-soft);
  }

  .gw-thumb-box {
    position: relative;
    height: 118px;
    background: #0f172a;
    overflow: hidden;
  }

  .gw-thumb-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .gw-select-check {
    position: absolute;
    top: 6px;
    left: 6px;
    width: 20px;
    height: 20px;
    border-radius: 6px;
    border: 1.5px solid rgba(255, 255, 255, 0.75);
    background: rgba(15, 23, 42, 0.55);
    color: #fff;
    font-size: 12px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }

  .gw-select-check.checked {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
  }

  .gw-fmt-badge {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.78);
    color: #e2e8f0;
    font-size: 9.5px;
  }

  .gw-card-tag-ribbon {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.5px solid #ffffff;
  }

  .gw-card-meta {
    padding: 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .gw-fname {
    font-size: 11.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .gw-sub-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10px;
    color: var(--text-muted);
  }

  .gw-gps-dot {
    padding: 0 5px;
    border-radius: 4px;
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .gw-rate-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .gw-stars,
  .gw-mini-tags {
    display: inline-flex;
    align-items: center;
    gap: 1px;
  }

  .gw-mini-tags {
    gap: 3px;
  }

  .gw-star-btn {
    border: none;
    background: transparent;
    color: rgba(148, 163, 184, 0.45);
    font-size: 12px;
    line-height: 1;
    padding: 1px;
    cursor: pointer;
  }

  .gw-star-btn.lit {
    color: #f59e0b;
  }

  .gw-mini-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    border: none;
    padding: 0;
    opacity: 0.42;
    cursor: pointer;
  }

  .gw-mini-dot:hover,
  .gw-mini-dot.active {
    opacity: 1;
    transform: scale(1.25);
  }

  .gw-empty {
    height: 100%;
    min-height: 320px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: var(--text-secondary);
  }
</style>
