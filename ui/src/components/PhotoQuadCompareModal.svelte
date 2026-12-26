<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import {
    photoRawUrl,
    photoScanGalleryFolder,
    photoSetItemRatingTag,
    isTauriRuntime,
  } from '../lib/api';
  import {
    photoDecodeProFormatPreview,
    pickPhotoOrArchivePath,
    isArchivePhotoPath,
  } from '../lib/apiPhotoUltimate';
  import { clampViewerZoom } from '../lib/photoViewer';
  import { modalFocus } from '../lib/uiUtils';
  import type { PhotoSiblingEntry } from '../lib/types';

  export type CompareLayoutCount = 2 | 3 | 4;

  interface ComparePaneSlot {
    id: number;
    path: string;
    fileName: string;
    imageUrl: string;
    width: number;
    height: number;
    rating: number;
    colorTag: string;
    deltaZoom: number;
    deltaPanX: number;
    deltaPanY: number;
    loading: boolean;
  }

  interface Props {
    activePath: string | null;
    folderPath: string | null;
    siblings: PhotoSiblingEntry[];
    onSelectWinner?: (filePath: string) => void;
    onNotify: (msg: string) => void;
    onClose: () => void;
  }

  let {
    activePath,
    folderPath,
    siblings,
    onSelectWinner,
    onNotify,
    onClose,
  }: Props = $props();

  const COLOR_TAGS: ReadonlyArray<{ id: string; label: string; hex: string }> = [
    { id: '', label: '无标签', hex: 'transparent' },
    { id: 'red', label: '红色精选', hex: '#EF4444' },
    { id: 'orange', label: '橙色待修', hex: '#F97316' },
    { id: 'yellow', label: '黄色候选', hex: '#EAB308' },
    { id: 'green', label: '绿色通过', hex: '#22C55E' },
    { id: 'blue', label: '蓝色归档', hex: '#3B82F6' },
    { id: 'purple', label: '紫色收藏', hex: '#A855F7' },
  ];

  let paneCount = $state<CompareLayoutCount>(2);
  let syncLocked = $state(true);
  let sharedZoom = $state(1.0);
  let sharedPanX = $state(0);
  let sharedPanY = $state(0);
  let focusedSlotIdx = $state(0);

  let slots = $state<ComparePaneSlot[]>([
    createEmptySlot(0),
    createEmptySlot(1),
    createEmptySlot(2),
    createEmptySlot(3),
  ]);

  const metaByPath = new Map<string, { rating: number; colorTag: string }>();
  let draggingSlotIdx: number | null = null;
  let dragStart = { x: 0, y: 0, baseX: 0, baseY: 0 };

  function createEmptySlot(id: number): ComparePaneSlot {
    return {
      id,
      path: '',
      fileName: `对比窗口 ${id + 1}`,
      imageUrl: '',
      width: 0,
      height: 0,
      rating: 0,
      colorTag: '',
      deltaZoom: 1.0,
      deltaPanX: 0,
      deltaPanY: 0,
      loading: false,
    };
  }

  function shortName(p: string): string {
    const idx = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
    return idx >= 0 ? p.slice(idx + 1) : p;
  }

  async function assignPathToSlot(slotIdx: number, targetPath: string): Promise<void> {
    if (!targetPath || slotIdx < 0 || slotIdx >= 4) return;
    const sib = siblings.find((s) => s.path === targetPath);
    const savedMeta = metaByPath.get(targetPath) ?? { rating: 0, colorTag: '' };

    slots[slotIdx] = {
      ...slots[slotIdx],
      path: targetPath,
      fileName: sib?.fileName || shortName(targetPath),
      rating: savedMeta.rating,
      colorTag: savedMeta.colorTag,
      loading: true,
    };

    // Fast-path via registered raw token if available and browser-native format
    const ext = targetPath.split('.').pop()?.toLowerCase() ?? '';
    const isBrowserDirect = ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp', 'svg'].includes(ext);
    if (sib?.thumbToken && isBrowserDirect) {
      slots[slotIdx] = {
        ...slots[slotIdx],
        imageUrl: photoRawUrl(sib.thumbToken),
        loading: false,
      };
      return;
    }

    if (!isTauriRuntime()) {
      slots[slotIdx] = { ...slots[slotIdx], loading: false };
      return;
    }

    try {
      const preview = await photoDecodeProFormatPreview(targetPath, 2400);
      slots[slotIdx] = {
        ...slots[slotIdx],
        fileName: preview.fileName,
        imageUrl: preview.pngDataUrl,
        width: preview.originalWidth,
        height: preview.originalHeight,
        loading: false,
      };
    } catch (err) {
      slots[slotIdx] = { ...slots[slotIdx], loading: false };
      onNotify(`载入对比照片失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }

  async function handlePickCustomSlotFile(slotIdx: number): Promise<void> {
    const picked = await pickPhotoOrArchivePath(`为对比格 #${slotIdx + 1} 选择照片`);
    if (!picked || isArchivePhotoPath(picked)) return;
    focusedSlotIdx = slotIdx;
    await assignPathToSlot(slotIdx, picked);
  }

  function resetAllZoomAndPan(): void {
    sharedZoom = 1.0;
    sharedPanX = 0;
    sharedPanY = 0;
    slots = slots.map((s) => ({ ...s, deltaZoom: 1.0, deltaPanX: 0, deltaPanY: 0 }));
  }

  function onPaneWheel(slotIdx: number, e: WheelEvent): void {
    e.preventDefault();
    focusedSlotIdx = slotIdx;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const anchorX = e.clientX - (rect.left + rect.width * 0.5);
    const anchorY = e.clientY - (rect.top + rect.height * 0.5);
    const factor = e.deltaY < 0 ? 1.16 : 0.86;

    if (syncLocked && !e.altKey) {
      const oldZ = sharedZoom;
      const nextZ = clampViewerZoom(oldZ * factor);
      const ratio = nextZ / Math.max(0.01, oldZ);
      sharedZoom = Number(nextZ.toFixed(3));
      sharedPanX = anchorX - (anchorX - sharedPanX) * ratio;
      sharedPanY = anchorY - (anchorY - sharedPanY) * ratio;
    } else {
      const s = slots[slotIdx];
      const nextDelta = Math.min(4.0, Math.max(0.25, s.deltaZoom * factor));
      slots[slotIdx] = { ...s, deltaZoom: Number(nextDelta.toFixed(3)) };
    }
  }

  function onPanePointerDown(slotIdx: number, e: PointerEvent): void {
    if (e.button !== 0) return;
    focusedSlotIdx = slotIdx;
    draggingSlotIdx = slotIdx;
    if (syncLocked && !e.altKey) {
      dragStart = { x: e.clientX, y: e.clientY, baseX: sharedPanX, baseY: sharedPanY };
    } else {
      dragStart = {
        x: e.clientX,
        y: e.clientY,
        baseX: slots[slotIdx].deltaPanX,
        baseY: slots[slotIdx].deltaPanY,
      };
    }
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPanePointerMove(slotIdx: number, e: PointerEvent): void {
    if (draggingSlotIdx !== slotIdx) return;
    const dx = e.clientX - dragStart.x;
    const dy = e.clientY - dragStart.y;
    if (syncLocked && !e.altKey) {
      sharedPanX = dragStart.baseX + dx;
      sharedPanY = dragStart.baseY + dy;
    } else {
      slots[slotIdx] = {
        ...slots[slotIdx],
        deltaPanX: dragStart.baseX + dx,
        deltaPanY: dragStart.baseY + dy,
      };
    }
  }

  function onPanePointerUp(): void {
    draggingSlotIdx = null;
  }

  async function applySlotRating(slotIdx: number, rating: number): Promise<void> {
    const target = slots[slotIdx];
    if (!target?.path) return;
    const nextRating = target.rating === rating ? 0 : rating;
    slots[slotIdx] = { ...target, rating: nextRating };
    metaByPath.set(target.path, { rating: nextRating, colorTag: target.colorTag });
    if (isTauriRuntime()) {
      try {
        await photoSetItemRatingTag(target.path, nextRating, target.colorTag);
        onNotify(
          nextRating > 0
            ? `已为「${target.fileName}」标记 ${nextRating} 星`
            : `已清除「${target.fileName}」星级`
        );
      } catch (err) {
        onNotify(`保存星级失败：${err instanceof Error ? err.message : String(err)}`);
      }
    }
  }

  async function applySlotColorTag(slotIdx: number, colorTag: string): Promise<void> {
    const target = slots[slotIdx];
    if (!target?.path) return;
    const nextTag = target.colorTag === colorTag ? '' : colorTag;
    slots[slotIdx] = { ...target, colorTag: nextTag };
    metaByPath.set(target.path, { rating: target.rating, colorTag: nextTag });
    if (isTauriRuntime()) {
      try {
        await photoSetItemRatingTag(target.path, target.rating, nextTag);
        const label = COLOR_TAGS.find((c) => c.id === nextTag)?.label ?? '无标签';
        onNotify(`已将「${target.fileName}」设为${label}`);
      } catch (err) {
        onNotify(`保存颜色标签失败：${err instanceof Error ? err.message : String(err)}`);
      }
    }
  }

  function stepFocusedSlotSibling(delta: -1 | 1): void {
    if (siblings.length <= 1) return;
    const curPath = slots[focusedSlotIdx]?.path;
    const idx = siblings.findIndex((s) => s.path === curPath);
    const nextIdx =
      idx < 0
        ? 0
        : (idx + delta + siblings.length) % siblings.length;
    void assignPathToSlot(focusedSlotIdx, siblings[nextIdx].path);
  }

  function onCompareKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
      return;
    }
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;

    if (['1', '2', '3', '4', '5'].includes(e.key)) {
      e.preventDefault();
      void applySlotRating(focusedSlotIdx, Number(e.key));
      return;
    }
    if (e.key === '0') {
      e.preventDefault();
      void applySlotRating(focusedSlotIdx, 0);
      return;
    }
    if (e.key.toLowerCase() === 'l') {
      e.preventDefault();
      syncLocked = !syncLocked;
      return;
    }
    if (e.key === 'ArrowLeft') {
      e.preventDefault();
      stepFocusedSlotSibling(-1);
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      stepFocusedSlotSibling(1);
    }
  }

  onMount(() => {
    void (async () => {
      if (folderPath && isTauriRuntime()) {
        try {
          const scanned = await photoScanGalleryFolder(folderPath);
          for (const it of scanned.items) {
            metaByPath.set(it.path, { rating: it.rating, colorTag: it.colorTag });
          }
        } catch {
          // Non-fatal
        }
      }

      const ordered: string[] = [];
      if (activePath) ordered.push(activePath);
      const startIdx = activePath ? Math.max(0, siblings.findIndex((s) => s.path === activePath)) : 0;
      for (let offset = 0; offset < siblings.length && ordered.length < 4; offset++) {
        const candidate = siblings[(startIdx + offset) % siblings.length]?.path;
        if (candidate && !ordered.includes(candidate)) {
          ordered.push(candidate);
        }
      }
      if (ordered.length >= 4) paneCount = 4;
      else if (ordered.length === 3) paneCount = 3;
      else paneCount = 2;

      for (let i = 0; i < 4; i++) {
        if (ordered[i]) {
          await assignPathToSlot(i, ordered[i]);
        }
      }
    })();
  });
</script>

<div
  class="qc-scrim"
  role="dialog"
  aria-modal="true"
  aria-label="多图同步缩放平移选片对比工作台"
  tabindex="-1"
  use:modalFocus
  onkeydown={onCompareKeyDown}
>
  <header class="qc-topbar">
    <div class="qc-left">
      <Icon name="compare" size={16} />
      <strong>多图同屏联动选片台</strong>
      <div class="qc-layout-pills" role="group" aria-label="切换同屏对比格数">
        {#each [
          { count: 2, label: '双图并排 (2-Up)' },
          { count: 3, label: '三图同屏 (3-Up)' },
          { count: 4, label: '四图田字 (4-Up)' },
        ] as opt (opt.count)}
          <button
            type="button"
            class="qc-pill"
            class:active={paneCount === opt.count}
            aria-label={`切换为${opt.label}布局`}
            onclick={() => {
              paneCount = opt.count as CompareLayoutCount;
              if (focusedSlotIdx >= paneCount) focusedSlotIdx = 0;
            }}
          >
            {opt.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="qc-right">
      <button
        type="button"
        class="btn btn-sm"
        class:btn-primary={syncLocked}
        class:btn-secondary={!syncLocked}
        title="开启后滚轮缩放与拖拽平移全格同步联动；关闭或按住 Alt 可单独微调单张构图偏移 (快捷键 L)"
        aria-label={syncLocked ? '当前为同步联动缩放平移，点击切换为单格独立微调' : '当前为单格独立微调，点击恢复同步联动'}
        onclick={() => (syncLocked = !syncLocked)}
      >
        <Icon name={syncLocked ? 'lock' : 'unlock'} size={13} />
        {syncLocked ? '同步联动缩放平移 (L)' : '单格独立对齐微调 (L)'}
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary mono"
        aria-label="重置所有对比窗口为 100% 居中适应视图"
        onclick={resetAllZoomAndPan}
      >
        {Math.round(sharedZoom * 100)}% · 复位居中
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="切换所有对比窗口为 1:1 原始像素细节对比"
        onclick={() => {
          sharedZoom = 2.0;
          sharedPanX = 0;
          sharedPanY = 0;
        }}
      >
        200% 查焦点
      </button>

      <span class="qc-hint">快捷键：1–5 打星 · ←/→ 切换当前格候选图</span>

      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="退出多图选片对比工作台"
        onclick={onClose}
      >
        <Icon name="x" size={15} />
      </button>
    </div>
  </header>

  <div
    class="qc-grid"
    class:layout-2={paneCount === 2}
    class:layout-3={paneCount === 3}
    class:layout-4={paneCount === 4}
  >
    {#each slots.slice(0, paneCount) as slot, idx (slot.id)}
      {@const isFocused = focusedSlotIdx === idx}
      {@const totalZoom = sharedZoom * slot.deltaZoom}
      {@const totalPanX = sharedPanX + slot.deltaPanX}
      {@const totalPanY = sharedPanY + slot.deltaPanY}
      <section
        class="qc-pane"
        class:focused={isFocused}
        aria-label={`对比窗口 ${idx + 1}：${slot.fileName}`}
      >
        <div class="qc-pane-head">
          <span class="qc-slot-badge mono">#{idx + 1}</span>
          {#if siblings.length > 0}
            <select
              class="qc-file-select"
              value={slot.path}
              aria-label={`切换对比窗口 ${idx + 1} 的文件夹照片`}
              onchange={(e) => {
                focusedSlotIdx = idx;
                void assignPathToSlot(idx, (e.currentTarget as HTMLSelectElement).value);
              }}
            >
              {#if slot.path && !siblings.some((s) => s.path === slot.path)}
                <option value={slot.path}>{slot.fileName}</option>
              {/if}
              {#each siblings as sib (sib.path)}
                <option value={sib.path}>{sib.fileName}</option>
              {/each}
            </select>
          {:else}
            <span class="qc-pane-title">{slot.fileName}</span>
          {/if}

          <button
            type="button"
            class="qc-icon-btn"
            title="选择任意本地照片放入此对比格"
            aria-label={`为对比窗口 ${idx + 1} 选择本地照片`}
            onclick={() => void handlePickCustomSlotFile(idx)}
          >
            <Icon name="folder" size={12} />
          </button>

          {#if slot.path && onSelectWinner}
            <button
              type="button"
              class="qc-pick-btn"
              aria-label={`选定 ${slot.fileName} 并在主视图打开`}
              onclick={() => {
                onSelectWinner(slot.path);
                onClose();
              }}
            >
              选定此图
            </button>
          {/if}
        </div>

        <div
          class="qc-viewport"
          role="region"
          aria-label={`对比画面区域 ${idx + 1}`}
          onwheel={(e) => onPaneWheel(idx, e)}
          onpointerdown={(e) => onPanePointerDown(idx, e)}
          onpointermove={(e) => onPanePointerMove(idx, e)}
          onpointerup={onPanePointerUp}
          onpointercancel={onPanePointerUp}
          ondblclick={resetAllZoomAndPan}
        >
          {#if slot.loading}
            <div class="qc-empty">
              <Icon name="loader" size={20} />
              <span>正在解码高清画面…</span>
            </div>
          {:else if slot.imageUrl}
            <img
              src={slot.imageUrl}
              alt={slot.fileName}
              class="qc-img"
              draggable="false"
              onload={(e) => {
                const el = e.currentTarget as HTMLImageElement;
                if (el.naturalWidth > 0 && slot.width === 0) {
                  slots[idx] = { ...slots[idx], width: el.naturalWidth, height: el.naturalHeight };
                }
              }}
              style:transform={`translate3d(${Math.round(totalPanX)}px, ${Math.round(totalPanY)}px, 0) scale(${totalZoom})`}
            />
          {:else}
            <div class="qc-empty">
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label={`点击为对比窗口 ${idx + 1} 载入照片`}
                onclick={() => void handlePickCustomSlotFile(idx)}
              >
                <Icon name="plus" size={13} />
                选择对比照片
              </button>
            </div>
          {/if}
        </div>

        <footer class="qc-pane-foot">
          <div class="qc-stars" role="group" aria-label={`为窗口 ${idx + 1} 照片打星级`}>
            {#each [1, 2, 3, 4, 5] as star (star)}
              <button
                type="button"
                class="qc-star-btn"
                class:lit={slot.rating >= star}
                disabled={!slot.path}
                aria-label={`将窗口 ${idx + 1} 照片评为 ${star} 星`}
                onclick={() => {
                  focusedSlotIdx = idx;
                  void applySlotRating(idx, star);
                }}
              >
                ★
              </button>
            {/each}
          </div>

          <div class="qc-tags" role="group" aria-label={`为窗口 ${idx + 1} 照片标记颜色标签`}>
            {#each COLOR_TAGS.slice(1) as tag (tag.id)}
              <button
                type="button"
                class="qc-tag-dot"
                class:active={slot.colorTag === tag.id}
                disabled={!slot.path}
                title={tag.label}
                aria-label={`为窗口 ${idx + 1} 照片标记${tag.label}`}
                style:background={tag.hex}
                onclick={() => {
                  focusedSlotIdx = idx;
                  void applySlotColorTag(idx, tag.id);
                }}
              ></button>
            {/each}
          </div>

          {#if slot.width > 0 && slot.height > 0}
            <span class="qc-dim mono">{slot.width}×{slot.height}</span>
          {/if}
        </footer>
      </section>
    {/each}
  </div>
</div>

<style>
  .qc-scrim {
    position: fixed;
    inset: 0;
    z-index: 125;
    background: #090c12;
    color: #f8fafc;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .qc-topbar {
    min-height: 48px;
    padding: 6px 14px;
    background: #111622;
    border-bottom: 1px solid rgba(148, 163, 184, 0.18);
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }

  .qc-left,
  .qc-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .qc-layout-pills {
    display: inline-flex;
    padding: 2px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    gap: 2px;
  }

  .qc-pill {
    padding: 4px 10px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: #cbd5e1;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .qc-pill.active {
    background: var(--brand-primary, #3b82f6);
    color: #fff;
  }

  .qc-hint {
    font-size: 11.5px;
    color: #94a3b8;
  }

  .qc-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    gap: 6px;
    padding: 6px;
  }

  .qc-grid.layout-2 {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .qc-grid.layout-3 {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .qc-grid.layout-4 {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: repeat(2, minmax(0, 1fr));
  }

  .qc-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-radius: 10px;
    border: 1.5px solid rgba(148, 163, 184, 0.18);
    background: #0d111a;
    overflow: hidden;
  }

  .qc-pane.focused {
    border-color: #3b82f6;
    box-shadow: 0 0 0 1px rgba(59, 130, 246, 0.45);
  }

  .qc-pane-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    background: rgba(17, 24, 39, 0.92);
    border-bottom: 1px solid rgba(148, 163, 184, 0.14);
  }

  .qc-slot-badge {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(59, 130, 246, 0.22);
    color: #93c5fd;
  }

  .qc-file-select {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid rgba(148, 163, 184, 0.25);
    background: #161e2e;
    color: #f1f5f9;
    font-size: 12px;
  }

  .qc-pane-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }

  .qc-icon-btn {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid rgba(148, 163, 184, 0.22);
    background: rgba(255, 255, 255, 0.06);
    color: #e2e8f0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .qc-pick-btn {
    padding: 3px 8px;
    border-radius: 6px;
    border: none;
    background: rgba(16, 185, 129, 0.22);
    color: #6ee7b7;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }

  .qc-viewport {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    cursor: grab;
    user-select: none;
    touch-action: none;
  }

  .qc-viewport:active {
    cursor: grabbing;
  }

  .qc-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    transform-origin: center center;
    will-change: transform;
    pointer-events: none;
  }

  .qc-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: #94a3b8;
    font-size: 12px;
  }

  .qc-pane-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 10px;
    background: rgba(17, 24, 39, 0.92);
    border-top: 1px solid rgba(148, 163, 184, 0.14);
  }

  .qc-stars {
    display: inline-flex;
    gap: 2px;
  }

  .qc-star-btn {
    border: none;
    background: transparent;
    color: #475569;
    font-size: 15px;
    line-height: 1;
    padding: 2px;
    cursor: pointer;
  }

  .qc-star-btn.lit {
    color: #facc15;
  }

  .qc-tags {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .qc-tag-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    border: 1.5px solid rgba(255, 255, 255, 0.35);
    padding: 0;
    cursor: pointer;
    opacity: 0.55;
  }

  .qc-tag-dot.active {
    opacity: 1;
    transform: scale(1.22);
    box-shadow: 0 0 0 2px #fff;
  }

  .qc-dim {
    font-size: 11px;
    color: #94a3b8;
  }
</style>
