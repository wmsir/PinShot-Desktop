<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import {
    docAutoDetectQuad,
    docComposeIdCardA4,
    docCopyFrameToClipboard,
    docExportDocx,
    docExportEncryptedPdf,
    docExportPptx,
    docSaveFrameToFile,
    docScanEnhanceFile,
    frameUrl,
    isTauriRuntime,
    pickLocalImagePath,
    pickMultipleImagePaths,
    pickSaveFilePath,
    pinFrame,
  } from '../lib/api';

  export interface DocPoint {
    x: number;
    y: number;
  }

  export interface DocQuad {
    tl: DocPoint;
    tr: DocPoint;
    br: DocPoint;
    bl: DocPoint;
  }

  export type DocScanFilter =
    | 'original'
    | 'brightDoc'
    | 'shadowRemove'
    | 'highContrastBw'
    | 'grayscale'
    | 'inkSaver'
    | 'eraseHandwriting'
    | 'eraseBlueRedInk';

  export type IdCardLayoutKind =
    | 'idCard'
    | 'passport'
    | 'driverLicense'
    | 'householdBook';

  export type DocSaveFormat = 'png' | 'jpg' | 'pdf' | 'pptx' | 'docx';

  export interface DocFrameResult {
    frameId: string;
    width: number;
    height: number;
  }

  type SubTab = 'scan' | 'idcard' | 'convert';
  type CornerKey = 'tl' | 'tr' | 'br' | 'bl';

  interface Props {
    active?: boolean;
    onNotify?: (msg: string) => void;
  }

  let { active = true, onNotify }: Props = $props();

  const FULL_QUAD: DocQuad = {
    tl: { x: 0, y: 0 },
    tr: { x: 1, y: 0 },
    br: { x: 1, y: 1 },
    bl: { x: 0, y: 1 },
  };

  const SCAN_FILTERS: ReadonlyArray<{ id: DocScanFilter; label: string; hint: string }> = [
    { id: 'original', label: '原图', hint: '保留原始色彩与细节' },
    { id: 'brightDoc', label: '文档增亮', hint: '自动提亮与文字锐化' },
    { id: 'shadowRemove', label: '强力去阴影', hint: '消除拍摄阴影并还原洁白纸底' },
    { id: 'highContrastBw', label: '黑白高清', hint: '高对比黑白文档，适合打印归档' },
    { id: 'grayscale', label: '灰度', hint: '均衡明暗的专业灰阶扫描' },
    { id: 'inkSaver', label: '省墨', hint: '纯白纸底与柔和字迹，大幅节省打印耗材' },
    { id: 'eraseHandwriting', label: '试卷去手写', hint: '擦除彩笔与铅笔手写笔迹，还原空白打印题面' },
    { id: 'eraseBlueRedInk', label: '仅去蓝红笔迹', hint: '精准去除蓝红批改笔迹，保留黑色印刷文字' },
  ];

  const ID_TEMPLATES: ReadonlyArray<{ id: IdCardLayoutKind; label: string; ratioHint: string }> = [
    { id: 'idCard', label: '身份证', ratioHint: '85.6 × 54 mm' },
    { id: 'passport', label: '护照', ratioHint: '125 × 88 mm' },
    { id: 'driverLicense', label: '驾驶证', ratioHint: '88 × 60 mm' },
    { id: 'householdBook', label: '户口本', ratioHint: '143 × 105 mm' },
  ];

  const WATERMARK_PRESETS: readonly string[] = [
    '仅供办理业务使用，他用无效',
    '仅供核验留存，严禁转作他用',
    '内部资料 · 严禁外传',
  ];

  let subTab = $state<SubTab>('scan');
  let statusText = $state('');
  let errorText = $state('');
  let busyMessage = $state('');
  let dragOver = $state(false);

  // Sub-tab 1: Smart Scan & Exam Handwriting Removal
  let scanSourcePath = $state('');
  let scanOrigFrame = $state<DocFrameResult | null>(null);
  let scanResultFrame = $state<DocFrameResult | null>(null);
  let scanQuad = $state<DocQuad>({
    tl: { x: 0.05, y: 0.05 },
    tr: { x: 0.95, y: 0.05 },
    br: { x: 0.95, y: 0.95 },
    bl: { x: 0.05, y: 0.95 },
  });
  let scanFilter = $state<DocScanFilter>('shadowRemove');
  let scanViewMode = $state<'split' | 'quad' | 'result'>('split');
  let scanPdfPassword = $state('');
  let showScanPwd = $state(false);
  let draggingCorner = $state<CornerKey | null>(null);
  let quadStageEl = $state<HTMLDivElement | null>(null);
  let quadImgEl = $state<HTMLImageElement | null>(null);
  let imgBox = $state({ left: 0, top: 0, width: 1, height: 1 });

  // Sub-tab 2: ID Card 1:1 A4 Layout
  let idFrontPath = $state('');
  let idBackPath = $state('');
  let idLayoutKind = $state<IdCardLayoutKind>('idCard');
  let idWatermark = $state('仅供办理业务使用，他用无效');
  let idResultFrame = $state<DocFrameResult | null>(null);

  // Sub-tab 3: Batch Convert to Word / PPT / Encrypted PDF
  let batchPaths = $state<string[]>([]);
  let batchTitle = $state('扫描文档汇总');
  let batchRunOcr = $state(true);
  let batchPdfPassword = $state('');
  let showBatchPwd = $state(false);

  const activeFilterMeta = $derived(
    SCAN_FILTERS.find((f) => f.id === scanFilter) ?? SCAN_FILTERS[2]
  );

  const quadPolygonPoints = $derived.by(() => {
    const { left, top, width, height } = imgBox;
    const pts = [scanQuad.tl, scanQuad.tr, scanQuad.br, scanQuad.bl].map(
      (p) => `${(left + p.x * width).toFixed(1)},${(top + p.y * height).toFixed(1)}`
    );
    return pts.join(' ');
  });

  let unlistenDragDrop: (() => void) | null = null;
  let disposed = false;

  function notify(msg: string, isError = false): void {
    if (isError) {
      errorText = msg;
      statusText = '';
    } else {
      statusText = msg;
      errorText = '';
    }
    onNotify?.(msg);
  }

  function fileBaseName(path: string): string {
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

  function timestampTag(): string {
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}_${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
  }

  function cloneQuad(q: DocQuad): DocQuad {
    return {
      tl: { x: q.tl.x, y: q.tl.y },
      tr: { x: q.tr.x, y: q.tr.y },
      br: { x: q.br.x, y: q.br.y },
      bl: { x: q.bl.x, y: q.bl.y },
    };
  }

  function updateQuadImageBounds(): void {
    if (!quadStageEl || !quadImgEl) return;
    const stageRect = quadStageEl.getBoundingClientRect();
    const imgRect = quadImgEl.getBoundingClientRect();
    if (imgRect.width > 2 && imgRect.height > 2) {
      imgBox = {
        left: imgRect.left - stageRect.left,
        top: imgRect.top - stageRect.top,
        width: imgRect.width,
        height: imgRect.height,
      };
    }
  }

  function isLikelyImagePath(p: string): boolean {
    return /\.(png|jpe?g|webp|bmp|gif|tiff?|heic|heif|avif)$/i.test(p.trim());
  }

  async function handleDroppedPaths(paths: string[]): Promise<void> {
    const images = paths.filter(isLikelyImagePath);
    if (images.length === 0) {
      notify('请拖入常见图片文件（JPG / PNG / WebP / BMP / HEIC 等）', true);
      return;
    }
    if (subTab === 'scan') {
      await loadScanSourceImage(images[0]);
    } else if (subTab === 'idcard') {
      if (!idFrontPath) {
        idFrontPath = images[0];
        if (images.length > 1) idBackPath = images[1];
      } else {
        idBackPath = images[0];
      }
      await composeIdCardPreview();
    } else {
      const existing = new Set(batchPaths);
      const next = [...batchPaths];
      for (const p of images) {
        if (!existing.has(p)) {
          existing.add(p);
          next.push(p);
        }
      }
      batchPaths = next;
      notify(`已添加 ${images.length} 张图片，当前共 ${batchPaths.length} 页`);
    }
  }

  onMount(() => {
    const onResize = () => updateQuadImageBounds();
    window.addEventListener('resize', onResize);

    if (isTauriRuntime()) {
      void getCurrentWindow()
        .onDragDropEvent((event) => {
          if (disposed || !active) {
            dragOver = false;
            return;
          }
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            dragOver = true;
          } else if (event.payload.type === 'leave') {
            dragOver = false;
          } else if (event.payload.type === 'drop') {
            dragOver = false;
            if (event.payload.paths && event.payload.paths.length > 0) {
              void handleDroppedPaths(event.payload.paths);
            }
          }
        })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenDragDrop = fn;
          }
        })
        .catch(() => {});
    }

    return () => {
      window.removeEventListener('resize', onResize);
    };
  });

  onDestroy(() => {
    disposed = true;
    unlistenDragDrop?.();
    unlistenDragDrop = null;
  });

  // =========================================================================
  // Sub-tab 1: Smart Scan & Exam Handwriting Removal Logic
  // =========================================================================

  async function pickScanImage(): Promise<void> {
    const picked = await pickLocalImagePath('选择要扫描或擦除手写笔迹的文档照片');
    if (picked) {
      await loadScanSourceImage(picked);
    }
  }

  async function loadScanSourceImage(path: string): Promise<void> {
    scanSourcePath = path;
    busyMessage = '正在载入原图并自动检测文档四角边缘…';
    errorText = '';
    try {
      const [detected, origFrame] = await Promise.all([
        docAutoDetectQuad(path),
        docScanEnhanceFile(path, FULL_QUAD, 'original'),
      ]);
      scanQuad = cloneQuad(detected);
      scanOrigFrame = origFrame;
      const enhanced = await docScanEnhanceFile(path, scanQuad, scanFilter);
      scanResultFrame = enhanced;
      notify(`已自动定位文档边界并应用「${activeFilterMeta.label}」`);
      requestAnimationFrame(() => updateQuadImageBounds());
    } catch (e) {
      notify(`载入文档图片失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function reDetectQuad(): Promise<void> {
    if (!scanSourcePath) return;
    busyMessage = '正在重新检测文档边缘…';
    try {
      const detected = await docAutoDetectQuad(scanSourcePath);
      scanQuad = cloneQuad(detected);
      await applyScanEnhancement();
      notify('已重新自动寻边并更新结果');
    } catch (e) {
      notify(`自动寻边失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function resetFullQuad(): Promise<void> {
    scanQuad = cloneQuad(FULL_QUAD);
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  async function selectScanFilter(filterId: DocScanFilter): Promise<void> {
    scanFilter = filterId;
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  async function applyScanEnhancement(): Promise<void> {
    if (!scanSourcePath) return;
    const meta = SCAN_FILTERS.find((f) => f.id === scanFilter);
    busyMessage = `正在执行透视矫正与「${meta?.label ?? '文档增强'}」…`;
    try {
      const enhanced = await docScanEnhanceFile(scanSourcePath, scanQuad, scanFilter);
      scanResultFrame = enhanced;
    } catch (e) {
      notify(`文档扫描处理失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  function startCornerDrag(corner: CornerKey, e: PointerEvent): void {
    e.preventDefault();
    e.stopPropagation();
    updateQuadImageBounds();
    draggingCorner = corner;
    (e.currentTarget as HTMLElement | null)?.setPointerCapture?.(e.pointerId);
  }

  function moveCornerDrag(e: PointerEvent): void {
    if (!draggingCorner || !quadStageEl) return;
    const stageRect = quadStageEl.getBoundingClientRect();
    const relX = e.clientX - stageRect.left - imgBox.left;
    const relY = e.clientY - stageRect.top - imgBox.top;
    const nx = Math.max(0, Math.min(1, relX / Math.max(1, imgBox.width)));
    const ny = Math.max(0, Math.min(1, relY / Math.max(1, imgBox.height)));
    scanQuad = {
      ...scanQuad,
      [draggingCorner]: { x: nx, y: ny },
    };
  }

  async function endCornerDrag(): Promise<void> {
    if (!draggingCorner) return;
    draggingCorner = null;
    if (scanSourcePath) {
      await applyScanEnhancement();
    }
  }

  async function copyFrameResult(frame: DocFrameResult | null): Promise<void> {
    if (!frame) return;
    try {
      await docCopyFrameToClipboard(frame.frameId);
      notify('已将文档成片复制到系统剪贴板');
    } catch (e) {
      notify(`复制失败：${String(e)}`, true);
    }
  }

  async function pinFrameResult(frame: DocFrameResult | null): Promise<void> {
    if (!frame) return;
    try {
      await pinFrame(frame.frameId);
      notify('已将文档贴图置顶到桌面');
    } catch (e) {
      notify(`贴图置顶失败：${String(e)}`, true);
    }
  }

  async function saveFrameAs(
    frame: DocFrameResult | null,
    format: DocSaveFormat,
    baseLabel: string,
    password = ''
  ): Promise<void> {
    if (!frame) return;
    const filterNames: Record<DocSaveFormat, string> = {
      png: 'PNG 高清图片',
      jpg: 'JPG 图像',
      pdf: 'PDF 文档',
      docx: 'Word 文档 (.docx)',
      pptx: 'PPT 演示文稿 (.pptx)',
    };
    const defaultName = `${baseLabel}_${timestampTag()}.${format}`;
    const targetPath = await pickSaveFilePath(defaultName, filterNames[format], [format]);
    if (!targetPath) return;

    busyMessage = `正在导出 ${format.toUpperCase()} 文件…`;
    try {
      const saved = await docSaveFrameToFile(frame.frameId, format, password, targetPath);
      const pwdHint = format === 'pdf' && password.trim().length > 0 ? '（已启用打开密码保护）' : '';
      notify(`已保存${pwdHint}：${saved}`);
    } catch (e) {
      notify(`保存 ${format.toUpperCase()} 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  // =========================================================================
  // Sub-tab 2: ID Card 1:1 A4 Layout Logic
  // =========================================================================

  async function pickIdCardSide(side: 'front' | 'back'): Promise<void> {
    const title = side === 'front' ? '选择证件正面 / 首页照片' : '选择证件反面 / 副页照片';
    const picked = await pickLocalImagePath(title);
    if (!picked) return;
    if (side === 'front') {
      idFrontPath = picked;
    } else {
      idBackPath = picked;
    }
    if (idFrontPath) {
      await composeIdCardPreview();
    }
  }

  async function composeIdCardPreview(): Promise<void> {
    if (!idFrontPath) {
      notify('请先选择证件正面照片', true);
      return;
    }
    busyMessage = '正在生成 1:1 标准 A4 拼版…';
    try {
      const res = await docComposeIdCardA4(
        idFrontPath,
        idBackPath.trim() ? idBackPath : null,
        idLayoutKind,
        idWatermark
      );
      idResultFrame = res;
      notify('已更新 1:1 标准 A4 拼版预览');
    } catch (e) {
      notify(`证件拼版失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function selectIdTemplate(kind: IdCardLayoutKind): Promise<void> {
    idLayoutKind = kind;
    if (idFrontPath) {
      await composeIdCardPreview();
    }
  }

  function printIdCardA4(): void {
    if (!idResultFrame) return;
    window.print();
  }

  // =========================================================================
  // Sub-tab 3: Batch Convert to Word / PPT / Encrypted PDF Logic
  // =========================================================================

  async function addBatchImages(): Promise<void> {
    const picked = await pickMultipleImagePaths('选择要批量转换的多张扫描件或图片');
    if (picked.length === 0) return;
    const seen = new Set(batchPaths);
    const merged = [...batchPaths];
    for (const p of picked) {
      if (!seen.has(p)) {
        seen.add(p);
        merged.push(p);
      }
    }
    batchPaths = merged;
    notify(`已加入 ${picked.length} 张图片，当前共 ${batchPaths.length} 页`);
  }

  function moveBatchItem(index: number, delta: number): void {
    const target = index + delta;
    if (index < 0 || index >= batchPaths.length || target < 0 || target >= batchPaths.length) {
      return;
    }
    const next = [...batchPaths];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    batchPaths = next;
  }

  function removeBatchItem(index: number): void {
    batchPaths = batchPaths.filter((_, i) => i !== index);
  }

  function clearBatchItems(): void {
    batchPaths = [];
  }

  async function exportBatchDocx(): Promise<void> {
    if (batchPaths.length === 0) {
      notify('请先添加至少 1 张图片', true);
      return;
    }
    const cleanTitle = batchTitle.trim() || '扫描文档汇总';
    const target = await pickSaveFilePath(`${cleanTitle}_${timestampTag()}.docx`, 'Word 文档 (.docx)', ['docx']);
    if (!target) return;

    busyMessage = batchRunOcr
      ? `正在离线识别 ${batchPaths.length} 页文字并封装 Word 文档…`
      : `正在封装 ${batchPaths.length} 页图片到 Word 文档…`;
    try {
      const saved = await docExportDocx(batchPaths, cleanTitle, batchRunOcr, target);
      notify(`已导出 Word 文档：${saved}`);
    } catch (e) {
      notify(`导出 Word 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportBatchPptx(): Promise<void> {
    if (batchPaths.length === 0) {
      notify('请先添加至少 1 张图片', true);
      return;
    }
    const cleanTitle = batchTitle.trim() || '演示文稿';
    const target = await pickSaveFilePath(`${cleanTitle}_${timestampTag()}.pptx`, 'PPT 演示文稿 (.pptx)', ['pptx']);
    if (!target) return;

    busyMessage = `正在生成 ${batchPaths.length} 页 PPT 演示文稿…`;
    try {
      const saved = await docExportPptx(batchPaths, cleanTitle, target);
      notify(`已导出 PPT 演示文稿：${saved}`);
    } catch (e) {
      notify(`导出 PPT 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }

  async function exportBatchPdf(): Promise<void> {
    if (batchPaths.length === 0) {
      notify('请先添加至少 1 张图片', true);
      return;
    }
    const cleanTitle = batchTitle.trim() || '合成文档';
    const hasPwd = batchPdfPassword.trim().length > 0;
    const suffix = hasPwd ? '_加密' : '';
    const target = await pickSaveFilePath(`${cleanTitle}${suffix}_${timestampTag()}.pdf`, 'PDF 文档 (.pdf)', ['pdf']);
    if (!target) return;

    busyMessage = hasPwd
      ? `正在生成密码保护的 ${batchPaths.length} 页 PDF…`
      : `正在合并生成 ${batchPaths.length} 页 PDF…`;
    try {
      const saved = await docExportEncryptedPdf(batchPaths, batchPdfPassword.trim(), target);
      notify(hasPwd ? `已导出加密保护 PDF：${saved}` : `已导出多页 PDF：${saved}`);
    } catch (e) {
      notify(`导出 PDF 失败：${String(e)}`, true);
    } finally {
      busyMessage = '';
    }
  }
</script>

<div class="doc-studio-root" class:drag-over={dragOver}>
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">
        <Icon name="scan-text" size={20} />
        <span>文档扫描与格式转换</span>
      </h2>
      <p class="studio-header-sub">
        自动寻边透视矫正、试卷擦除手写笔迹、证件 1:1 A4 拼版，以及多图一键导出 Word / PPT / 加密保护 PDF（全程本地离线处理）。
      </p>
    </div>

    <div class="studio-header-actions" role="tablist" aria-label="文档工作台功能分区">
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'scan'}
        aria-label="切换到智能扫描与试卷去手写"
        class={`btn btn-sm ${subTab === 'scan' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'scan')}
      >
        <Icon name="sparkles" size={14} />
        <span>智能扫描 &amp; 试卷去手写</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'idcard'}
        aria-label="切换到证件一比一 A4 拼版"
        class={`btn btn-sm ${subTab === 'idcard' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'idcard')}
      >
        <Icon name="grid" size={14} />
        <span>证件 1:1 A4 拼版</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={subTab === 'convert'}
        aria-label="切换到多图转 Word PPT 与加密 PDF"
        class={`btn btn-sm ${subTab === 'convert' ? 'btn-primary' : 'btn-secondary'}`}
        onclick={() => (subTab = 'convert')}
      >
        <Icon name="layers" size={14} />
        <span>多图转 Word / PPT / 加密 PDF</span>
      </button>
    </div>
  </header>

  {#if busyMessage}
    <div class="status-bar status-busy" role="status" aria-live="polite">
      <Icon name="loader" size={15} />
      <span>{busyMessage}</span>
    </div>
  {:else if errorText}
    <div class="status-bar status-danger" role="alert">
      <Icon name="alert-triangle" size={15} />
      <span class="status-msg">{errorText}</span>
      <button
        type="button"
        class="btn-icon"
        aria-label="关闭错误提示"
        onclick={() => (errorText = '')}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {:else if statusText}
    <div class="status-bar status-ok" role="status" aria-live="polite">
      <Icon name="check" size={15} />
      <span class="status-msg">{statusText}</span>
      <button
        type="button"
        class="btn-icon"
        aria-label="关闭状态提示"
        onclick={() => (statusText = '')}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 1: Smart Scan & Exam Handwriting Removal                        -->
  <!-- ======================================================================= -->
  {#if subTab === 'scan'}
    <section class="doc-panel-stack">
      <div class="card toolbar-card">
        <div class="toolbar-row">
          <button
            type="button"
            class="btn btn-primary"
            aria-label="选择本地文档或试卷照片"
            onclick={pickScanImage}
          >
            <Icon name="folder" size={15} />
            <span>{scanSourcePath ? '更换照片' : '选择文档 / 试卷照片'}</span>
          </button>

          {#if scanSourcePath}
            <span class="file-chip mono" title={scanSourcePath}>
              <Icon name="image" size={13} />
              <span>{fileBaseName(scanSourcePath)}</span>
            </span>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="重新自动寻边"
              onclick={reDetectQuad}
            >
              <Icon name="refresh" size={13} />
              <span>自动寻边</span>
            </button>

            <button
              type="button"
              class="btn btn-secondary btn-sm"
              aria-label="重置为整图范围"
              onclick={resetFullQuad}
            >
              <Icon name="maximize" size={13} />
              <span>恢复全图</span>
            </button>

            <div class="view-mode-group" role="group" aria-label="预览视图模式">
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'split' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="并排对比原图调边与扫描成片"
                onclick={() => (scanViewMode = 'split')}
              >
                并排对比
              </button>
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'quad' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="仅查看原图四角调边"
                onclick={() => (scanViewMode = 'quad')}
              >
                四角调边
              </button>
              <button
                type="button"
                class={`btn btn-sm ${scanViewMode === 'result' ? 'btn-soft' : 'btn-ghost'}`}
                aria-label="仅查看扫描增强结果"
                onclick={() => (scanViewMode = 'result')}
              >
                成片预览
              </button>
            </div>
          {/if}
        </div>

        <div class="filter-section">
          <div class="filter-label-row">
            <span class="filter-heading">
              <Icon name="sliders" size={14} />
              <span>扫描增强与试卷去手写滤镜</span>
            </span>
            <span class="filter-hint">{activeFilterMeta.hint}</span>
          </div>
          <div class="filter-pills" role="radiogroup" aria-label="文档扫描滤镜选择">
            {#each SCAN_FILTERS as flt (flt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={scanFilter === flt.id}
                aria-label={`应用滤镜 ${flt.label}`}
                class={`filter-pill ${scanFilter === flt.id ? 'active' : ''}`}
                onclick={() => selectScanFilter(flt.id)}
              >
                {flt.label}
              </button>
            {/each}
          </div>
        </div>
      </div>

      {#if !scanSourcePath}
        <div class="card empty-dropzone">
          <div class="empty-icon-wrap">
            <Icon name="scan-text" size={32} />
          </div>
          <h3>拖入或选择纸质文档、合同、发票或试卷照片</h3>
          <p>
            自动识别四角纸张边界进行透视拉直；支持「试卷去手写」与「仅去蓝红笔迹」还原整洁空白题面，并可一键复制、置顶贴图或保存为 PNG / PDF / Word / PPT。
          </p>
          <button
            type="button"
            class="btn btn-primary"
            aria-label="立即挑选图片开始扫描"
            onclick={pickScanImage}
          >
            <Icon name="folder" size={15} />
            <span>选择照片开始扫描</span>
          </button>
        </div>
      {:else}
        <div class={`preview-grid ${scanViewMode === 'split' ? 'split' : 'single'}`}>
          {#if scanViewMode === 'split' || scanViewMode === 'quad'}
            <div class="card stage-card">
              <div class="stage-card-head">
                <strong>原图与四角透视调边</strong>
                <span class="stage-meta">拖动四个蓝色角点微调文档边界</span>
              </div>
              <div
                class="quad-stage"
                role="region"
                aria-label="文档边界四角微调画布"
                bind:this={quadStageEl}
                onpointermove={moveCornerDrag}
                onpointerup={endCornerDrag}
                onpointercancel={endCornerDrag}
              >
                {#if scanOrigFrame}
                  <img
                    bind:this={quadImgEl}
                    src={frameUrl(scanOrigFrame.frameId)}
                    alt="待扫描文档原图"
                    class="stage-image"
                    draggable="false"
                    onload={updateQuadImageBounds}
                  />
                  <svg class="quad-svg" aria-hidden="true">
                    <polygon points={quadPolygonPoints} class="quad-poly" />
                  </svg>
                  {#each (['tl', 'tr', 'br', 'bl'] as const) as corner (corner)}
                    {@const pt = scanQuad[corner]}
                    <button
                      type="button"
                      class={`quad-handle ${draggingCorner === corner ? 'dragging' : ''}`}
                      style={`left:${imgBox.left + pt.x * imgBox.width}px;top:${imgBox.top + pt.y * imgBox.height}px;`}
                      aria-label={`拖动${corner === 'tl' ? '左上' : corner === 'tr' ? '右上' : corner === 'br' ? '右下' : '左下'}角点`}
                      onpointerdown={(e) => startCornerDrag(corner, e)}
                    ></button>
                  {/each}
                {/if}
              </div>
            </div>
          {/if}

          {#if scanViewMode === 'split' || scanViewMode === 'result'}
            <div class="card stage-card">
              <div class="stage-card-head">
                <strong>增强成片 · {activeFilterMeta.label}</strong>
                {#if scanResultFrame}
                  <span class="stage-meta mono">{scanResultFrame.width} × {scanResultFrame.height} px</span>
                {/if}
              </div>
              <div class="result-stage">
                {#if scanResultFrame}
                  <img
                    src={frameUrl(scanResultFrame.frameId)}
                    alt="文档扫描增强成片预览"
                    class="stage-image"
                    draggable="false"
                  />
                {:else}
                  <span class="stage-meta">等待生成预览…</span>
                {/if}
              </div>
            </div>
          {/if}
        </div>

        {#if scanResultFrame}
          <div class="card export-bar-card">
            <div class="export-bar-top">
              <div class="export-actions-row">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="复制扫描成片到剪贴板"
                  onclick={() => copyFrameResult(scanResultFrame)}
                >
                  <Icon name="copy" size={14} />
                  <span>复制图片</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="将扫描成片贴图置顶"
                  onclick={() => pinFrameResult(scanResultFrame)}
                >
                  <Icon name="pin" size={14} />
                  <span>贴图置顶</span>
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="保存扫描成片为 PNG 图片"
                  onclick={() => saveFrameAs(scanResultFrame, 'png', 'PinShot_Scan')}
                >
                  <Icon name="save" size={14} />
                  <span>保存 PNG</span>
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  aria-label="保存扫描成片为 PDF 文档"
                  onclick={() => saveFrameAs(scanResultFrame, 'pdf', 'PinShot_Scan', scanPdfPassword)}
                >
                  <Icon name="file-text" size={14} />
                  <span>{scanPdfPassword.trim() ? '保存加密 PDF' : '保存 PDF'}</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="导出扫描成片为 Word 文档"
                  onclick={() => saveFrameAs(scanResultFrame, 'docx', 'PinShot_Scan')}
                >
                  <Icon name="download" size={14} />
                  <span>导出 Word</span>
                </button>
                <button
                  type="button"
                  class="btn btn-soft btn-sm"
                  aria-label="导出扫描成片为 PPT 演示文稿"
                  onclick={() => saveFrameAs(scanResultFrame, 'pptx', 'PinShot_Scan')}
                >
                  <Icon name="layers" size={14} />
                  <span>导出 PPT</span>
                </button>
              </div>

              <div class="pwd-inline-field">
                <Icon name="lock" size={14} />
                <input
                  type={showScanPwd ? 'text' : 'password'}
                  class="studio-input studio-input-sm"
                  placeholder="可选：PDF 打开密码（留空不加密）"
                  aria-label="可选 PDF 打开密码"
                  bind:value={scanPdfPassword}
                />
                <button
                  type="button"
                  class="btn-icon"
                  aria-label={showScanPwd ? '隐藏密码' : '显示密码'}
                  onclick={() => (showScanPwd = !showScanPwd)}
                >
                  <Icon name={showScanPwd ? 'eye-off' : 'eye'} size={14} />
                </button>
              </div>
            </div>
          </div>
        {/if}
      {/if}
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 2: ID Card 1:1 A4 Layout Composer                               -->
  <!-- ======================================================================= -->
  {#if subTab === 'idcard'}
    <section class="doc-panel-stack">
      <div class="idcard-grid">
        <div class="card idcard-controls">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="grid" size={15} /></span>
              <span>证件模板与防盗水印</span>
            </h3>
          </div>

          <div class="template-grid" role="radiogroup" aria-label="证件排版模板选择">
            {#each ID_TEMPLATES as tpl (tpl.id)}
              <button
                type="button"
                role="radio"
                aria-checked={idLayoutKind === tpl.id}
                aria-label={`选择${tpl.label}模板`}
                class={`template-tile ${idLayoutKind === tpl.id ? 'active' : ''}`}
                onclick={() => selectIdTemplate(tpl.id)}
              >
                <strong>{tpl.label}</strong>
                <span class="mono">{tpl.ratioHint}</span>
              </button>
            {/each}
          </div>

          <div class="id-pick-row">
            <div class="id-side-box">
              <span class="field-label">正面 / 首页照片（必选）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="选择证件正面照片"
                  onclick={() => pickIdCardSide('front')}
                >
                  <Icon name="folder" size={13} />
                  <span>{idFrontPath ? '更换正面' : '选择正面'}</span>
                </button>
                {#if idFrontPath}
                  <span class="file-name-inline mono" title={idFrontPath}>{fileBaseName(idFrontPath)}</span>
                {/if}
              </div>
            </div>

            <div class="id-side-box">
              <span class="field-label">反面 / 副页照片（可选）</span>
              <div class="id-side-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  aria-label="选择证件反面照片"
                  onclick={() => pickIdCardSide('back')}
                >
                  <Icon name="folder" size={13} />
                  <span>{idBackPath ? '更换反面' : '选择反面'}</span>
                </button>
                {#if idBackPath}
                  <span class="file-name-inline mono" title={idBackPath}>{fileBaseName(idBackPath)}</span>
                  <button
                    type="button"
                    class="btn-icon"
                    aria-label="清除反面照片"
                    onclick={() => {
                      idBackPath = '';
                      if (idFrontPath) void composeIdCardPreview();
                    }}
                  >
                    <Icon name="x" size={13} />
                  </button>
                {/if}
              </div>
            </div>
          </div>

          <div class="watermark-block">
            <label class="field-label" for="doc-id-watermark">防盗水印文字（留空不加水印）</label>
            <div class="watermark-input-row">
              <input
                id="doc-id-watermark"
                type="text"
                class="studio-input"
                placeholder="例如：仅供办理业务使用，他用无效"
                bind:value={idWatermark}
              />
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="生成或刷新证件 A4 拼版预览"
                onclick={composeIdCardPreview}
                disabled={!idFrontPath}
              >
                <Icon name="refresh" size={13} />
                <span>生成预览</span>
              </button>
            </div>
            <div class="preset-row">
              {#each WATERMARK_PRESETS as preset (preset)}
                <button
                  type="button"
                  class="preset-chip"
                  aria-label={`填入防盗水印 ${preset}`}
                  onclick={() => {
                    idWatermark = preset;
                    if (idFrontPath) void composeIdCardPreview();
                  }}
                >
                  {preset}
                </button>
              {/each}
              {#if idWatermark}
                <button
                  type="button"
                  class="preset-chip"
                  aria-label="清空防盗水印"
                  onclick={() => {
                    idWatermark = '';
                    if (idFrontPath) void composeIdCardPreview();
                  }}
                >
                  清空水印
                </button>
              {/if}
            </div>
          </div>

          {#if idResultFrame}
            <div class="id-export-actions">
              <button
                type="button"
                class="btn btn-primary"
                aria-label="保存证件 A4 拼版为 PNG"
                onclick={() => saveFrameAs(idResultFrame, 'png', 'PinShot_IDCard_A4')}
              >
                <Icon name="save" size={14} />
                <span>保存 PNG</span>
              </button>
              <button
                type="button"
                class="btn btn-primary"
                aria-label="保存证件 A4 拼版为 PDF"
                onclick={() => saveFrameAs(idResultFrame, 'pdf', 'PinShot_IDCard_A4')}
              >
                <Icon name="file-text" size={14} />
                <span>保存 A4 PDF</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="直接打印当前证件 A4 拼版"
                onclick={printIdCardA4}
              >
                <Icon name="external-link" size={14} />
                <span>直接打印</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="复制证件 A4 拼版到剪贴板"
                onclick={() => copyFrameResult(idResultFrame)}
              >
                <Icon name="copy" size={14} />
                <span>复制</span>
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="将证件 A4 拼版贴图置顶"
                onclick={() => pinFrameResult(idResultFrame)}
              >
                <Icon name="pin" size={14} />
                <span>贴图</span>
              </button>
            </div>
          {/if}
        </div>

        <div class="card stage-card print-target-card">
          <div class="stage-card-head">
            <strong>标准 A4 打印预览（1:1 物理尺寸比例）</strong>
            {#if idResultFrame}
              <span class="stage-meta mono">{idResultFrame.width} × {idResultFrame.height} px</span>
            {/if}
          </div>
          <div class="a4-preview-stage">
            {#if idResultFrame}
              <img
                src={frameUrl(idResultFrame.frameId)}
                alt="证件 1:1 A4 拼版预览"
                class="a4-sheet-img"
                draggable="false"
              />
            {:else}
              <div class="a4-empty-hint">
                <Icon name="grid" size={28} />
                <span>选择正面照片（可同时选反面）后，自动生成标准 A4 纸 1:1 打印排版。</span>
              </div>
            {/if}
          </div>
        </div>
      </div>
    </section>
  {/if}

  <!-- ======================================================================= -->
  <!-- Sub-tab 3: Multi-Image to Word / PPT / Encrypted PDF                    -->
  <!-- ======================================================================= -->
  {#if subTab === 'convert'}
    <section class="doc-panel-stack">
      <div class="convert-grid">
        <div class="card batch-list-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="layers" size={15} /></span>
              <span>待转换图片序列</span>
              <span class="studio-count-pill">{batchPaths.length} 页</span>
            </h3>
            <div class="batch-head-actions">
              <button
                type="button"
                class="btn btn-primary btn-sm"
                aria-label="添加多张图片或扫描件"
                onclick={addBatchImages}
              >
                <Icon name="plus" size={13} />
                <span>添加图片</span>
              </button>
              {#if batchPaths.length > 0}
                <button
                  type="button"
                  class="btn btn-danger btn-sm"
                  aria-label="清空全部待转换图片"
                  onclick={clearBatchItems}
                >
                  <Icon name="trash" size={13} />
                  <span>清空</span>
                </button>
              {/if}
            </div>
          </div>

          {#if batchPaths.length === 0}
            <div class="batch-empty">
              <Icon name="image" size={28} />
              <p>点击「添加图片」或直接拖入多张文档照片、截图或扫描件，支持调整页序后一键导出 Word / PPT / 加密 PDF。</p>
            </div>
          {:else}
            <ul class="batch-items">
              {#each batchPaths as itemPath, idx (itemPath)}
                <li class="batch-item">
                  <span class="batch-index mono">P{idx + 1}</span>
                  <div class="batch-item-info">
                    <strong class="batch-name">{fileBaseName(itemPath)}</strong>
                    <span class="batch-path mono" title={itemPath}>{itemPath}</span>
                  </div>
                  <div class="batch-item-controls">
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`将第 ${idx + 1} 页上移`}
                      disabled={idx === 0}
                      onclick={() => moveBatchItem(idx, -1)}
                    >
                      <Icon name="skip-back" size={13} />
                    </button>
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`将第 ${idx + 1} 页下移`}
                      disabled={idx === batchPaths.length - 1}
                      onclick={() => moveBatchItem(idx, 1)}
                    >
                      <Icon name="skip-forward" size={13} />
                    </button>
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label={`移除第 ${idx + 1} 页`}
                      onclick={() => removeBatchItem(idx)}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <div class="card batch-options-card">
          <div class="studio-section-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="shield-check" size={15} /></span>
              <span>导出设置与一键转换</span>
            </h3>
          </div>

          <div class="option-group">
            <label class="field-label" for="doc-batch-title">文档标题（用于 Word 标题与演示文稿属性）</label>
            <input
              id="doc-batch-title"
              type="text"
              class="studio-input"
              placeholder="输入文档标题"
              bind:value={batchTitle}
            />
          </div>

          <label class="checkbox-row">
            <input type="checkbox" bind:checked={batchRunOcr} />
            <span>导出 Word (.docx) 时同步执行离线文字识别并写入可编辑段落</span>
          </label>

          <div class="option-group">
            <label class="field-label" for="doc-batch-pdf-pwd">PDF 加密保护打开密码（留空则生成普通无密 PDF）</label>
            <div class="pwd-row">
              <input
                id="doc-batch-pdf-pwd"
                type={showBatchPwd ? 'text' : 'password'}
                class="studio-input"
                placeholder="设置 PDF 打开密码以保护合同与隐私文档"
                bind:value={batchPdfPassword}
              />
              <button
                type="button"
                class="btn-icon"
                aria-label={showBatchPwd ? '隐藏 PDF 加密密码' : '显示 PDF 加密密码'}
                onclick={() => (showBatchPwd = !showBatchPwd)}
              >
                <Icon name={showBatchPwd ? 'eye-off' : 'eye'} size={15} />
              </button>
            </div>
            <span class="field-hint">
              {batchPdfPassword.trim()
                ? '已开启 128 位标准文档打开密码保护，任意主流 PDF 阅读器打开时均需输入此密码。'
                : '不设置密码将直接合并为高清多页 A4 PDF 文档。'}
            </span>
          </div>

          <div class="batch-export-stack">
            <button
              type="button"
              class="btn btn-primary"
              aria-label="导出为 Word 文档"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchDocx}
            >
              <Icon name="file-text" size={15} />
              <span>导出 Word 文档 (.docx)</span>
            </button>

            <button
              type="button"
              class="btn btn-primary"
              aria-label="导出 PPT 演示文稿"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchPptx}
            >
              <Icon name="layers" size={15} />
              <span>导出 PPT 演示文稿 (.pptx)</span>
            </button>

            <button
              type="button"
              class="btn btn-soft"
              aria-label="导出 PDF 或加密保护 PDF"
              disabled={batchPaths.length === 0 || Boolean(busyMessage)}
              onclick={exportBatchPdf}
            >
              <Icon name={batchPdfPassword.trim() ? 'lock' : 'download'} size={15} />
              <span>{batchPdfPassword.trim() ? '导出 PDF 加密保护文档 (.pdf)' : '导出多页 PDF 文档 (.pdf)'}</span>
            </button>
          </div>
        </div>
      </div>
    </section>
  {/if}
</div>

<style>
  .doc-studio-root {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 4px 2px 24px;
    max-width: var(--page-max-width);
    margin: 0 auto;
    transition: box-shadow 140ms ease;
  }

  .doc-studio-root.drag-over {
    outline: 2px dashed var(--brand-primary);
    outline-offset: 6px;
    border-radius: var(--radius-lg);
  }

  .doc-panel-stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .status-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 12px;
    border-radius: var(--radius-md);
    font-size: 12.5px;
    border: 1px solid var(--border-subtle);
  }

  .status-msg {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .status-busy {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: var(--brand-ring);
  }

  .status-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
  }

  .status-danger {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border-color: transparent;
  }

  .toolbar-card {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .toolbar-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .file-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 240px;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .view-mode-group {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .filter-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .filter-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .filter-heading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .filter-hint {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .filter-pills {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .filter-pill {
    padding: 5px 12px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .filter-pill:hover {
    border-color: var(--brand-ring);
    color: var(--text-primary);
  }

  .filter-pill.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .empty-dropzone {
    padding: 40px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .empty-icon-wrap {
    width: 60px;
    height: 60px;
    border-radius: var(--radius-lg);
    background: var(--brand-soft);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .empty-dropzone h3 {
    margin: 4px 0 0;
    font-size: 15.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .empty-dropzone p {
    margin: 0;
    max-width: 560px;
    font-size: 12.5px;
    color: var(--text-muted);
    line-height: 1.55;
  }

  .preview-grid {
    display: grid;
    gap: 14px;
  }

  .preview-grid.split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .preview-grid.single {
    grid-template-columns: minmax(0, 1fr);
  }

  .stage-card {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .stage-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .stage-meta {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .quad-stage,
  .result-stage {
    position: relative;
    width: 100%;
    height: 390px;
    border-radius: var(--radius-md);
    background: var(--bg-stage);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    touch-action: none;
  }

  .stage-image {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
  }

  .quad-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .quad-poly {
    fill: var(--brand-soft);
    stroke: var(--brand-primary);
    stroke-width: 2.2;
    stroke-linejoin: round;
  }

  .quad-handle {
    position: absolute;
    width: 20px;
    height: 20px;
    margin-left: -10px;
    margin-top: -10px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 3px solid var(--brand-primary);
    box-shadow: var(--shadow-md);
    padding: 0;
    cursor: grab;
  }

  .quad-handle.dragging {
    cursor: grabbing;
    transform: scale(1.18);
    border-color: var(--status-success);
  }

  .export-bar-card {
    padding: 12px 16px;
  }

  .export-bar-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .export-actions-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pwd-inline-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
  }

  .studio-input {
    width: 100%;
    height: var(--control-h-md);
    padding: 0 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .studio-input-sm {
    width: 220px;
    height: var(--control-h-sm);
    font-size: 12px;
  }

  .idcard-grid {
    display: grid;
    grid-template-columns: minmax(320px, 1fr) minmax(320px, 1.05fr);
    gap: 14px;
    align-items: start;
  }

  .idcard-controls {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .template-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .template-tile {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    text-align: left;
  }

  .template-tile strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .template-tile span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .template-tile.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
  }

  .template-tile.active strong {
    color: var(--brand-text);
  }

  .id-pick-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .id-side-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .field-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .id-side-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .file-name-inline {
    font-size: 11.5px;
    color: var(--text-muted);
    max-width: 190px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .watermark-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .watermark-input-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .preset-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .preset-chip {
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    background: var(--bg-input);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  .preset-chip:hover {
    border-color: var(--brand-ring);
    color: var(--brand-text);
  }

  .id-export-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .a4-preview-stage {
    width: 100%;
    height: 480px;
    border-radius: var(--radius-md);
    background: var(--bg-stage);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
  }

  .a4-sheet-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    background: #ffffff;
    box-shadow: var(--shadow-md);
    border-radius: var(--radius-xs);
  }

  .a4-empty-hint {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
    text-align: center;
    max-width: 280px;
    font-size: 12.5px;
  }

  .convert-grid {
    display: grid;
    grid-template-columns: minmax(320px, 1.15fr) minmax(300px, 0.95fr);
    gap: 14px;
    align-items: start;
  }

  .batch-list-card,
  .batch-options-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .batch-head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .batch-empty {
    padding: 36px 16px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 8px;
    color: var(--text-muted);
    background: var(--bg-surface-subtle);
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-strong);
  }

  .batch-empty p {
    margin: 0;
    max-width: 340px;
    font-size: 12px;
  }

  .batch-items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 360px;
    overflow-y: auto;
  }

  .batch-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .batch-index {
    padding: 2px 7px;
    border-radius: var(--radius-xs);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 11px;
    font-weight: 700;
  }

  .batch-item-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .batch-name {
    font-size: 12.5px;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-path {
    font-size: 10.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-item-controls {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .option-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .checkbox-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .pwd-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .field-hint {
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .batch-export-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  @media (max-width: 860px) {
    .preview-grid.split,
    .idcard-grid,
    .convert-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media print {
    :global(body *) {
      visibility: hidden;
    }

    .print-target-card,
    .print-target-card .a4-sheet-img {
      visibility: visible;
    }

    .print-target-card {
      position: fixed;
      inset: 0;
      border: none;
      box-shadow: none;
      padding: 0;
    }

    .print-target-card .stage-card-head {
      display: none;
    }

    .a4-preview-stage {
      height: 100vh;
      border: none;
      background: #ffffff;
      padding: 0;
    }
  }
</style>
