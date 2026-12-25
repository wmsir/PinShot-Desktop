<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { isTauriRuntime, pickSaveFilePath } from '../lib/api';

  export interface PrintPresetItem {
    id: string;
    label: string;
    sizeDesc: string;
    defaultCopies: number;
    defaultFit: 'cover' | 'contain';
  }

  export interface PrintSheetMetadata {
    presetId: string;
    presetLabel: string;
    sheetWidthPx: number;
    sheetHeightPx: number;
    dpi: number;
    cellWidthMm: number;
    cellHeightMm: number;
    placedCount: number;
  }

  export interface PrintSheetComposeResponse {
    frameId: string;
    pngDataUrl: string;
    metadata: PrintSheetMetadata;
    savedPdfPath: string | null;
  }

  interface Props {
    sourcePaths: string[];
    activeFrameId: string | null;
    defaultStem?: string;
    onClose: () => void;
    onTriggerSystemPrint: (sheetPngDataUrl: string) => void;
    onNotify: (message: string) => void;
  }

  let {
    sourcePaths,
    activeFrameId,
    defaultStem = 'PinShot_Print_300DPI',
    onClose,
    onTriggerSystemPrint,
    onNotify,
  }: Props = $props();

  const PRINT_PRESETS: PrintPresetItem[] = [
    { id: 'id_1in', label: '标准 1 寸证件照', sizeDesc: '25 × 35 mm · 默认 8 连排', defaultCopies: 8, defaultFit: 'cover' },
    { id: 'id_small_1in', label: '小 1 寸（驾照/社保）', sizeDesc: '22 × 32 mm · 默认 10 连排', defaultCopies: 10, defaultFit: 'cover' },
    { id: 'id_2in', label: '标准 2 寸证件照', sizeDesc: '35 × 49 mm · 默认 4 连排', defaultCopies: 4, defaultFit: 'cover' },
    { id: 'id_small_2in', label: '小 2 寸（护照/签证）', sizeDesc: '33 × 48 mm · 默认 4 连排', defaultCopies: 4, defaultFit: 'cover' },
    { id: 'photo_5in', label: '5 寸生活照', sizeDesc: '89 × 127 mm · A4 双联冲印', defaultCopies: 2, defaultFit: 'cover' },
    { id: 'photo_6in', label: '6 寸相册照', sizeDesc: '102 × 152 mm · A4 双联冲印', defaultCopies: 2, defaultFit: 'cover' },
    { id: 'a4_full', label: 'A4 满幅单图', sizeDesc: '210 × 297 mm · 高清整页', defaultCopies: 1, defaultFit: 'contain' },
    { id: 'grid_2x2', label: 'A4 四宫格 (2×2)', sizeDesc: '一页 4 张 · 电子发票/票据合印', defaultCopies: 1, defaultFit: 'contain' },
    { id: 'grid_3x3', label: 'A4 九宫格 (3×3)', sizeDesc: '一页 9 张 · 相册索引/取证排版', defaultCopies: 1, defaultFit: 'contain' },
  ];

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let presetId = $state('id_1in');
  let copiesPerPhoto = $state(8);
  let drawCropMarks = $state(true);
  let fitMode = $state<'cover' | 'contain'>('cover');
  let gapMm = $state(4);

  let previewUrl = $state('');
  let sheetMeta = $state<PrintSheetMetadata | null>(null);
  let composing = $state(false);
  let exportingPdf = $state(false);
  let errorMsg = $state('');
  let pressedOutside = false;
  let reqSeq = 0;

  async function refreshPrintSheet(): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++reqSeq;
    composing = true;
    errorMsg = '';
    try {
      const res = await invoke<PrintSheetComposeResponse>('photo_compose_print_sheet', {
        sourcePaths,
        frameId: activeFrameId,
        options: {
          presetId,
          copiesPerPhoto,
          drawCropMarks,
          fitMode,
          gapMm,
        },
        exportPdfPath: null,
      });
      if (seq !== reqSeq) return;
      previewUrl = res.pngDataUrl;
      sheetMeta = res.metadata;
    } catch (err) {
      if (seq === reqSeq) {
        errorMsg = err instanceof Error ? err.message : String(err);
      }
    } finally {
      if (seq === reqSeq) {
        composing = false;
      }
    }
  }

  function selectPreset(item: PrintPresetItem): void {
    presetId = item.id;
    copiesPerPhoto = item.defaultCopies;
    fitMode = item.defaultFit;
    void refreshPrintSheet();
  }

  async function handleExport300DpiPdf(): Promise<void> {
    if (exportingPdf || !isTauriRuntime()) return;
    const savePath = await pickSaveFilePath(`${defaultStem}_A4_300DPI.pdf`, '300 DPI 打印版 PDF', ['pdf']);
    if (!savePath) return;
    exportingPdf = true;
    errorMsg = '';
    try {
      const res = await invoke<PrintSheetComposeResponse>('photo_compose_print_sheet', {
        sourcePaths,
        frameId: activeFrameId,
        options: {
          presetId,
          copiesPerPhoto,
          drawCropMarks,
          fitMode,
          gapMm,
        },
        exportPdfPath: savePath,
      });
      previewUrl = res.pngDataUrl;
      sheetMeta = res.metadata;
      onNotify(`已导出 300 DPI 精准排版 PDF：${res.savedPdfPath ?? savePath}`);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      exportingPdf = false;
    }
  }

  function handleSystemPrint(): void {
    if (!previewUrl) return;
    onTriggerSystemPrint(previewUrl);
  }

  function isPointerOutside(e: PointerEvent, dlg: HTMLDialogElement): boolean {
    const r = dlg.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  }

  $effect(() => {
    const dlg = dialogEl;
    if (dlg && !dlg.open) {
      dlg.showModal();
    }
    if (sourcePaths.length > 1 && presetId === 'id_1in') {
      presetId = sourcePaths.length > 4 ? 'grid_3x3' : 'grid_2x2';
      copiesPerPhoto = 1;
      fitMode = 'contain';
    }
    void refreshPrintSheet();
  });
</script>

<dialog
  bind:this={dialogEl}
  class="pr-dialog"
  aria-labelledby="pr-dialog-title"
  onclose={() => onClose()}
  onpointerdown={(e) => {
    if (dialogEl) pressedOutside = isPointerOutside(e, dialogEl);
  }}
  onpointerup={(e) => {
    if (dialogEl && pressedOutside && isPointerOutside(e, dialogEl)) {
      dialogEl.close();
    }
    pressedOutside = false;
  }}
>
  <div class="pr-layout">
    <!-- Left Settings Column -->
    <div class="pr-controls">
      <header class="pr-head">
        <div>
          <h1 id="pr-dialog-title">300 DPI 多尺寸照片与证件照排版打印</h1>
          <p class="pr-sub">标准 A4 画幅（2480 × 3508 像素 · 300 DPI 物理毫米级冲印精度）</p>
        </div>
        <button
          type="button"
          class="btn btn-sm btn-ghost"
          aria-label="关闭打印排版窗口"
          onclick={() => dialogEl?.close()}
        >
          <Icon name="x" size={15} />
        </button>
      </header>

      {#if errorMsg}
        <div class="pr-alert" role="status">
          <Icon name="alert-triangle" size={14} />
          <span>{errorMsg}</span>
        </div>
      {/if}

      <div class="pr-preset-grid">
        {#each PRINT_PRESETS as item (item.id)}
          <button
            type="button"
            class="pr-preset-card"
            class:active={presetId === item.id}
            onclick={() => selectPreset(item)}
          >
            <strong>{item.label}</strong>
            <span>{item.sizeDesc}</span>
          </button>
        {/each}
      </div>

      <div class="pr-options-row">
        {#if presetId !== 'a4_full' && presetId !== 'grid_2x2' && presetId !== 'grid_3x3'}
          <label class="pr-field">
            <span>单图连排份数</span>
            <input
              type="number"
              min="1"
              max="16"
              bind:value={copiesPerPhoto}
              onchange={() => void refreshPrintSheet()}
            />
          </label>
        {/if}

        <label class="pr-field">
          <span>间距 (mm)</span>
          <input
            type="number"
            min="1"
            max="18"
            step="1"
            bind:value={gapMm}
            onchange={() => void refreshPrintSheet()}
          />
        </label>

        <label class="pr-field">
          <span>画面适配方式</span>
          <select bind:value={fitMode} onchange={() => void refreshPrintSheet()}>
            <option value="cover">居中裁切铺满（适合证件照/生活照）</option>
            <option value="contain">完整保留全图（适合发票/文档）</option>
          </select>
        </label>
      </div>

      <label class="pr-check">
        <input
          type="checkbox"
          bind:checked={drawCropMarks}
          onchange={() => void refreshPrintSheet()}
        />
        <span>在每张照片四角绘制精细裁切辅助角线</span>
      </label>

      <footer class="pr-actions">
        <button
          type="button"
          class="btn btn-secondary"
          onclick={() => dialogEl?.close()}
        >
          取消
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          disabled={exportingPdf || composing}
          onclick={() => void handleExport300DpiPdf()}
        >
          <Icon name={exportingPdf ? 'loader' : 'download'} size={14} />
          导出 300 DPI PDF
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!previewUrl || composing}
          onclick={handleSystemPrint}
        >
          <Icon name="file-text" size={14} />
          立即调用打印机
        </button>
      </footer>
    </div>

    <!-- Right A4 Live Preview Sheet -->
    <div class="pr-preview-pane">
      <div class="pr-sheet-meta mono">
        {#if sheetMeta}
          <span>{sheetMeta.presetLabel}</span>
          <span>已排 {sheetMeta.placedCount} 张 · 单格 {sheetMeta.cellWidthMm}×{sheetMeta.cellHeightMm} mm</span>
        {:else}
          <span>A4 · 210 × 297 mm · 300 DPI</span>
        {/if}
      </div>

      <div class="pr-paper-stage">
        {#if composing}
          <div class="pr-loading-badge">
            <Icon name="loader" size={16} />
            <span>正在生成 300 DPI 印前版面…</span>
          </div>
        {/if}
        {#if previewUrl}
          <img src={previewUrl} alt="A4 300 DPI 打印排版实时预览" class="pr-paper-img" />
        {/if}
      </div>
    </div>
  </div>
</dialog>

<style>
  .pr-dialog {
    border: 1px solid var(--border-subtle);
    border-radius: 16px;
    padding: 0;
    width: min(940px, 95vw);
    max-height: 90vh;
    background: var(--bg-card);
    color: var(--text-primary);
    box-shadow: var(--shadow-lg);
  }

  .pr-dialog:modal {
    overscroll-behavior: contain;
  }

  .pr-dialog::backdrop {
    background: rgba(15, 23, 42, 0.62);
    backdrop-filter: blur(4px);
    overflow: hidden;
    overscroll-behavior: contain;
  }

  .pr-layout {
    display: grid;
    grid-template-columns: 1.25fr 0.95fr;
    max-height: 90vh;
    overflow: hidden;
  }

  .pr-controls {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 13px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .pr-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .pr-head h1 {
    margin: 0;
    font-size: 15.5px;
    font-weight: 700;
  }

  .pr-sub {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .pr-alert {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--status-warning-bg);
    color: var(--status-warning);
    font-size: 12px;
  }

  .pr-preset-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 7px;
  }

  .pr-preset-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    padding: 8px 9px;
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    cursor: pointer;
    text-align: left;
  }

  .pr-preset-card strong {
    font-size: 12px;
  }

  .pr-preset-card span {
    font-size: 10.5px;
    color: var(--text-muted);
    line-height: 1.3;
  }

  .pr-preset-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .pr-preset-card.active strong {
    color: var(--brand-text);
  }

  .pr-options-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .pr-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-secondary);
    flex: 1 1 110px;
  }

  .pr-field input,
  .pr-field select {
    height: 32px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pr-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    cursor: pointer;
  }

  .pr-actions {
    margin-top: auto;
    padding-top: 8px;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pr-preview-pane {
    background: #1e293b;
    color: #e2e8f0;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    border-inline-start: 1px solid var(--border-subtle);
  }

  .pr-sheet-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    color: #cbd5e1;
  }

  .pr-paper-stage {
    position: relative;
    flex: 1;
    min-height: 340px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .pr-paper-img {
    max-width: 100%;
    max-height: 74vh;
    object-fit: contain;
    border-radius: 4px;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.45);
    background: #ffffff;
  }

  .pr-loading-badge {
    position: absolute;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 7px 13px;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.9);
    color: #f8fafc;
    font-size: 12px;
  }

  @media (max-width: 760px) {
    .pr-layout {
      grid-template-columns: 1fr;
    }
    .pr-preset-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
