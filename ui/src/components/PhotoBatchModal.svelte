<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import {
    isTauriRuntime,
    photoBatchProcess,
    photoRevealInFolder,
    pickDirectoryPath,
    pickLocalImagePath,
    pickMultipleImagePaths,
  } from '../lib/api';
  import {
    COLLAGE_TEMPLATE_OPTIONS,
    previewBatchRename,
  } from '../lib/photoViewer';
  import { modalFocus } from '../lib/uiUtils';
  import {
    formatFileSize,
    type PdfPageSizeMode,
    type PhotoBatchMode,
    type PhotoBatchRequest,
    type PhotoBatchResizeMode,
    type PhotoBatchResult,
    type PhotoExportFormat,
    type PhotoSiblingEntry,
  } from '../lib/types';

  type ExtendedBatchMode = PhotoBatchMode | 'strip_privacy';
  type BatchCropAspect = 'none' | '1:1' | '4:3' | '16:9' | '3:4';

  interface ExtendedPhotoBatchRequest extends PhotoBatchRequest {
    cropAspectRatio?: BatchCropAspect;
    logoWatermarkPath?: string;
    logoWatermarkPosition?: string;
    logoWatermarkScalePct?: number;
    logoWatermarkOpacity?: number;
  }

  interface Props {
    initialPaths: string[];
    siblings: PhotoSiblingEntry[];
    defaultTargetDir: string;
    onClose: () => void;
    onNotify: (msg: string) => void;
    onStripPrivacyBatch?: (paths: string[], targetDir: string) => Promise<PhotoBatchResult>;
  }

  let {
    initialPaths,
    siblings,
    defaultTargetDir,
    onClose,
    onNotify,
    onStripPrivacyBatch,
  }: Props = $props();

  const FORMAT_OPTIONS: Array<{ id: PhotoExportFormat; label: string; ext: string; hasQuality: boolean }> = [
    { id: 'jpeg', label: 'JPEG', ext: 'jpg', hasQuality: true },
    { id: 'png', label: 'PNG', ext: 'png', hasQuality: false },
    { id: 'webp', label: 'WebP', ext: 'webp', hasQuality: false },
    { id: 'bmp', label: 'BMP', ext: 'bmp', hasQuality: false },
    { id: 'tiff', label: 'TIFF', ext: 'tiff', hasQuality: false },
    { id: 'ico', label: 'ICO', ext: 'ico', hasQuality: false },
    { id: 'pdf', label: '单图 PDF', ext: 'pdf', hasQuality: true },
  ];

  // Build deduplicated selectable file list starting from initialPaths + siblings
  interface BatchItem {
    path: string;
    fileName: string;
    checked: boolean;
  }

  function fileNameFromPath(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  let items = $state<BatchItem[]>(
    (() => {
      const selectedSet = new Set(initialPaths);
      const map = new Map<string, BatchItem>();
      for (const s of siblings) {
        map.set(s.path, {
          path: s.path,
          fileName: s.fileName,
          checked: selectedSet.size > 0 ? selectedSet.has(s.path) : true,
        });
      }
      for (const p of initialPaths) {
        if (!map.has(p)) {
          map.set(p, { path: p, fileName: fileNameFromPath(p), checked: true });
        }
      }
      return Array.from(map.values());
    })()
  );

  let mode = $state<ExtendedBatchMode>('convert_resize');
  let format = $state<PhotoExportFormat>('jpeg');
  let quality = $state(90);
  let resizeMode = $state<PhotoBatchResizeMode>('original');
  let resizePercent = $state(75);
  let resizeWidth = $state(1920);
  let resizeHeight = $state(0);
  let cropAspectRatio = $state<BatchCropAspect>('none');
  let renameEnabled = $state(false);
  let renamePrefix = $state('Photo');
  let renameStartIndex = $state(1);
  let renamePadDigits = $state(3);
  let stitchGapPx = $state(12);
  let pdfPageSize = $state<PdfPageSizeMode>('fit_image');
  let targetMaxKb = $state(0);
  let watermarkEnabled = $state(false);
  let watermarkText = $state('瞬贴 PinShot');
  let watermarkPosition = $state('bottom_right');
  let watermarkOpacity = $state(42);
  let logoWatermarkEnabled = $state(false);
  let logoWatermarkPath = $state('');
  let logoWatermarkPosition = $state('bottom_right');
  let logoWatermarkScalePct = $state(15);
  let logoWatermarkOpacity = $state(65);
  let collageTemplate = $state('grid_2x2');
  let collageBgColor = $state('#FFFFFF');
  let collageCornerRadius = $state(14);
  let gifFps = $state(3);
  let gifMaxWidth = $state(640);
  let targetDir = $state('');
  let targetDirTouched = false;
  let running = $state(false);
  let result = $state<PhotoBatchResult | null>(null);
  let errorMsg = $state('');

  const logoFileName = $derived(logoWatermarkPath ? fileNameFromPath(logoWatermarkPath) : '');

  const CROP_ASPECT_OPTIONS: ReadonlyArray<{ id: BatchCropAspect; label: string }> = [
    { id: 'none', label: '不裁剪' },
    { id: '1:1', label: '1:1 方形' },
    { id: '4:3', label: '4:3 标准' },
    { id: '16:9', label: '16:9 宽屏' },
    { id: '3:4', label: '3:4 竖版' },
  ];

  async function handlePickLogoWatermark(): Promise<void> {
    const picked = await pickLocalImagePath('选择 PNG 标志水印图片');
    if (picked) {
      logoWatermarkPath = picked;
      logoWatermarkEnabled = true;
    }
  }

  $effect(() => {
    if (!targetDirTouched && !targetDir && defaultTargetDir) {
      targetDir = defaultTargetDir;
    }
  });

  const checkedItems = $derived(items.filter((i) => i.checked));
  const selectedFormatSpec = $derived(
    FORMAT_OPTIONS.find((f) => f.id === format) ?? FORMAT_OPTIONS[0]
  );
  const renamePreviews = $derived(
    previewBatchRename(
      checkedItems.slice(0, 4).map((i) => i.fileName),
      renameEnabled,
      renamePrefix,
      renameStartIndex,
      renamePadDigits,
      mode === 'merge_pdf' ? 'pdf' : selectedFormatSpec.ext
    )
  );

  async function handleAddMoreFiles(): Promise<void> {
    const picked = await pickMultipleImagePaths('添加更多图片到批量处理列表');
    if (picked.length === 0) return;
    const existing = new Set(items.map((i) => i.path));
    const added: BatchItem[] = [];
    for (const p of picked) {
      if (!existing.has(p)) {
        added.push({ path: p, fileName: fileNameFromPath(p), checked: true });
      }
    }
    if (added.length > 0) {
      items = [...items, ...added];
    }
  }

  async function handlePickTargetDir(): Promise<void> {
    const picked = await pickDirectoryPath('选择批量处理输出文件夹');
    if (picked) {
      targetDirTouched = true;
      targetDir = picked;
    }
  }

  function toggleAll(checked: boolean): void {
    items = items.map((i) => ({ ...i, checked }));
  }

  async function handleStartBatch(): Promise<void> {
    errorMsg = '';
    result = null;
    if (checkedItems.length === 0) {
      errorMsg = '请至少勾选 1 张需要处理的图片';
      return;
    }
    if (!targetDir.trim()) {
      await handlePickTargetDir();
      if (!targetDir.trim()) return;
    }
    running = true;
    try {
      let res: PhotoBatchResult;
      if (mode === 'strip_privacy') {
        const sourcePaths = checkedItems.map((i) => i.path);
        if (onStripPrivacyBatch) {
          res = await onStripPrivacyBatch(sourcePaths, targetDir.trim());
        } else if (isTauriRuntime()) {
          res = await invoke<PhotoBatchResult>('photo_strip_exif_privacy_batch', {
            sourcePaths,
            targetDir: targetDir.trim(),
          });
        } else {
          throw new Error('批量无损隐私清理仅在桌面端运行时可用');
        }
      } else {
        const payload: ExtendedPhotoBatchRequest = {
          sourcePaths: checkedItems.map((i) => i.path),
          targetDir: targetDir.trim(),
          mode,
          format,
          quality,
          resizeMode,
          resizePercent,
          resizeWidth,
          resizeHeight,
          renameEnabled,
          renamePrefix,
          renameStartIndex,
          renamePadDigits,
          stitchGapPx,
          pdfPageSize,
          targetMaxKb,
          watermarkText: watermarkEnabled ? watermarkText.trim() : '',
          watermarkPosition,
          watermarkOpacity,
          collageTemplate,
          collageBgColor,
          collageCornerRadius,
          gifFps,
          gifMaxWidth,
          cropAspectRatio,
          logoWatermarkPath: logoWatermarkEnabled ? logoWatermarkPath.trim() : '',
          logoWatermarkPosition,
          logoWatermarkScalePct,
          logoWatermarkOpacity,
        };
        res = await photoBatchProcess(payload);
      }
      result = res;
      onNotify(`批量处理完成：成功 ${res.succeeded} 张${res.failed > 0 ? `，失败 ${res.failed} 张` : ''}`);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      running = false;
    }
  }

  async function handleOpenResultOutput(): Promise<void> {
    const firstFile =
      result?.combinedOutputPath || result?.items.find((i) => i.success && i.outputPath)?.outputPath;
    if (!firstFile) return;
    try {
      await photoRevealInFolder(firstFile);
    } catch {
      // Output may be outside active viewer folder; fallback notification
      onNotify(`已输出至：${result?.targetDir ?? targetDir}`);
    }
  }
</script>

<div
  class="pb-backdrop"
  role="dialog"
  aria-modal="true"
  aria-label="批量图片处理工具箱"
  tabindex="-1"
  use:modalFocus
  onclick={(e) => {
    if (e.target === e.currentTarget && !running) onClose();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && !running) onClose();
  }}
>
  <div class="pb-modal card">
    <header class="pb-head">
      <div class="pb-head-title">
        <Icon name="layers" size={17} />
        <div>
          <h2>批量图片工具箱</h2>
          <p>批量转格式、按目标体积 KB 压缩、加水印、改尺寸、重命名、创意宫格拼图、多图合 GIF 与合 PDF</p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        disabled={running}
        aria-label="关闭批量图片工具箱"
        onclick={onClose}
      >
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="pb-content">
      <!-- Left File Selection List -->
      <section class="pb-left">
        <div class="pb-list-bar">
          <strong>待处理图片 ({checkedItems.length} / {items.length})</strong>
          <div class="pb-list-acts">
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="全选全部图片"
              onclick={() => toggleAll(true)}
            >
              全选
            </button>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="取消全选图片"
              onclick={() => toggleAll(false)}
            >
              清空
            </button>
            <button
              type="button"
              class="btn btn-sm btn-soft"
              aria-label="从电脑添加更多图片到批处理列表"
              onclick={handleAddMoreFiles}
            >
              <Icon name="plus" size={12} />
              添加
            </button>
          </div>
        </div>

        <div class="pb-list">
          {#if items.length === 0}
            <div class="pb-list-empty">
              <span>暂无图片，点击右上角「添加」选择本地图片</span>
            </div>
          {:else}
            {#each items as item, idx (item.path)}
              <label class="pb-file-row">
                <input
                  type="checkbox"
                  bind:checked={item.checked}
                  aria-label={`选择图片 ${item.fileName}`}
                />
                <span class="pb-file-idx mono">{idx + 1}</span>
                <span class="pb-file-name" title={item.path}>{item.fileName}</span>
              </label>
            {/each}
          {/if}
        </div>
      </section>

      <!-- Right Configuration & Execution Panel -->
      <section class="pb-right">
        <div class="pb-mode-tabs" role="tablist" aria-label="批量处理模式">
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'convert_resize'}
            class="pb-tab"
            class:active={mode === 'convert_resize'}
            aria-label="批量转格式改尺寸重命名"
            onclick={() => (mode = 'convert_resize')}
          >
            转格式 / 改尺寸 / 重命名
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'stitch_vertical'}
            class="pb-tab"
            class:active={mode === 'stitch_vertical'}
            aria-label="多图纵向拼成长图"
            onclick={() => (mode = 'stitch_vertical')}
          >
            纵向长拼图
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'stitch_horizontal'}
            class="pb-tab"
            class:active={mode === 'stitch_horizontal'}
            aria-label="多图横向拼接"
            onclick={() => (mode = 'stitch_horizontal')}
          >
            横向拼图
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'collage_grid'}
            class="pb-tab"
            class:active={mode === 'collage_grid'}
            aria-label="多图创意宫格模板拼图"
            onclick={() => (mode = 'collage_grid')}
          >
            创意宫格拼图
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'merge_pdf'}
            class="pb-tab"
            class:active={mode === 'merge_pdf'}
            aria-label="多图合并导出为多页 PDF"
            onclick={() => (mode = 'merge_pdf')}
          >
            合并多页 PDF
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'make_gif'}
            class="pb-tab"
            class:active={mode === 'make_gif'}
            aria-label="多图合成为循环 GIF 动图"
            onclick={() => (mode = 'make_gif')}
          >
            多图合 GIF
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'strip_privacy'}
            class="pb-tab"
            class:active={mode === 'strip_privacy'}
            aria-label="无损批量清除拍摄参数与定位隐私信息"
            onclick={() => (mode = 'strip_privacy')}
          >
            批量清除隐私
          </button>
        </div>

        {#if mode === 'strip_privacy'}
          <div class="pb-group">
            <div class="pb-privacy-card">
              <div class="pb-privacy-head">
                <Icon name="shield-check" size={16} />
                <strong>原画质无损隐私清理（JPEG / PNG）</strong>
              </div>
              <p>
                直接剔除照片内嵌的相机型号、拍摄参数、GPS 定位坐标与隐藏注释，图像像素数据保持原样零重压缩，并导出至下方安全目录。
              </p>
            </div>
          </div>
        {:else if mode === 'make_gif'}
          <div class="pb-group">
            <div class="pb-label">GIF 动图帧率与分辨率（已选 {Math.min(checkedItems.length, 48)} 帧）</div>
            <label class="pb-slider-row">
              <span>播放帧率：<strong class="mono">{gifFps} 帧/秒</strong></span>
              <input
                type="range"
                min="1"
                max="15"
                step="1"
                bind:value={gifFps}
                aria-label="设置多图合成 GIF 的播放帧率"
              />
            </label>
            <div class="pb-chips">
              {#each [360, 480, 640, 800] as w (w)}
                <button
                  type="button"
                  class="pb-chip mono"
                  class:active={gifMaxWidth === w}
                  aria-label={`设置 GIF 最大宽度为 ${w} 像素`}
                  onclick={() => (gifMaxWidth = w)}
                >
                  宽 {w}px
                </button>
              {/each}
            </div>
          </div>
        {:else if mode !== 'merge_pdf'}
          <div class="pb-group">
            <div class="pb-label">目标输出格式（同步自动清除 EXIF 隐私）</div>
            <div class="pb-chips">
              {#each FORMAT_OPTIONS.filter((f) => mode === 'convert_resize' || f.id !== 'ico') as opt (opt.id)}
                <button
                  type="button"
                  class="pb-chip mono"
                  class:active={format === opt.id}
                  aria-label={`选择批量输出格式 ${opt.label}`}
                  onclick={() => (format = opt.id)}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
            {#if selectedFormatSpec.hasQuality}
              <label class="pb-slider-row">
                <span>压缩画质：<strong class="mono">{quality}%</strong></span>
                <input
                  type="range"
                  min="50"
                  max="100"
                  step="1"
                  bind:value={quality}
                  aria-label="设置批量导出压缩画质"
                />
              </label>
            {/if}
            <div class="pb-inline-fields">
              <label class="pb-num">
                <span>按目标体积压缩 (KB，0=不限)</span>
                <input
                  type="number"
                  min="0"
                  max="50000"
                  bind:value={targetMaxKb}
                  aria-label="设置压缩目标文件大小上限 KB"
                />
              </label>
              {#each [0, 100, 200, 500, 1024] as kb (kb)}
                <button
                  type="button"
                  class="pb-chip mono"
                  class:active={targetMaxKb === kb}
                  aria-label={kb === 0 ? '不限制输出体积' : `压缩至 ${kb} KB 以内`}
                  onclick={() => (targetMaxKb = kb)}
                >
                  {kb === 0 ? '不限' : kb >= 1024 ? '≤1MB' : `≤${kb}KB`}
                </button>
              {/each}
            </div>
          </div>
        {:else}
          <div class="pb-group">
            <div class="pb-label">PDF 页面排版方式</div>
            <div class="pb-chips">
              <button
                type="button"
                class="pb-chip"
                class:active={pdfPageSize === 'fit_image'}
                aria-label="每页自适应图片原始比例"
                onclick={() => (pdfPageSize = 'fit_image')}
              >
                自适应原图
              </button>
              <button
                type="button"
                class="pb-chip"
                class:active={pdfPageSize === 'a4_portrait'}
                aria-label="标准 A4 纵向排版"
                onclick={() => (pdfPageSize = 'a4_portrait')}
              >
                A4 纵向打印
              </button>
              <button
                type="button"
                class="pb-chip"
                class:active={pdfPageSize === 'a4_landscape'}
                aria-label="标准 A4 横向排版"
                onclick={() => (pdfPageSize = 'a4_landscape')}
              >
                A4 横向排版
              </button>
            </div>
            <label class="pb-slider-row">
              <span>页面压缩画质：<strong class="mono">{quality}%</strong></span>
              <input
                type="range"
                min="60"
                max="98"
                step="1"
                bind:value={quality}
                aria-label="设置 PDF 内嵌图片压缩画质"
              />
            </label>
          </div>
        {/if}

        {#if mode === 'collage_grid'}
          <div class="pb-group">
            <div class="pb-label">创意宫格模板（最多取前 9 张，自动居中无拉伸裁剪）</div>
            <div class="pb-chips">
              {#each COLLAGE_TEMPLATE_OPTIONS as tpl (tpl.id)}
                <button
                  type="button"
                  class="pb-chip"
                  class:active={collageTemplate === tpl.id}
                  title={tpl.desc}
                  aria-label={`选择${tpl.label}模板`}
                  onclick={() => (collageTemplate = tpl.id)}
                >
                  {tpl.label}
                </button>
              {/each}
            </div>
            <div class="pb-inline-fields">
              <label class="pb-num">
                <span>间距 px</span>
                <input type="number" min="0" max="80" bind:value={stitchGapPx} aria-label="设置拼图间距像素" />
              </label>
              <label class="pb-num">
                <span>圆角 px</span>
                <input type="number" min="0" max="64" bind:value={collageCornerRadius} aria-label="设置拼图圆角像素" />
              </label>
              <div class="pb-chips">
                {#each ['#FFFFFF', '#0F172A', '#F1F5F9', '#FEF3C7', '#FCE7F3'] as bg (bg)}
                  <button
                    type="button"
                    class="pb-chip mono"
                    class:active={collageBgColor === bg}
                    aria-label={`设置拼图背景色 ${bg}`}
                    onclick={() => (collageBgColor = bg)}
                  >
                    <span style:display="inline-block" style:width="10px" style:height="10px" style:border-radius="2px" style:background={bg} style:border="1px solid rgba(148,163,184,0.45)" style:margin-right="4px"></span>
                    {bg === '#FFFFFF' ? '纯白' : bg === '#0F172A' ? '暗夜' : bg === '#F1F5F9' ? '浅灰' : bg === '#FEF3C7' ? '暖米' : '柔粉'}
                  </button>
                {/each}
              </div>
            </div>
          </div>
        {/if}

        {#if mode === 'convert_resize' || mode === 'collage_grid'}
          <div class="pb-group">
            <label class="pb-check">
              <input
                type="checkbox"
                bind:checked={watermarkEnabled}
                aria-label="为批量输出图片添加文字或防伪平铺水印"
              />
              <span>批量添加文字 / 防伪平铺水印</span>
            </label>
            {#if watermarkEnabled}
              <div class="pb-inline-fields">
                <label class="pb-text">
                  <span>水印内容（ASCII / 品牌 / 日期）</span>
                  <input
                    type="text"
                    bind:value={watermarkText}
                    placeholder="例如：PinShot 2026"
                    aria-label="输入批量水印文字"
                  />
                </label>
                <label class="pb-num">
                  <span>透明度 %</span>
                  <input type="number" min="10" max="100" bind:value={watermarkOpacity} aria-label="设置批量水印透明度" />
                </label>
              </div>
              <div class="pb-chips">
                {#each [
                  { id: 'bottom_right', label: '右下角' },
                  { id: 'bottom_left', label: '左下角' },
                  { id: 'top_right', label: '右上角' },
                  { id: 'top_left', label: '左上角' },
                  { id: 'center_tile', label: '全图平铺防伪' },
                ] as pos (pos.id)}
                  <button
                    type="button"
                    class="pb-chip"
                    class:active={watermarkPosition === pos.id}
                    aria-label={`水印位置设为${pos.label}`}
                    onclick={() => (watermarkPosition = pos.id)}
                  >
                    {pos.label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>

          <div class="pb-group">
            <label class="pb-check">
              <input
                type="checkbox"
                bind:checked={logoWatermarkEnabled}
                aria-label="为批量输出图片叠加 PNG 标志图片水印"
              />
              <span>批量叠加 PNG Logo 标志水印</span>
            </label>
            {#if logoWatermarkEnabled}
              <div class="pb-dir-row">
                <input
                  type="text"
                  readonly
                  value={logoFileName}
                  placeholder="请选择透明底 PNG Logo 图片…"
                  aria-label="已选择的 Logo 水印图片文件"
                />
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="选择本地 PNG Logo 水印文件"
                  onclick={handlePickLogoWatermark}
                >
                  <Icon name="image" size={13} />
                  选择 Logo
                </button>
                {#if logoWatermarkPath}
                  <button
                    type="button"
                    class="btn btn-sm btn-ghost"
                    aria-label="清除已选择的 Logo 图片"
                    onclick={() => (logoWatermarkPath = '')}
                  >
                    <Icon name="x" size={13} />
                  </button>
                {/if}
              </div>
              <div class="pb-inline-fields">
                <label class="pb-num">
                  <span>缩放占比 %</span>
                  <input
                    type="number"
                    min="5"
                    max="45"
                    bind:value={logoWatermarkScalePct}
                    aria-label="设置 Logo 水印相对宽度占比"
                  />
                </label>
                <label class="pb-num">
                  <span>透明度 %</span>
                  <input
                    type="number"
                    min="10"
                    max="100"
                    bind:value={logoWatermarkOpacity}
                    aria-label="设置 Logo 水印不透明度"
                  />
                </label>
              </div>
              <div class="pb-chips">
                {#each [
                  { id: 'bottom_right', label: '右下角' },
                  { id: 'bottom_left', label: '左下角' },
                  { id: 'top_right', label: '右上角' },
                  { id: 'top_left', label: '左上角' },
                  { id: 'center', label: '居中' },
                ] as pos (pos.id)}
                  <button
                    type="button"
                    class="pb-chip"
                    class:active={logoWatermarkPosition === pos.id}
                    aria-label={`Logo 水印位置设为${pos.label}`}
                    onclick={() => (logoWatermarkPosition = pos.id)}
                  >
                    {pos.label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}

        {#if mode === 'convert_resize'}
          <div class="pb-group">
            <div class="pb-label">批量中心比例裁剪</div>
            <div class="pb-chips">
              {#each CROP_ASPECT_OPTIONS as cropOpt (cropOpt.id)}
                <button
                  type="button"
                  class="pb-chip mono"
                  class:active={cropAspectRatio === cropOpt.id}
                  aria-label={`设置批量中心裁剪比例为 ${cropOpt.label}`}
                  onclick={() => (cropAspectRatio = cropOpt.id)}
                >
                  {cropOpt.label}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        {#if mode !== 'strip_privacy'}
        <div class="pb-group">
          <div class="pb-label">批量尺寸调整</div>
          <div class="pb-chips">
            <button
              type="button"
              class="pb-chip"
              class:active={resizeMode === 'original'}
              aria-label="保持原始尺寸不缩放"
              onclick={() => (resizeMode = 'original')}
            >
              保持原尺寸
            </button>
            <button
              type="button"
              class="pb-chip"
              class:active={resizeMode === 'percent'}
              aria-label="按百分比等比缩放"
              onclick={() => (resizeMode = 'percent')}
            >
              按百分比
            </button>
            <button
              type="button"
              class="pb-chip"
              class:active={resizeMode === 'fit_long_edge'}
              aria-label="限制长边最大像素"
              onclick={() => (resizeMode = 'fit_long_edge')}
            >
              限制长边
            </button>
            <button
              type="button"
              class="pb-chip"
              class:active={resizeMode === 'exact'}
              aria-label="指定输出宽度或高度"
              onclick={() => (resizeMode = 'exact')}
            >
              指定宽高
            </button>
          </div>

          {#if resizeMode === 'percent'}
            <div class="pb-inline-fields">
              <label class="pb-num">
                <span>缩放比例 (%)</span>
                <input
                  type="number"
                  min="5"
                  max="400"
                  bind:value={resizePercent}
                  aria-label="输入批量缩放百分比"
                />
              </label>
              {#each [25, 50, 75, 150] as pct (pct)}
                <button
                  type="button"
                  class="pb-chip mono"
                  aria-label={`设为 ${pct}% 缩放`}
                  onclick={() => (resizePercent = pct)}
                >
                  {pct}%
                </button>
              {/each}
            </div>
          {:else if resizeMode === 'fit_long_edge'}
            <div class="pb-inline-fields">
              <label class="pb-num">
                <span>长边上限 (px)</span>
                <input
                  type="number"
                  min="64"
                  max="8192"
                  bind:value={resizeWidth}
                  aria-label="输入最大长边像素"
                />
              </label>
              {#each [800, 1280, 1920, 2560, 3840] as px (px)}
                <button
                  type="button"
                  class="pb-chip mono"
                  aria-label={`限制长边为 ${px} 像素`}
                  onclick={() => (resizeWidth = px)}
                >
                  {px}
                </button>
              {/each}
            </div>
          {:else if resizeMode === 'exact'}
            <div class="pb-inline-fields">
              <label class="pb-num">
                <span>宽 px (0=按高自动)</span>
                <input
                  type="number"
                  min="0"
                  max="8192"
                  bind:value={resizeWidth}
                  aria-label="输入目标宽度像素"
                />
              </label>
              <label class="pb-num">
                <span>高 px (0=按宽自动)</span>
                <input
                  type="number"
                  min="0"
                  max="8192"
                  bind:value={resizeHeight}
                  aria-label="输入目标高度像素"
                />
              </label>
            </div>
          {/if}
        </div>

        {#if mode === 'stitch_vertical' || mode === 'stitch_horizontal'}
          <div class="pb-group">
            <label class="pb-slider-row">
              <span>拼图间隔：<strong class="mono">{stitchGapPx} px</strong></span>
              <input
                type="range"
                min="0"
                max="64"
                step="2"
                bind:value={stitchGapPx}
                aria-label="调整多图拼接间隙像素"
              />
            </label>
          </div>
        {/if}

        {/if}

        {#if mode !== 'strip_privacy'}
        <div class="pb-group">
          <label class="pb-check">
            <input
              type="checkbox"
              bind:checked={renameEnabled}
              aria-label="启用批量重命名规则"
            />
            <span>{mode === 'convert_resize' ? '启用批量统一重命名（前缀 + 序号）' : '自定义合成输出文件名'}</span>
          </label>
          {#if renameEnabled}
            <div class="pb-inline-fields">
              <label class="pb-text">
                <span>文件前缀</span>
                <input
                  type="text"
                  bind:value={renamePrefix}
                  placeholder="例如：旅行照片"
                  aria-label="输入批量重命名前缀"
                />
              </label>
              {#if mode === 'convert_resize'}
                <label class="pb-num">
                  <span>起始编号</span>
                  <input
                    type="number"
                    min="0"
                    max="99999"
                    bind:value={renameStartIndex}
                    aria-label="输入起始序号"
                  />
                </label>
                <label class="pb-num">
                  <span>编号位数</span>
                  <input
                    type="number"
                    min="1"
                    max="6"
                    bind:value={renamePadDigits}
                    aria-label="输入序号补零位数"
                  />
                </label>
              {/if}
            </div>
            {#if mode === 'convert_resize' && renamePreviews.length > 0}
              <div class="pb-preview-box mono">
                {#each renamePreviews as pv (pv.before + pv.after)}
                  <div class="pb-pv-row">
                    <span>{pv.before}</span>
                    <span>→</span>
                    <strong>{pv.after}</strong>
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        </div>
        {/if}

        <div class="pb-group">
          <div class="pb-label">导出输出目录（原文件安全保留不被破坏）</div>
          <div class="pb-dir-row">
            <input
              type="text"
              readonly
              value={targetDir}
              placeholder="请选择输出文件夹…"
              aria-label="批量处理输出文件夹路径"
            />
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="浏览选择输出文件夹"
              onclick={handlePickTargetDir}
            >
              <Icon name="folder" size={13} />
              选择目录
            </button>
          </div>
        </div>

        {#if errorMsg}
          <div class="pb-alert pb-alert-err">{errorMsg}</div>
        {/if}

        {#if result}
          <div class="pb-alert pb-alert-ok">
            <div>
              <strong>处理完成：</strong>
              成功 {result.succeeded} 张
              {#if result.failed > 0}· 失败 {result.failed} 张{/if}
              · 总产出 {formatFileSize(result.totalOutputBytes)}
            </div>
            <button
              type="button"
              class="btn btn-sm btn-soft"
              aria-label="定位查看输出文件"
              onclick={handleOpenResultOutput}
            >
              查看产出
            </button>
          </div>
        {/if}
      </section>
    </div>

    <footer class="pb-foot">
      <span class="pb-foot-hint">
        已选 <strong>{checkedItems.length}</strong> 张图片 · 本地离线高速批处理
      </span>
      <div class="pb-foot-acts">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={running}
          aria-label="取消并关闭批量处理窗口"
          onclick={onClose}
        >
          关闭
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={running || checkedItems.length === 0}
          aria-label="开始执行批量图片处理"
          onclick={handleStartBatch}
        >
          {#if running}
            <Icon name="loader" size={14} />
            正在批量处理…
          {:else}
            <Icon name="zap" size={14} />
            开始批量处理
          {/if}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .pb-backdrop {
    position: fixed;
    inset: 0;
    z-index: 120;
    background: rgba(6, 10, 18, 0.72);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .pb-modal {
    width: min(920px, 100%);
    max-height: min(680px, 92vh);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: 14px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.42);
  }

  .pb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pb-head-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .pb-head-title h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }

  .pb-head-title p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pb-content {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 270px 1fr;
    overflow: hidden;
  }

  .pb-left {
    display: flex;
    flex-direction: column;
    border-inline-end: 1px solid var(--border-subtle);
    min-height: 0;
    background: var(--bg-surface-subtle);
  }

  .pb-list-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-subtle);
    font-size: 12px;
  }

  .pb-list-acts {
    display: inline-flex;
    gap: 4px;
  }

  .pb-list {
    flex: 1;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pb-list-empty {
    padding: 32px 14px;
    text-align: center;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pb-file-row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 8px;
    border-radius: 7px;
    font-size: 12px;
    cursor: pointer;
  }

  .pb-file-row:hover {
    background: var(--bg-card-hover);
  }

  .pb-file-idx {
    font-size: 10.5px;
    color: var(--text-secondary);
    min-width: 22px;
  }

  .pb-file-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }

  .pb-right {
    overflow-y: auto;
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pb-mode-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pb-tab {
    padding: 6px 11px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    cursor: pointer;
  }

  .pb-tab.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #fff;
  }

  .pb-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pb-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .pb-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pb-chip {
    padding: 5px 10px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    cursor: pointer;
  }

  .pb-chip.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .pb-slider-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
  }

  .pb-inline-fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
  }

  .pb-num,
  .pb-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pb-num input,
  .pb-text input,
  .pb-dir-row input {
    height: 30px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pb-num input {
    width: 96px;
  }

  .pb-text input {
    width: 170px;
  }

  .pb-check {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .pb-preview-box {
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    padding: 8px 10px;
    font-size: 11px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pb-pv-row {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-secondary);
  }

  .pb-pv-row strong {
    color: var(--brand-text);
  }

  .pb-dir-row {
    display: flex;
    gap: 8px;
  }

  .pb-dir-row input {
    flex: 1;
  }

  .pb-privacy-card {
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pb-privacy-head {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--status-success);
  }

  .pb-privacy-card p {
    margin: 0;
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-secondary);
  }

  .pb-alert {
    padding: 9px 12px;
    border-radius: 8px;
    font-size: 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .pb-alert-err {
    background: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: #ef4444;
  }

  .pb-alert-ok {
    background: rgba(16, 185, 129, 0.12);
    border: 1px solid rgba(16, 185, 129, 0.35);
    color: #10b981;
  }

  .pb-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 18px;
    border-top: 1px solid var(--border-subtle);
  }

  .pb-foot-hint {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pb-foot-acts {
    display: inline-flex;
    gap: 8px;
  }

  @media (max-width: 720px) {
    .pb-content {
      grid-template-columns: 1fr;
    }
    .pb-left {
      max-height: 180px;
      border-inline-end: none;
      border-bottom: 1px solid var(--border-subtle);
    }
  }
</style>
