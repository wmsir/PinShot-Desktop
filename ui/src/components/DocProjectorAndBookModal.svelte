<script lang="ts">
  import Icon from './Icon.svelte';
  import { frameUrl, pickMultipleImagePaths, pickSaveFilePath } from '../lib/api';
  import {
    docAutoReorderBookPages,
    docPurifyBoardToPptx,
    type AutoReorderBookPagesResponse,
    type BoardSurfaceModeV17,
    type PurifyBoardToPptxResponse,
  } from '../lib/apiDocV17';

  interface Props {
    open: boolean;
    initialTab?: 'projector' | 'book';
    onClose: () => void;
    onApplySortedBookPages?: (sortedPaths: string[]) => void;
    onNotify?: (msg: string, isError?: boolean) => void;
  }

  let {
    open = false,
    initialTab = 'projector',
    onClose,
    onApplySortedBookPages,
    onNotify,
  }: Props = $props();

  let activeTab = $state<'projector' | 'book'>('projector');
  let busyMsg = $state('');
  let localError = $state('');

  // Projector / Whiteboard / Blackboard Auto-Purify -> Editable .pptx State
  let boardPaths = $state<string[]>([]);
  let boardMode = $state<BoardSurfaceModeV17>('auto');
  let preserveChalkColors = $state(true);
  let embedCleanBackground = $state(false);
  let runBoardOcr = $state(true);
  let boardTitle = $state('板书与投影净化演示文稿');
  let boardResult = $state<PurifyBoardToPptxResponse | null>(null);

  // Book Scan Printed Page-Number Auto-Reorder State
  let bookPaths = $state<string[]>([]);
  let reorderReport = $state<AutoReorderBookPagesResponse | null>(null);

  $effect(() => {
    if (open) {
      activeTab = initialTab;
      localError = '';
    }
  });

  function baseName(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  function modeLabel(mode: string): string {
    switch (mode) {
      case 'projectorScreen':
        return '投影幕布（已去摩尔纹）';
      case 'whiteboard':
        return '白板（已提亮去反光）';
      case 'blackboard':
        return '黑板（已反色护彩）';
      case 'greenboard':
        return '绿板（已反色护彩）';
      default:
        return '自动识别';
    }
  }

  function locationLabel(loc: string): string {
    const map: Record<string, string> = {
      top_left: '页眉左上',
      top_center: '页眉居中',
      top_right: '页眉右上',
      bottom_left: '页脚左下',
      bottom_center: '页脚居中',
      bottom_right: '页脚右下',
      none: '未检出',
    };
    return map[loc] ?? loc;
  }

  async function addBoardPhotos(): Promise<void> {
    const picked = await pickMultipleImagePaths('选择投影幕布、白板或黑板照片');
    if (picked.length === 0) return;
    const seen = new Set(boardPaths);
    boardPaths = [...boardPaths, ...picked.filter((p) => !seen.has(p))];
  }

  async function runBoardPurify(exportPptx: boolean): Promise<void> {
    if (boardPaths.length === 0) {
      localError = '请先添加至少 1 张投影幕布、白板或黑板照片';
      return;
    }
    let targetPath: string | null = null;
    if (exportPptx) {
      const cleanTitle = boardTitle.trim() || '板书与投影净化演示文稿';
      targetPath = await pickSaveFilePath(
        `${cleanTitle}.pptx`,
        '可编辑 PPT 演示文稿 (.pptx)',
        ['pptx']
      );
      if (!targetPath) return;
    }
    busyMsg = exportPptx
      ? `正在净化 ${boardPaths.length} 张板书/投影照片并生成可编辑 PPT…`
      : `正在自动校正梯形透视并净化 ${boardPaths.length} 张板书/投影画面…`;
    localError = '';
    try {
      const res = await docPurifyBoardToPptx({
        imagePaths: boardPaths,
        boardMode,
        preserveChalkColors,
        embedCleanBackground,
        runOcr: runBoardOcr,
        title: boardTitle.trim() || '板书与投影净化演示文稿',
        targetPath,
      });
      boardResult = res;
      if (res.savedPath) {
        onNotify?.(`已导出可编辑板书/投影 PPT（共 ${res.slideCount} 页）：${res.savedPath}`);
      } else {
        onNotify?.(`已完成 ${res.slideCount} 张画面透视拉直与底色净化预览`);
      }
    } catch (e) {
      localError = `净化处理失败：${String(e)}`;
    } finally {
      busyMsg = '';
    }
  }

  async function addBookScanPhotos(): Promise<void> {
    const picked = await pickMultipleImagePaths('批量选择乱序拍书扫描图片');
    if (picked.length === 0) return;
    const seen = new Set(bookPaths);
    bookPaths = [...bookPaths, ...picked.filter((p) => !seen.has(p))];
  }

  async function runBookPageAutoReorder(): Promise<void> {
    if (bookPaths.length < 2) {
      localError = '请至少选择 2 张拍书扫描页以执行印刷页码自动排序';
      return;
    }
    busyMsg = `正在扫描 ${bookPaths.length} 页页眉/页脚印刷页码并自动重排与缺页检测…`;
    localError = '';
    try {
      const res = await docAutoReorderBookPages(bookPaths);
      reorderReport = res;
      bookPaths = res.sortedPaths;
      onNotify?.(res.summary);
    } catch (e) {
      localError = `印刷页码排序失败：${String(e)}`;
    } finally {
      busyMsg = '';
    }
  }

  function applySortedPagesToStudio(): void {
    if (!reorderReport || reorderReport.sortedPaths.length === 0) return;
    onApplySortedBookPages?.(reorderReport.sortedPaths);
    onNotify?.(`已将排序后的 ${reorderReport.sortedPaths.length} 页送入批量文档导出队列`);
    onClose();
  }
</script>

{#if open}
  <div
    class="pb-modal-backdrop"
    role="presentation"
    onkeydown={(e) => {
      if (e.key === 'Escape' && !busyMsg) onClose();
    }}
  >
    <div
      class="card pb-modal-card"
      role="dialog"
      aria-modal="true"
      aria-label="投影白板黑板净化转 PPT 与拍书印刷页码自动排序工作台"
    >
      <header class="pb-head">
        <div class="pb-head-title">
          <Icon name="monitor" size={17} />
          <strong>投影 / 白板 / 黑板净化转可编辑 PPT &amp; 拍书印刷页码自动排序</strong>
        </div>
        <button
          type="button"
          class="btn-icon"
          aria-label="关闭投影净化与拍书排序窗口"
          disabled={Boolean(busyMsg)}
          onclick={onClose}
        >
          <Icon name="x" size={16} />
        </button>
      </header>

      <div class="pb-tabs" role="tablist" aria-label="功能模式切换">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'projector'}
          aria-label="切换到投影与白板黑板净化转可编辑 PPT"
          class={`btn btn-sm ${activeTab === 'projector' ? 'btn-primary' : 'btn-secondary'}`}
          onclick={() => (activeTab = 'projector')}
        >
          <Icon name="sparkles" size={13} />
          <span>投影 / 白板 / 黑板转可编辑 PPT</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'book'}
          aria-label="切换到拍书印刷页码自动排序与缺页提示"
          class={`btn btn-sm ${activeTab === 'book' ? 'btn-primary' : 'btn-secondary'}`}
          onclick={() => (activeTab = 'book')}
        >
          <Icon name="book-open" size={13} />
          <span>拍书印刷页码自动排序与缺页检测</span>
        </button>
      </div>

      {#if busyMsg}
        <div class="pb-banner pb-busy" role="status">
          <Icon name="loader" size={14} />
          <span>{busyMsg}</span>
        </div>
      {:else if localError}
        <div class="pb-banner pb-err" role="alert">
          <Icon name="alert-triangle" size={14} />
          <span>{localError}</span>
        </div>
      {/if}

      <div class="pb-body">
        {#if activeTab === 'projector'}
          <div class="pb-toolbar">
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="添加投影幕布、白板或黑板照片"
              onclick={addBoardPhotos}
            >
              <Icon name="plus" size={13} />
              <span>添加板书 / 投影照片 ({boardPaths.length})</span>
            </button>

            <select
              class="pb-select"
              aria-label="选择拍摄板面类型"
              bind:value={boardMode}
            >
              <option value="auto">自动识别板面类型</option>
              <option value="projectorScreen">投影幕布（自动去摩尔纹与梯形矫正）</option>
              <option value="whiteboard">白板（去反光、提亮纯白底色）</option>
              <option value="blackboard">黑板（白底反色 + 彩色粉笔保色）</option>
              <option value="greenboard">教学绿板（白底反色 + 彩色粉笔保色）</option>
            </select>

            <input
              type="text"
              class="pb-input"
              placeholder="导出 PPT 标题"
              aria-label="导出演示文稿标题"
              bind:value={boardTitle}
            />

            {#if boardPaths.length > 0}
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                aria-label="清空已选板书与投影照片"
                onclick={() => {
                  boardPaths = [];
                  boardResult = null;
                }}
              >
                清空
              </button>
            {/if}
          </div>

          <div class="pb-options-row">
            <label class="pb-check">
              <input
                type="checkbox"
                aria-label="黑板与绿板反色时保留彩色粉笔与马克笔色相"
                bind:checked={preserveChalkColors}
              />
              <span>反色时保留彩色粉笔/马克笔色相</span>
            </label>
            <label class="pb-check">
              <input
                type="checkbox"
                aria-label="自动识别文字并生成独立可编辑文本框"
                bind:checked={runBoardOcr}
              />
              <span>自动识字生成独立文本框</span>
            </label>
            <label class="pb-check">
              <input
                type="checkbox"
                aria-label="在幻灯片中保留净化后的整页底图"
                bind:checked={embedCleanBackground}
              />
              <span>叠加保留净化整图（不勾选则自动图文分离）</span>
            </label>

            <div class="pb-spacer"></div>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="预览净化后的板书与投影效果"
              disabled={boardPaths.length === 0 || Boolean(busyMsg)}
              onclick={() => runBoardPurify(false)}
            >
              <Icon name="eye" size={13} />
              <span>生成净化预览</span>
            </button>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="一键导出为可编辑 PPT 演示文稿"
              disabled={boardPaths.length === 0 || Boolean(busyMsg)}
              onclick={() => runBoardPurify(true)}
            >
              <Icon name="download" size={13} />
              <span>一键导出可编辑 .pptx</span>
            </button>
          </div>

          {#if boardPaths.length > 0 && !boardResult}
            <div class="pb-chip-list">
              {#each boardPaths as bp, idx (bp)}
                <span class="pb-chip mono" title={bp}>
                  <span>#{idx + 1} · {baseName(bp)}</span>
                  <button
                    type="button"
                    class="btn-icon"
                    aria-label={`移除第 ${idx + 1} 张板书照片`}
                    onclick={() => (boardPaths = boardPaths.filter((_, i) => i !== idx))}
                  >
                    <Icon name="x" size={11} />
                  </button>
                </span>
              {/each}
            </div>
          {/if}

          {#if boardResult && boardResult.previewFrames.length > 0}
            <div class="pb-preview-grid">
              {#each boardResult.previewFrames as item, idx (item.frameId)}
                <div class="pb-slide-card">
                  <div class="pb-slide-head">
                    <span class="mono">P{idx + 1}</span>
                    <span class="pb-mode-badge">{modeLabel(item.detectedMode)}</span>
                    <span class="pb-file-sub mono">{baseName(item.sourcePath)}</span>
                  </div>
                  <div class="pb-slide-img-box">
                    <img
                      src={frameUrl(item.frameId)}
                      alt={`净化后第 ${idx + 1} 页`}
                      draggable="false"
                    />
                  </div>
                </div>
              {/each}
            </div>
          {:else if boardPaths.length === 0}
            <div class="pb-empty">
              <Icon name="monitor" size={30} />
              <p>
                选择会议室斜拍的投影幕布、教室黑板/绿板或白板照片：自动框选边框透视拉直、消除投影摩尔纹、将深色黑板反色为洁白纸底并保留彩色粉笔笔迹，自动图文分离输出可编辑 .pptx 幻灯片。
              </p>
            </div>
          {/if}
        {:else}
          <div class="pb-toolbar">
            <button
              type="button"
              class="btn btn-primary btn-sm"
              aria-label="添加批量拍书扫描图片"
              onclick={addBookScanPhotos}
            >
              <Icon name="plus" size={13} />
              <span>添加乱序拍书页 ({bookPaths.length})</span>
            </button>

            <button
              type="button"
              class="btn btn-soft btn-sm"
              aria-label="自动识别印刷页码并执行重排与缺页检测"
              disabled={bookPaths.length < 2 || Boolean(busyMsg)}
              onclick={runBookPageAutoReorder}
            >
              <Icon name="sparkles" size={13} />
              <span>识别印刷页码并自动重排</span>
            </button>

            {#if reorderReport}
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="将排序后的书页送入批量导出队列"
                onclick={applySortedPagesToStudio}
              >
                <Icon name="check" size={13} />
                <span>应用此页序到批量导出队列</span>
              </button>
            {/if}

            {#if bookPaths.length > 0}
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                aria-label="清空拍书页列表"
                onclick={() => {
                  bookPaths = [];
                  reorderReport = null;
                }}
              >
                清空
              </button>
            {/if}
          </div>

          {#if reorderReport}
            <div class="pb-summary-box">
              <div class="pb-summary-main">{reorderReport.summary}</div>
              {#if reorderReport.missingArabicPages.length > 0 || reorderReport.missingRomanPages.length > 0}
                <div class="pb-missing-alert" role="status">
                  <Icon name="alert-triangle" size={14} />
                  <span>
                    缺页提示：
                    {#if reorderReport.missingRomanPages.length > 0}
                      前言罗马页缺失 {reorderReport.missingRomanPages.join('、')}；
                    {/if}
                    {#if reorderReport.missingArabicPages.length > 0}
                      正文缺失第 {reorderReport.missingArabicPages.join('、')} 页
                    {/if}
                  </span>
                </div>
              {/if}
            </div>

            <div class="pb-table-wrap">
              <table class="pb-table">
                <thead>
                  <tr>
                    <th>新页序</th>
                    <th>原序号</th>
                    <th>识别印刷页码</th>
                    <th>位置</th>
                    <th>文件名</th>
                  </tr>
                </thead>
                <tbody>
                  {#each reorderReport.sortedIndices as origIdx, newPos (origIdx)}
                    {@const ent = reorderReport.entries[origIdx]}
                    <tr>
                      <td class="mono">#{newPos + 1}</td>
                      <td class="mono">原 P{origIdx + 1}</td>
                      <td class="mono">
                        {#if ent && ent.pageNumber !== null}
                          <span class="pb-mode-badge">
                            {ent.series === 'roman' ? `罗马 ${ent.printedText}` : ent.printedText}
                          </span>
                        {:else}
                          <span class="pb-muted">未检出页码</span>
                        {/if}
                      </td>
                      <td>{ent ? locationLabel(ent.location) : '—'}</td>
                      <td class="mono">{ent ? ent.label : ''}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {:else if bookPaths.length > 0}
            <div class="pb-chip-list">
              {#each bookPaths as bp, idx (bp)}
                <span class="pb-chip mono" title={bp}>
                  <span>原 P{idx + 1} · {baseName(bp)}</span>
                  <button
                    type="button"
                    class="btn-icon"
                    aria-label={`移除第 ${idx + 1} 张书页`}
                    onclick={() => (bookPaths = bookPaths.filter((_, i) => i !== idx))}
                  >
                    <Icon name="x" size={11} />
                  </button>
                </span>
              {/each}
            </div>
          {:else}
            <div class="pb-empty">
              <Icon name="book-open" size={30} />
              <p>
                批量拖入或选择乱序拍摄的书籍页面：自动检测页眉/页脚四角印刷页码（支持阿拉伯数字 1–999、罗马前言页 i–xx、- 12 -、第 12 页等格式），自动按书页真顺序重排并智能提示漏拍缺页与重复页。
              </p>
            </div>
          {/if}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .pb-modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 82;
    background: rgba(15, 23, 42, 0.62);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }

  .pb-modal-card {
    width: min(980px, 95vw);
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
    overflow: hidden;
  }

  .pb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .pb-head-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    color: var(--text-primary);
  }

  .pb-tabs {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pb-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
  }

  .pb-busy {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .pb-err {
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .pb-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .pb-toolbar,
  .pb-options-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pb-spacer {
    flex: 1;
    min-width: 8px;
  }

  .pb-select,
  .pb-input {
    height: 30px;
    padding: 0 9px;
    border-radius: var(--radius-xs);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pb-check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pb-chip-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pb-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pb-preview-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 10px;
  }

  .pb-slide-card {
    padding: 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pb-slide-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
  }

  .pb-mode-badge {
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 11px;
    font-weight: 600;
  }

  .pb-file-sub {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
    text-align: right;
  }

  .pb-slide-img-box {
    width: 100%;
    height: 165px;
    background: #ffffff;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .pb-slide-img-box img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .pb-empty {
    padding: 34px 20px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-subtle);
    background: var(--bg-surface-subtle);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
    color: var(--text-muted);
    font-size: 12.5px;
    line-height: 1.6;
  }

  .pb-empty p {
    margin: 0;
    max-width: 640px;
  }

  .pb-summary-box {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12.5px;
  }

  .pb-summary-main {
    color: var(--text-primary);
    font-weight: 600;
  }

  .pb-missing-alert {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--radius-xs);
    background: var(--status-danger-bg);
    color: var(--status-danger);
    font-size: 12px;
    font-weight: 600;
  }

  .pb-table-wrap {
    overflow: auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .pb-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .pb-table th,
  .pb-table td {
    padding: 7px 10px;
    border-bottom: 1px solid var(--border-subtle);
    text-align: left;
  }

  .pb-table th {
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-weight: 600;
  }

  .pb-muted {
    color: var(--text-muted);
  }
</style>
