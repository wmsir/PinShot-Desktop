<script lang="ts">
  import {
    formatFileSize,
    type CaptureHistoryItem,
    type CaptureHistoryKind,
    type MultiStitchDirection,
    type PdfPageSizeMode,
  } from '../lib/types';

  interface Props {
    items: CaptureHistoryItem[];
    isPro: boolean;
    stitching?: boolean;
    exportingPdf?: boolean;
    onOpenLocalImage: () => void;
    onCopyItem: (item: CaptureHistoryItem) => void;
    onPinItem: (item: CaptureHistoryItem) => void;
    onOcrItem: (item: CaptureHistoryItem) => void;
    onOpenVideoStudio: (item: CaptureHistoryItem) => void;
    onReAnnotateItem: (item: CaptureHistoryItem) => void;
    onDeleteItem: (item: CaptureHistoryItem) => void;
    onClearAll: () => void;
    onMultiStitch: (itemIds: string[], direction: MultiStitchDirection, gapPx: number) => void;
    onExportPdf?: (itemIds: string[], pageSizeMode: PdfPageSizeMode) => void;
    frameUrl: (frameId: string) => string;
  }

  let {
    items,
    isPro,
    stitching = false,
    exportingPdf = false,
    onOpenLocalImage,
    onCopyItem,
    onPinItem,
    onOcrItem,
    onOpenVideoStudio,
    onReAnnotateItem,
    onDeleteItem,
    onClearAll,
    onMultiStitch,
    onExportPdf,
    frameUrl,
  }: Props = $props();

  type FilterKind = 'all' | CaptureHistoryKind;

  const FILTERS: Array<{ id: FilterKind; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'screenshot', label: '截图' },
    { id: 'long_screenshot', label: '长截图' },
    { id: 'gif', label: 'GIF 动图' },
    { id: 'ocr', label: 'OCR 识字' },
    { id: 'recording', label: '高清录屏' },
  ];

  let activeFilter = $state<FilterKind>('all');
  let keyword = $state('');
  let stitchMode = $state(false);
  let selectedIds = $state<string[]>([]);
  let stitchDirection = $state<MultiStitchDirection>('vertical');
  let stitchGapPx = $state(12);
  let pdfPageSizeMode = $state<PdfPageSizeMode>('a4_portrait');

  const filteredItems = $derived.by(() => {
    const kw = keyword.trim().toLowerCase();
    return items.filter((item) => {
      if (activeFilter !== 'all' && item.kind !== activeFilter) return false;
      if (kw.length > 0) {
        const hay = `${item.title} ${item.ocrPreview} ${item.filePath}`.toLowerCase();
        if (!hay.includes(kw)) return false;
      }
      return true;
    });
  });

  function kindLabel(kind: CaptureHistoryKind): string {
    switch (kind) {
      case 'screenshot':
        return '截图';
      case 'long_screenshot':
        return '长截图';
      case 'gif':
        return 'GIF';
      case 'ocr':
        return 'OCR';
      case 'recording':
        return 'MP4 录屏';
    }
  }

  function isImageKind(kind: CaptureHistoryKind): boolean {
    return kind === 'screenshot' || kind === 'long_screenshot' || kind === 'ocr';
  }

  function toggleSelect(item: CaptureHistoryItem): void {
    if (!isImageKind(item.kind)) return;
    const idx = selectedIds.indexOf(item.id);
    if (idx >= 0) {
      selectedIds = selectedIds.filter((id) => id !== item.id);
    } else if (selectedIds.length < 50) {
      selectedIds = [...selectedIds, item.id];
    }
  }

  function toggleStitchMode(): void {
    stitchMode = !stitchMode;
    if (!stitchMode) {
      selectedIds = [];
    }
  }

  function runStitch(): void {
    if (selectedIds.length < 2 || selectedIds.length > 6) return;
    onMultiStitch([...selectedIds], stitchDirection, stitchGapPx);
    stitchMode = false;
    selectedIds = [];
  }

  function runExportPdf(): void {
    if (!onExportPdf || selectedIds.length < 1 || selectedIds.length > 50) return;
    onExportPdf([...selectedIds], pdfPageSizeMode);
    stitchMode = false;
    selectedIds = [];
  }

  function formatTime(ms: number): string {
    if (!ms) return '';
    const d = new Date(ms);
    const pad = (n: number): string => String(n).padStart(2, '0');
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
</script>

<div class="tab-wrap">
  <div class="top-bar">
    <div>
      <h2>历史记录与多图拼图</h2>
      <p class="subtitle">共 {items.length} 条本地记录 · 全部存储于您的设备本地沙盒</p>
    </div>

    <div class="top-actions">
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="打开本地图片进行标注"
        onclick={onOpenLocalImage}
      >
        📂 打开本地图片
      </button>

      <button
        type="button"
        class="btn"
        class:btn-primary={stitchMode}
        class:btn-soft={!stitchMode}
        aria-label="切换多图拼图与导出 PDF 多选模式"
        onclick={toggleStitchMode}
      >
        🧩 {stitchMode ? '退出多选模式' : '多图拼图 / PDF'}
        {#if !isPro}<span class="badge-pro">PRO</span>{/if}
      </button>

      {#if items.length > 0}
        <button
          type="button"
          class="btn btn-danger"
          aria-label="清空全部本地历史记录与缓存"
          onclick={onClearAll}
        >
          清空历史
        </button>
      {/if}
    </div>
  </div>

  {#if stitchMode}
    <div class="stitch-bar card">
      <div class="stitch-info">
        <strong>多选批处理（拼图 / 导出 PDF）</strong>
        <span>按点击顺序编号（已选 {selectedIds.length} 张 · 拼图 2–6 张 · PDF 1–50 张）</span>
      </div>

      <div class="stitch-controls">
        <div class="seg">
          <button
            type="button"
            class="seg-btn"
            class:active={stitchDirection === 'vertical'}
            aria-label="纵向拼图"
            onclick={() => (stitchDirection = 'vertical')}
          >
            ↕ 纵向拼接
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={stitchDirection === 'horizontal'}
            aria-label="横向拼图"
            onclick={() => (stitchDirection = 'horizontal')}
          >
            ↔ 横向拼接
          </button>
        </div>

        <label class="gap-control">
          <span>间距</span>
          <input
            type="range"
            min="0"
            max="32"
            step="4"
            bind:value={stitchGapPx}
            aria-label="设置多图拼图间距像素"
          />
          <span class="mono">{stitchGapPx}px</span>
        </label>

        <button
          type="button"
          class="btn btn-primary"
          disabled={selectedIds.length < 2 || selectedIds.length > 6 || stitching}
          aria-label="立即合成多图拼图"
          onclick={runStitch}
        >
          {stitching ? '拼接中…' : `生成拼图 (${selectedIds.length})`}
        </button>

        {#if onExportPdf}
          <span class="bar-divider" aria-hidden="true"></span>
          <div class="seg" role="group" aria-label="PDF 页面尺寸模式">
            <button
              type="button"
              class="seg-btn"
              class:active={pdfPageSizeMode === 'a4_portrait'}
              aria-label="PDF 采用 A4 纵向排版"
              onclick={() => (pdfPageSizeMode = 'a4_portrait')}
            >
              A4 排版
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={pdfPageSizeMode === 'fit_image'}
              aria-label="PDF 页面按原图自适应尺寸"
              onclick={() => (pdfPageSizeMode = 'fit_image')}
            >
              原图自适应
            </button>
          </div>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={selectedIds.length < 1 || selectedIds.length > 50 || exportingPdf}
            aria-label="将选中图片合并导出为多页 PDF 文件"
            onclick={runExportPdf}
          >
            {exportingPdf ? '生成 PDF 中…' : `📄 导出 PDF (${selectedIds.length})`}
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <div class="filter-bar">
    <div class="chips" role="tablist" aria-label="按类型筛选历史记录">
      {#each FILTERS as f}
        <button
          type="button"
          class="chip"
          class:active={activeFilter === f.id}
          role="tab"
          aria-selected={activeFilter === f.id}
          aria-label={`筛选类型：${f.label}`}
          onclick={() => (activeFilter = f.id)}
        >
          {f.label}
        </button>
      {/each}
    </div>

    <input
      type="search"
      class="search-input"
      bind:value={keyword}
      placeholder="搜索标题、路径或 OCR 文本…"
      aria-label="搜索历史记录关键词"
    />
  </div>

  {#if filteredItems.length === 0}
    <div class="empty card">
      <div class="empty-icon">🗂</div>
      <h3>暂无匹配的捕获记录</h3>
      <p>按下 <kbd class="mono">F1</kbd> 开始区域截图，或点击上方「打开本地图片」载入现有图片。</p>
    </div>
  {:else}
    <div class="grid">
      {#each filteredItems as item (item.id)}
        {@const selectIdx = selectedIds.indexOf(item.id)}
        <article
          class="hist-card card"
          class:selected={selectIdx >= 0}
        >
          {#if stitchMode && isImageKind(item.kind)}
            <button
              type="button"
              class="thumb-wrap thumb-selectable"
              aria-label={`选择或取消拼图图片 ${item.title}`}
              onclick={() => toggleSelect(item)}
            >
              {#if item.frameId}
                <img src={frameUrl(item.frameId)} alt={item.title} class="thumb-img" loading="lazy" />
              {:else}
                <div class="thumb-placeholder">
                  <span>{item.kind === 'recording' ? '🎬' : item.kind === 'gif' ? '🎞' : '🖼'}</span>
                  <span class="mono">{item.width}×{item.height}</span>
                </div>
              {/if}

              <span class="kind-pill">{kindLabel(item.kind)}</span>
              <span class="select-badge" class:checked={selectIdx >= 0}>
                {selectIdx >= 0 ? selectIdx + 1 : '+'}
              </span>
            </button>
          {:else}
            <div class="thumb-wrap">
              {#if item.frameId}
                <img src={frameUrl(item.frameId)} alt={item.title} class="thumb-img" loading="lazy" />
              {:else}
                <div class="thumb-placeholder">
                  <span>{item.kind === 'recording' ? '🎬' : item.kind === 'gif' ? '🎞' : '🖼'}</span>
                  <span class="mono">{item.width}×{item.height}</span>
                </div>
              {/if}

              <span class="kind-pill">{kindLabel(item.kind)}</span>
            </div>
          {/if}

          <div class="card-body">
            <div class="card-title" title={item.title}>{item.title}</div>
            <div class="card-meta mono">
              <span>{item.width}×{item.height}</span>
              <span>{formatFileSize(item.fileSizeBytes)}</span>
              <span>{formatTime(item.createdAt)}</span>
            </div>

            {#if item.ocrPreview}
              <p class="ocr-snippet">{item.ocrPreview}</p>
            {/if}

            <div class="card-actions">
              {#if item.kind === 'recording'}
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  aria-label={`在视频工作台打开 ${item.title}`}
                  onclick={() => onOpenVideoStudio(item)}
                >
                  🎬 视频工作台
                </button>
              {:else}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label={`复制 ${item.title} 到剪贴板`}
                  onclick={() => onCopyItem(item)}
                >
                  复制
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label={`将 ${item.title} 置顶贴图`}
                  onclick={() => onPinItem(item)}
                >
                  贴图
                </button>
                {#if isImageKind(item.kind)}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label={`重新标注 ${item.title}`}
                    onclick={() => onReAnnotateItem(item)}
                  >
                    标注
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label={`对 ${item.title} 执行离线 OCR`}
                    onclick={() => onOcrItem(item)}
                  >
                    OCR
                  </button>
                {/if}
              {/if}

              <button
                type="button"
                class="btn btn-sm btn-danger push-right"
                aria-label={`删除历史记录 ${item.title}`}
                onclick={() => onDeleteItem(item)}
              >
                删
              </button>
            </div>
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

  .top-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
  }

  .subtitle {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .top-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .stitch-bar {
    padding: 12px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    border-color: var(--brand-primary);
  }

  .stitch-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .stitch-info strong {
    color: var(--brand-text);
    font-size: 13px;
  }

  .stitch-controls {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 7px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .seg-btn {
    height: 26px;
    padding: 0 10px;
    border-radius: 5px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .seg-btn.active {
    background: var(--brand-primary);
    color: #ffffff;
    font-weight: 600;
  }

  .gap-control {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .bar-divider {
    width: 1px;
    height: 22px;
    background: var(--border-subtle);
  }

  .filter-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .chips {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip {
    height: 28px;
    padding: 0 11px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .chip:hover {
    border-color: var(--border-strong);
  }

  .chip.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #ffffff;
  }

  .search-input {
    width: 240px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .empty {
    padding: 46px 20px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .empty-icon {
    font-size: 32px;
  }

  .empty h3 {
    margin: 0;
    font-size: 15px;
  }

  .empty p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(248px, 1fr));
    gap: 12px;
  }

  .hist-card {
    overflow: hidden;
    display: flex;
    flex-direction: column;
    transition: border-color 140ms ease, transform 120ms ease;
  }

  .hist-card:hover {
    border-color: var(--border-strong);
  }

  .hist-card.selected {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-ring);
  }

  .thumb-wrap {
    position: relative;
    width: 100%;
    height: 136px;
    padding: 0;
    background: var(--bg-input);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .thumb-selectable {
    cursor: pointer;
  }

  .thumb-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .thumb-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    font-size: 26px;
    color: var(--text-muted);
  }

  .thumb-placeholder .mono {
    font-size: 11px;
  }

  .kind-pill {
    position: absolute;
    top: 8px;
    left: 8px;
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    background: rgba(15, 23, 42, 0.8);
    color: #f8fafc;
  }

  .select-badge {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 24px;
    height: 24px;
    border-radius: 99px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    font-weight: 700;
    background: rgba(15, 23, 42, 0.72);
    color: #ffffff;
    border: 1.5px solid rgba(255, 255, 255, 0.75);
  }

  .select-badge.checked {
    background: var(--brand-primary);
    border-color: #ffffff;
  }

  .card-body {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .card-title {
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card-meta {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .ocr-snippet {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-secondary);
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .card-actions {
    display: flex;
    align-items: center;
    gap: 5px;
    padding-top: 4px;
    flex-wrap: wrap;
  }

  .push-right {
    margin-left: auto;
  }
</style>
