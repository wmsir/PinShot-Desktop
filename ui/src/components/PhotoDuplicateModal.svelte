<script lang="ts">
  import Icon from './Icon.svelte';
  import {
    photoFindDuplicatesInFolder,
    photoThumbUrl,
    photoTrashFile,
  } from '../lib/api';
  import { modalFocus } from '../lib/uiUtils';
  import { formatFileSize, type PhotoDuplicateScanResult } from '../lib/types';

  interface Props {
    folderPath: string;
    onClose: () => void;
    onOpenPhoto: (path: string) => void;
    onCleaned: (removedCount: number) => void;
  }

  let { folderPath, onClose, onOpenPhoto, onCleaned }: Props = $props();

  let maxHamming = $state(6);
  let scanning = $state(false);
  let cleaning = $state(false);
  let errorMsg = $state('');
  let scanResult = $state<PhotoDuplicateScanResult | null>(null);
  let selectedToTrash = $state<string[]>([]);

  const selectedSet = $derived(new Set(selectedToTrash));

  async function runScan(): Promise<void> {
    if (!folderPath) return;
    scanning = true;
    errorMsg = '';
    scanResult = null;
    selectedToTrash = [];
    try {
      const res = await photoFindDuplicatesInFolder(folderPath, maxHamming);
      scanResult = res;
      // Pre-select non-recommended lower-resolution copies for 1-click cleanup
      const autoPick: string[] = [];
      for (const g of res.duplicateGroups) {
        for (const it of g.items) {
          if (!it.recommendedKeep) autoPick.push(it.path);
        }
      }
      selectedToTrash = autoPick;
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      scanning = false;
    }
  }

  $effect(() => {
    if (folderPath) {
      void runScan();
    }
  });

  function toggleTrashItem(path: string): void {
    selectedToTrash = selectedSet.has(path)
      ? selectedToTrash.filter((p) => p !== path)
      : [...selectedToTrash, path];
  }

  async function handleTrashSelected(): Promise<void> {
    if (selectedToTrash.length === 0 || cleaning) return;
    cleaning = true;
    errorMsg = '';
    let removed = 0;
    try {
      for (const p of selectedToTrash) {
        try {
          await photoTrashFile(p);
          removed += 1;
        } catch {
          // Continue moving remaining duplicates
        }
      }
      onCleaned(removed);
      await runScan();
    } finally {
      cleaning = false;
    }
  }
</script>

<div
  class="pd-backdrop"
  role="dialog"
  aria-modal="true"
  aria-label="相似与重复图片智能清理"
  tabindex="-1"
  use:modalFocus
  onclick={(e) => {
    if (e.target === e.currentTarget && !scanning && !cleaning) onClose();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && !scanning && !cleaning) onClose();
  }}
>
  <div class="pd-modal card">
    <header class="pd-head">
      <div class="pd-head-title">
        <Icon name="layers" size={17} />
        <div>
          <h2>相似 / 重复图片清理</h2>
          <p>自动比对当前目录完全相同与视觉高度相似照片，默认保留最高分辨率原图，其余安全移入系统回收站</p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        disabled={cleaning}
        aria-label="关闭相似图清理弹窗"
        onclick={onClose}
      >
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="pd-controls">
      <label class="pd-sens">
        <span>匹配模式：</span>
        <select
          bind:value={maxHamming}
          disabled={scanning || cleaning}
          aria-label="选择相似图片查重灵敏度"
          onchange={() => void runScan()}
        >
          <option value={0}>仅完全相同文件（100% 精确）</option>
          <option value={4}>严格相似（推荐）</option>
          <option value={6}>均衡相似（含缩略与轻微压缩图）</option>
          <option value={10}>宽松相似（连拍与相近构图）</option>
        </select>
      </label>

      {#if scanResult}
        <div class="pd-summary mono">
          已扫描 {scanResult.scannedCount} 张 · 发现 {scanResult.duplicateGroups.length} 组重复
          {#if scanResult.reclaimableBytes > 0}
            · 可释放约 {formatFileSize(scanResult.reclaimableBytes)}
          {/if}
        </div>
      {/if}

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={scanning || cleaning}
        aria-label="重新扫描当前文件夹重复图片"
        onclick={() => void runScan()}
      >
        <Icon name="refresh" size={13} />
        重新扫描
      </button>
    </div>

    <div class="pd-body">
      {#if scanning}
        <div class="pd-state">
          <Icon name="loader" size={24} />
          <strong>正在高速比对当前目录图片指纹…</strong>
          <span>最多扫描当前文件夹前 180 张图片，全程本机离线计算</span>
        </div>
      {:else if errorMsg}
        <div class="pd-state pd-err">
          <Icon name="alert-triangle" size={22} />
          <strong>{errorMsg}</strong>
        </div>
      {:else if !scanResult || scanResult.duplicateGroups.length === 0}
        <div class="pd-state">
          <Icon name="check" size={26} />
          <strong>当前目录非常整洁，未发现重复或相似图片</strong>
          <span>可以尝试调宽匹配灵敏度，或切换到其他相册文件夹</span>
        </div>
      {:else}
        <div class="pd-groups">
          {#each scanResult.duplicateGroups as group, gi (group.groupId)}
            <section class="pd-group">
              <div class="pd-group-head">
                <strong>第 {gi + 1} 组（{group.items.length} 张）</strong>
                <span class="pd-badge" class:exact={group.exactMatch}>
                  {group.exactMatch ? '完全相同' : `相似度 ${group.similarityPct}%`}
                </span>
              </div>
              <div class="pd-items">
                {#each group.items as item (item.path)}
                  {@const checked = selectedSet.has(item.path)}
                  <div class="pd-item" class:keep={item.recommendedKeep} class:marked={checked}>
                    <button
                      type="button"
                      class="pd-thumb-btn"
                      title="点击预览该图片"
                      aria-label={`预览图片 ${item.fileName}`}
                      onclick={() => {
                        onOpenPhoto(item.path);
                        onClose();
                      }}
                    >
                      <img
                        src={photoThumbUrl(item.thumbToken)}
                        alt={item.fileName}
                        loading="lazy"
                        decoding="async"
                      />
                    </button>
                    <div class="pd-item-meta">
                      <div class="pd-item-name" title={item.fileName}>{item.fileName}</div>
                      <div class="pd-item-sub mono">
                        {item.width}×{item.height} · {formatFileSize(item.fileSizeBytes)}
                      </div>
                      <label class="pd-item-check">
                        <input
                          type="checkbox"
                          checked={checked}
                          aria-label={`勾选清理 ${item.fileName}`}
                          onchange={() => toggleTrashItem(item.path)}
                        />
                        <span>{item.recommendedKeep ? '推荐保留（高清原图）' : '勾选移入回收站'}</span>
                      </label>
                    </div>
                  </div>
                {/each}
              </div>
            </section>
          {/each}
        </div>
      {/if}
    </div>

    <footer class="pd-foot">
      <span class="pd-foot-tip">所有清理均安全移入系统回收站，误删可随时还原</span>
      <div class="pd-foot-acts">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={cleaning}
          aria-label="关闭窗口"
          onclick={onClose}
        >
          关闭
        </button>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={scanning || cleaning || selectedToTrash.length === 0}
          aria-label="将已勾选的重复图片安全移入系统回收站"
          onclick={handleTrashSelected}
        >
          <Icon name="trash" size={13} />
          {cleaning ? '正在清理…' : `移入回收站 (${selectedToTrash.length})`}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .pd-backdrop {
    position: fixed;
    inset: 0;
    z-index: 65;
    background: rgba(2, 6, 23, 0.72);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .pd-modal {
    width: min(880px, 95vw);
    max-height: 86vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
  }

  .pd-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pd-head-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .pd-head-title h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }

  .pd-head-title p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .pd-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 18px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-elevated);
  }

  .pd-sens {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
  }

  .pd-sens select {
    padding: 5px 10px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pd-summary {
    margin-left: auto;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pd-body {
    flex: 1;
    min-height: 220px;
    overflow-y: auto;
    padding: 16px 18px;
  }

  .pd-state {
    min-height: 220px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    text-align: center;
    color: var(--text-secondary);
  }

  .pd-state span {
    font-size: 12px;
    color: var(--text-muted);
  }

  .pd-err {
    color: var(--status-danger);
  }

  .pd-groups {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pd-group {
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    padding: 12px;
    background: var(--bg-canvas);
  }

  .pd-group-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
    font-size: 12.5px;
  }

  .pd-badge {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(59, 130, 246, 0.16);
    color: var(--brand-text);
  }

  .pd-badge.exact {
    background: rgba(245, 158, 11, 0.18);
    color: #fbbf24;
  }

  .pd-items {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 10px;
  }

  .pd-item {
    display: flex;
    gap: 10px;
    padding: 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .pd-item.keep {
    border-color: rgba(16, 185, 129, 0.45);
  }

  .pd-item.marked {
    border-color: rgba(239, 68, 68, 0.5);
    background: rgba(239, 68, 68, 0.06);
  }

  .pd-thumb-btn {
    width: 68px;
    height: 68px;
    flex: none;
    padding: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    overflow: hidden;
    background: #0b0e14;
    cursor: pointer;
  }

  .pd-thumb-btn img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .pd-item-meta {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pd-item-name {
    font-size: 12px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pd-item-sub {
    font-size: 11px;
    color: var(--text-muted);
  }

  .pd-item-check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    color: var(--text-secondary);
    cursor: pointer;
    margin-top: auto;
  }

  .pd-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 18px;
    border-top: 1px solid var(--border-subtle);
    background: var(--bg-elevated);
  }

  .pd-foot-tip {
    font-size: 12px;
    color: var(--text-muted);
  }

  .pd-foot-acts {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
