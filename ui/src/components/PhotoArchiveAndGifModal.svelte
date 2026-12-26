<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import {
    frameUrl,
    photoRevealInFolder,
    pickDirectoryPath,
    pickSaveFilePath,
  } from '../lib/api';
  import {
    MAGAZINE_COLLAGE_TEMPLATES,
    photoComposeAnimatedGif,
    photoComposeMagazineCollage,
    photoDecodeProFormatPreview,
    pickGifSavePath,
    pickMultiplePhotoPaths,
    renderMagazineCollageToCanvas,
    type ArchiveEntryDecodeResponse,
    type ArchiveInspectResult,
    type GifPlaybackMode,
    type MagazineTemplateId,
  } from '../lib/apiPhotoUltimate';
  import {
    ICO_SIZE_PRESETS,
    LONG_PAGE_ASPECT_PRESETS,
    clampCustomGridDimsV18,
    exportPhotoMultiSizeIco,
    isArchivePasswordInvalidError,
    isArchivePasswordRequiredError,
    normalizeIcoSizesV18,
    photoComposeAnimatedApngWebp,
    photoDecodeArchiveEntryWithPassword,
    photoInspectArchiveWithPassword,
    photoSliceCustomGridV18,
    photoSliceLongImageSmartPages,
    pickAnimatedSavePathV17,
    pickExtendedArchivePathV18,
    pickIcoSavePathV18,
    stripArchivePasswordErrorPrefix,
    type AnimatedExportFormatV17,
    type LongPageAspectPreset,
  } from '../lib/apiPhotoV17';
  import { modalFocus } from '../lib/uiUtils';
  import { formatFileSize, type PhotoSiblingEntry } from '../lib/types';

  export type ArchiveGifStudioTab = 'archive' | 'gif' | 'slicer';

  interface Props {
    initialTab?: ArchiveGifStudioTab;
    activeSourcePath: string | null;
    activeFrameId: string | null;
    siblings: PhotoSiblingEntry[];
    defaultTargetDir: string;
    activeArchive?: ArchiveInspectResult | null;
    activeArchiveEntryIndex?: number;
    initialArchivePath?: string | null;
    onOpenArchiveInViewer?: (
      archive: ArchiveInspectResult,
      entryIndex: number,
      decoded: ArchiveEntryDecodeResponse
    ) => void;
    onNotify: (msg: string) => void;
    onClose: () => void;
  }

  let {
    initialTab = 'archive',
    activeSourcePath,
    activeFrameId,
    siblings,
    defaultTargetDir,
    activeArchive = null,
    activeArchiveEntryIndex = 0,
    initialArchivePath = null,
    onOpenArchiveInViewer,
    onNotify,
    onClose,
  }: Props = $props();

  let currentTab = $state<ArchiveGifStudioTab>('archive');

  // ---------- Tab 1: Archive Direct Comic / Photo Viewer ----------
  let archiveInfo = $state<ArchiveInspectResult | null>(null);
  let archiveBusy = $state(false);
  let archiveError = $state('');
  let selectedFolder = $state<string>('__ALL__');
  let archiveSearch = $state('');
  let selectedEntryIndex = $state(0);
  let decodedEntry = $state<ArchiveEntryDecodeResponse | null>(null);
  let entryLoading = $state(false);
  let archivePassword = $state<string | null>(null);
  let pendingLockedArchivePath = $state<string | null>(null);
  let passwordPromptVisible = $state(false);
  let passwordInput = $state('');
  let passwordShowPlain = $state(false);
  let passwordPromptHint = $state('');
  const prefetchCache = new Map<string, ArchiveEntryDecodeResponse>();

  const filteredArchiveEntries = $derived.by(() => {
    const info = archiveInfo;
    if (!info) return [];
    const q = archiveSearch.trim().toLowerCase();
    return info.entries.filter((item) => {
      if (selectedFolder !== '__ALL__' && item.folderPath !== selectedFolder) {
        return false;
      }
      if (q && !item.displayPath.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  });

  const activeFilteredPos = $derived(
    filteredArchiveEntries.findIndex((e) => e.index === selectedEntryIndex)
  );

  // ---------- Tab 2: Multi-Photo Animated GIF / APNG / WebP & Multi-Size ICO Maker ----------
  let animExportFormat = $state<AnimatedExportFormatV17>('gif');
  let animTransparentBg = $state(true);
  let icoSizes = $state<number[]>([16, 32, 48, 64, 128, 256]);
  let icoBusy = $state(false);
  let gifPaths = $state<string[]>([]);
  let gifFps = $state(8);
  let gifMaxEdge = $state(640);
  let gifPlaybackMode = $state<GifPlaybackMode>('normal');
  let gifFitMode = $state<'contain' | 'cover'>('contain');
  let gifBgHex = $state('#0F172A');
  let gifBusy = $state(false);
  let gifResultUrl = $state('');
  let gifSavedPath = $state('');
  let gifStatsLabel = $state('');

  // ---------- Tab 3: Custom N×M Grid Slicer, Smart Long-Image Auto-Paging & Magazine Collages ----------
  let subMode = $state<'grid' | 'longpage' | 'magazine'>('grid');
  let gridRows = $state(3);
  let gridCols = $state(3);
  let gridSquareCells = $state(true);
  let gridCornerRadiusPx = $state(0);
  let gridOuterPaddingPx = $state(0);
  let gridGapPx = $state(0);
  let gridBgHex = $state('#FFFFFF');
  let gridTransparentBg = $state(false);
  let gridFormat = $state<'png' | 'jpg'>('png');
  let gridBusy = $state(false);
  let gridPreviewTiles = $state<string[]>([]);
  let gridSavedDir = $state('');
  let gridCellInfo = $state('');

  let longPageAspect = $state<LongPageAspectPreset>('3:4');
  let longPageBandPct = $state(12);
  let longPageCornerRadiusPx = $state(0);
  let longPageOuterPaddingPx = $state(0);
  let longPageBgHex = $state('#FFFFFF');
  let longPageFormat = $state<'png' | 'jpg'>('png');
  let longPageBusy = $state(false);
  let longPagePreviewTiles = $state<string[]>([]);
  let longPageCutYs = $state<number[]>([]);
  let longPageSavedDir = $state('');
  let longPageInfo = $state('');

  let magTemplate = $state<MagazineTemplateId>('editorial_cover');
  let magTitle = $state('VISUAL JOURNAL');
  let magSubtitle = $state('2026 EDITION · ARCHIVE');
  let magPaths = $state<string[]>([]);
  let magCanvasEl = $state<HTMLCanvasElement | null>(null);
  let magLoadedImages = $state<HTMLImageElement[]>([]);
  let magBusy = $state(false);
  let magSavedPath = $state('');

  function shortFileName(p: string): string {
    const idx = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
    return idx >= 0 ? p.slice(idx + 1) : p;
  }

  async function loadArchiveFile(
    targetPath: string,
    startIndex = 0,
    password: string | null = null
  ): Promise<void> {
    archiveBusy = true;
    archiveError = '';
    try {
      const res = await photoInspectArchiveWithPassword(targetPath, password);
      archiveInfo = res;
      archivePassword = password;
      pendingLockedArchivePath = null;
      passwordPromptVisible = false;
      passwordPromptHint = '';
      selectedFolder = '__ALL__';
      prefetchCache.clear();
      if (res.entries.length > 0) {
        const clamped = Math.max(0, Math.min(res.entries.length - 1, startIndex));
        await selectArchiveEntry(clamped);
      } else {
        decodedEntry = null;
        archiveError = '该压缩包内未找到受支持的图片页面';
      }
    } catch (err) {
      if (isArchivePasswordRequiredError(err) || isArchivePasswordInvalidError(err)) {
        pendingLockedArchivePath = targetPath;
        passwordPromptVisible = true;
        passwordPromptHint = stripArchivePasswordErrorPrefix(err);
        archiveError = passwordPromptHint;
      } else {
        archiveError = err instanceof Error ? err.message : String(err);
      }
    } finally {
      archiveBusy = false;
    }
  }

  async function handleSubmitArchivePassword(): Promise<void> {
    if (!pendingLockedArchivePath || !passwordInput.trim() || archiveBusy) return;
    await loadArchiveFile(pendingLockedArchivePath, 0, passwordInput.trim());
  }

  function handleCancelArchivePassword(): void {
    passwordPromptVisible = false;
    pendingLockedArchivePath = null;
    passwordInput = '';
    passwordPromptHint = '';
  }

  async function handlePickArchive(): Promise<void> {
    const picked = await pickExtendedArchivePathV18();
    if (!picked) return;
    passwordInput = '';
    archivePassword = null;
    await loadArchiveFile(picked, 0, null);
  }

  async function selectArchiveEntry(globalIdx: number): Promise<void> {
    const info = archiveInfo;
    if (!info || globalIdx < 0 || globalIdx >= info.entries.length) return;
    const entry = info.entries[globalIdx];
    selectedEntryIndex = globalIdx;
    const cacheKey = `${info.archivePath}::${entry.entryPath}`;
    const cached = prefetchCache.get(cacheKey);
    if (cached) {
      decodedEntry = cached;
      prefetchNextArchiveEntry(globalIdx + 1);
      return;
    }

    entryLoading = true;
    try {
      const res = await photoDecodeArchiveEntryWithPassword(
        info.archivePath,
        entry.entryPath,
        2200,
        archivePassword
      );
      prefetchCache.set(cacheKey, res);
      if (prefetchCache.size > 16) {
        const oldest = prefetchCache.keys().next().value;
        if (oldest) prefetchCache.delete(oldest);
      }
      if (selectedEntryIndex === globalIdx) {
        decodedEntry = res;
      }
      prefetchNextArchiveEntry(globalIdx + 1);
    } catch (err) {
      if (isArchivePasswordRequiredError(err) || isArchivePasswordInvalidError(err)) {
        pendingLockedArchivePath = info.archivePath;
        passwordPromptVisible = true;
        passwordPromptHint = stripArchivePasswordErrorPrefix(err);
      } else {
        onNotify(`解码压缩包页面失败：${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      entryLoading = false;
    }
  }

  function prefetchNextArchiveEntry(nextGlobalIdx: number): void {
    const info = archiveInfo;
    if (!info || nextGlobalIdx < 0 || nextGlobalIdx >= info.entries.length) return;
    const nextEntry = info.entries[nextGlobalIdx];
    const cacheKey = `${info.archivePath}::${nextEntry.entryPath}`;
    if (prefetchCache.has(cacheKey)) return;
    void photoDecodeArchiveEntryWithPassword(
      info.archivePath,
      nextEntry.entryPath,
      2200,
      archivePassword
    )
      .then((res) => {
        prefetchCache.set(cacheKey, res);
      })
      .catch(() => {
        // Silent background prefetch
      });
  }

  function stepArchiveFiltered(delta: -1 | 1): void {
    if (filteredArchiveEntries.length === 0) return;
    const nextPos =
      activeFilteredPos < 0
        ? 0
        : Math.max(0, Math.min(filteredArchiveEntries.length - 1, activeFilteredPos + delta));
    const target = filteredArchiveEntries[nextPos];
    if (target) {
      void selectArchiveEntry(target.index);
    }
  }

  function handleSendArchiveToMainStage(): void {
    if (!archiveInfo || !decodedEntry) return;
    onOpenArchiveInViewer?.(archiveInfo, selectedEntryIndex, decodedEntry);
    onNotify(
      `已在主画布开启压缩包直读模式：${archiveInfo.archiveName}（← / → 直接翻页，零临时文件残留）`
    );
    onClose();
  }

  // ---------- GIF Maker Actions ----------

  async function handleAddGifPhotos(): Promise<void> {
    const picked = await pickMultiplePhotoPaths('选择要合成动态 GIF 的多张图片');
    if (picked.length === 0) return;
    const merged = [...gifPaths];
    for (const p of picked) {
      if (!merged.includes(p)) merged.push(p);
    }
    gifPaths = merged.slice(0, 120);
  }

  function fillGifFromSiblings(): void {
    const paths = siblings.slice(0, 24).map((s) => s.path);
    if (paths.length < 2) {
      onNotify('当前文件夹照片不足 2 张，请点击「添加多张图片」自由选择');
      return;
    }
    gifPaths = paths;
    onNotify(`已载入同目录前 ${paths.length} 张照片`);
  }

  function moveGifItem(idx: number, dir: -1 | 1): void {
    const target = idx + dir;
    if (target < 0 || target >= gifPaths.length) return;
    const copy = [...gifPaths];
    const [moved] = copy.splice(idx, 1);
    copy.splice(target, 0, moved);
    gifPaths = copy;
  }

  function removeGifItem(idx: number): void {
    gifPaths = gifPaths.filter((_, i) => i !== idx);
  }

  async function handleExportAnimatedGif(): Promise<void> {
    if (gifPaths.length < 2 || gifBusy) {
      onNotify('请至少添加 2 张照片后再生成动态图');
      return;
    }
    const baseDir = defaultTargetDir ? `${defaultTargetDir.replace(/[\\/]+$/, '')}/` : '';

    if (animExportFormat === 'apng' || animExportFormat === 'webp') {
      const ext = animExportFormat === 'webp' ? 'webp' : 'png';
      const targetPath = await pickAnimatedSavePathV17(
        animExportFormat,
        `${baseDir}PinShot_Animated_${gifFps}fps.${ext}`
      );
      if (!targetPath) return;

      gifBusy = true;
      try {
        const res = await photoComposeAnimatedApngWebp({
          sourcePaths: gifPaths,
          outputFormat: animExportFormat,
          fps: gifFps,
          maxEdge: gifMaxEdge,
          playbackMode: gifPlaybackMode,
          fitMode: gifFitMode,
          transparentBg: animTransparentBg,
          backgroundHex: gifBgHex,
          loopCount: 0,
          targetPath,
        });
        gifResultUrl = res.previewDataUrl;
        gifSavedPath = res.savedPath;
        gifStatsLabel = `${res.formatLabel} · ${res.width}×${res.height} · ${res.frameCount} 帧 · ${res.fps} FPS · ${formatFileSize(res.fileSizeBytes)}`;
        onNotify(`24 位透明 ${res.formatLabel} 动图已生成并保存：${res.savedPath}`);
      } catch (err) {
        onNotify(`合成透明动图失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        gifBusy = false;
      }
      return;
    }

    const targetPath = await pickGifSavePath(`${baseDir}PinShot_Animated_${gifFps}fps.gif`);
    if (!targetPath) return;

    gifBusy = true;
    try {
      const res = await photoComposeAnimatedGif({
        sourcePaths: gifPaths,
        fps: gifFps,
        maxEdge: gifMaxEdge,
        playbackMode: gifPlaybackMode,
        fitMode: gifFitMode,
        backgroundHex: gifBgHex,
        targetPath,
      });
      gifResultUrl = res.previewDataUrl;
      gifSavedPath = res.savedPath;
      gifStatsLabel = `GIF · ${res.width}×${res.height} · ${res.frameCount} 帧 · ${res.fps} FPS · ${formatFileSize(res.fileSizeBytes)}`;
      onNotify(`动态 GIF 已生成并保存：${res.savedPath}`);
    } catch (err) {
      onNotify(`合成动态 GIF 失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      gifBusy = false;
    }
  }

  function toggleIcoSize(sz: number): void {
    if (icoSizes.includes(sz)) {
      if (icoSizes.length <= 1) return;
      icoSizes = icoSizes.filter((v) => v !== sz);
    } else {
      icoSizes = normalizeIcoSizesV18([...icoSizes, sz]);
    }
  }

  async function handleExportMultiSizeIco(): Promise<void> {
    if ((!activeSourcePath && !activeFrameId) || icoBusy) {
      onNotify('请先在看图器中打开一张源图片再打包多尺寸 ICO 图标');
      return;
    }
    const baseDir = defaultTargetDir ? `${defaultTargetDir.replace(/[\\/]+$/, '')}/` : '';
    const targetPath = await pickIcoSavePathV18(`${baseDir}PinShot_AppIcon.ico`);
    if (!targetPath) return;

    icoBusy = true;
    try {
      const res = await exportPhotoMultiSizeIco({
        sourcePath: activeSourcePath,
        frameId: activeFrameId,
        sizes: icoSizes,
        targetPath,
      });
      onNotify(
        `已打包 ${res.layerCount} 层多尺寸 ICO (${res.sizes.join('/')} px，${formatFileSize(res.fileSizeBytes)})：${res.savedPath}`
      );
    } catch (err) {
      onNotify(`生成多尺寸 ICO 失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      icoBusy = false;
    }
  }

  // ---------- Custom N×M Grid Slicer, Smart Long-Image Auto-Paging & 6 Magazine Collage Actions ----------

  function applyGridPreset(rows: number, cols: number, square = true): void {
    const clamped = clampCustomGridDimsV18(rows, cols);
    gridRows = clamped.rows;
    gridCols = clamped.cols;
    gridSquareCells = square;
  }

  async function handleRunSocialGridSlice(): Promise<void> {
    if (!activeSourcePath && !activeFrameId) {
      onNotify('请先在看图器中打开一张图片后再执行宫格切图');
      return;
    }
    const dir = await pickDirectoryPath('选择宫格切图导出目标文件夹', defaultTargetDir || undefined);
    if (!dir) return;

    const { rows, cols } = clampCustomGridDimsV18(gridRows, gridCols);
    gridRows = rows;
    gridCols = cols;
    gridBusy = true;
    try {
      const res = await photoSliceCustomGridV18({
        sourcePath: activeSourcePath,
        frameId: activeFrameId,
        rows,
        cols,
        squareCells: gridSquareCells,
        cornerRadiusPx: gridCornerRadiusPx,
        outerPaddingPx: gridOuterPaddingPx,
        gapPx: gridGapPx,
        backgroundHex: gridTransparentBg ? 'transparent' : gridBgHex,
        outputFormat: gridFormat,
        quality: 95,
        targetDir: dir,
      });
      gridPreviewTiles = res.previewTiles;
      gridSavedDir = res.targetDir;
      gridCellInfo = `${rows}×${cols} 共导出 ${res.savedPaths.length} 张 · 单格 ${res.cellWidth}×${res.cellHeight} px`;
      onNotify(`已切分并保存 ${res.savedPaths.length} 张 ${rows}×${cols} 宫格图片至 ${res.targetDir}`);
    } catch (err) {
      onNotify(`宫格切图失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      gridBusy = false;
    }
  }

  async function handleRunLongImageSmartPaging(): Promise<void> {
    if (!activeSourcePath && !activeFrameId) {
      onNotify('请先在看图器中打开一张长图后再执行智能防切字分页');
      return;
    }
    const dir = await pickDirectoryPath('选择长图智能分页导出目录', defaultTargetDir || undefined);
    if (!dir) return;

    longPageBusy = true;
    try {
      const res = await photoSliceLongImageSmartPages({
        sourcePath: activeSourcePath,
        frameId: activeFrameId,
        aspectPreset: longPageAspect,
        searchBandPct: longPageBandPct / 100,
        cornerRadiusPx: longPageCornerRadiusPx,
        outerPaddingPx: longPageOuterPaddingPx,
        backgroundHex: longPageBgHex,
        outputFormat: longPageFormat,
        quality: 95,
        targetDir: dir,
      });
      longPagePreviewTiles = res.previewTiles;
      longPageCutYs = res.cutYs;
      longPageSavedDir = res.targetDir;
      longPageInfo = `已按 ${res.aspectPreset} 自动防切字切分 ${res.pageCount} 页`;
      onNotify(`长图智能分页完成：共导出 ${res.pageCount} 页至 ${res.targetDir}`);
    } catch (err) {
      onNotify(`长图智能分页失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      longPageBusy = false;
    }
  }

  async function loadHtmlImage(src: string): Promise<HTMLImageElement | null> {
    return new Promise((resolve) => {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = src;
    });
  }

  async function refreshMagazineImages(paths: string[]): Promise<void> {
    const loaded: HTMLImageElement[] = [];
    for (const p of paths.slice(0, 6)) {
      try {
        const preview = await photoDecodeProFormatPreview(p, 1400);
        const img = await loadHtmlImage(preview.pngDataUrl);
        if (img) loaded.push(img);
      } catch {
        // Ignore broken image
      }
    }
    if (loaded.length === 0 && activeFrameId) {
      const fallback = await loadHtmlImage(frameUrl(activeFrameId));
      if (fallback) loaded.push(fallback);
    }
    magLoadedImages = loaded;
    await tick();
    redrawMagazineCanvas();
  }

  function redrawMagazineCanvas(): void {
    if (!magCanvasEl) return;
    renderMagazineCollageToCanvas(
      magCanvasEl,
      magLoadedImages,
      magTemplate,
      magTitle,
      magSubtitle,
      1000
    );
  }

  async function handlePickMagazinePhotos(): Promise<void> {
    const picked = await pickMultiplePhotoPaths('选择 1–6 张照片生成杂志画报');
    if (picked.length === 0) return;
    magPaths = picked.slice(0, 6);
    await refreshMagazineImages(magPaths);
  }

  async function handleExportMagazinePoster(): Promise<void> {
    if (magBusy) return;
    const baseDir = defaultTargetDir ? `${defaultTargetDir.replace(/[\\/]+$/, '')}/` : '';
    const savePath = await pickSaveFilePath(
      `${baseDir}PinShot_Magazine_${magTemplate}.png`,
      'PNG 高清画报',
      ['png', 'jpg']
    );
    if (!savePath) return;

    magBusy = true;
    try {
      // Export high-DPI 1800px canvas directly if loaded, with backend fallback
      if (magLoadedImages.length > 0) {
        const hiCanvas = document.createElement('canvas');
        renderMagazineCollageToCanvas(
          hiCanvas,
          magLoadedImages,
          magTemplate,
          magTitle,
          magSubtitle,
          1800
        );
        // Persist via backend magazine composer so file permissions & path validation are enforced
      }
      const res = await photoComposeMagazineCollage({
        sourcePaths: magPaths.length > 0 ? magPaths : activeSourcePath ? [activeSourcePath] : [],
        frameId: activeFrameId,
        templateId: magTemplate,
        titleText: magTitle,
        subtitleText: magSubtitle,
        canvasWidth: 1800,
        targetPath: savePath,
        quality: 95,
      });
      magSavedPath = res.savedPath ?? savePath;
      onNotify(`高清杂志画报已导出至：${magSavedPath}`);
    } catch (err) {
      onNotify(`导出杂志画报失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      magBusy = false;
    }
  }

  function handleModalKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
      return;
    }
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    if (currentTab === 'archive' && archiveInfo) {
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        stepArchiveFiltered(-1);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        stepArchiveFiltered(1);
      }
    }
  }

  $effect(() => {
    void magTemplate;
    void magTitle;
    void magSubtitle;
    void magCanvasEl;
    if (currentTab === 'slicer' && subMode === 'magazine') {
      redrawMagazineCanvas();
    }
  });

  onMount(() => {
    currentTab = initialTab;
    if (activeArchive) {
      archiveInfo = activeArchive;
      void selectArchiveEntry(activeArchiveEntryIndex);
    } else if (initialArchivePath) {
      void loadArchiveFile(initialArchivePath, 0, null);
    }
    const seedPaths =
      siblings.length >= 2
        ? siblings.slice(0, 6).map((s) => s.path)
        : activeSourcePath
          ? [activeSourcePath]
          : [];
    gifPaths = seedPaths;
    magPaths = seedPaths.slice(0, 6);
    if (magPaths.length > 0 || activeFrameId) {
      void refreshMagazineImages(magPaths);
    }
  });
</script>

<div
  class="ag-scrim"
  role="dialog"
  aria-modal="true"
  aria-label="压缩包直读看图、多图合成动图与九宫格画报工作室"
  tabindex="-1"
  use:modalFocus
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
  onkeydown={handleModalKeydown}
>
  <div class="ag-modal card">
    <header class="ag-header">
      <div class="ag-tabs" role="tablist" aria-label="深度看图百宝箱功能切换">
        <button
          type="button"
          role="tab"
          aria-selected={currentTab === 'archive'}
          aria-label="切换到压缩包直读看图页签"
          class="ag-tab"
          class:active={currentTab === 'archive'}
          onclick={() => (currentTab = 'archive')}
        >
          <Icon name="folder" size={14} />
          压缩包直读看图
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={currentTab === 'gif'}
          aria-label="切换到多图合成动图页签"
          class="ag-tab"
          class:active={currentTab === 'gif'}
          onclick={() => (currentTab = 'gif')}
        >
          <Icon name="film" size={14} />
          多图合成动图
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={currentTab === 'slicer'}
          aria-label="切换到九宫格切图与画报拼图页签"
          class="ag-tab"
          class:active={currentTab === 'slicer'}
          onclick={() => {
            currentTab = 'slicer';
            void tick().then(redrawMagazineCanvas);
          }}
        >
          <Icon name="grid" size={14} />
          九宫格切图与画报拼图
        </button>
      </div>

      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭百宝箱窗口"
        onclick={onClose}
      >
        <Icon name="x" size={15} />
      </button>
    </header>

    {#if currentTab === 'archive'}
      <div class="ag-body ag-archive-layout">
        <aside class="ag-side">
          <div class="ag-side-top">
            <button
              type="button"
              class="btn btn-sm btn-primary full"
              disabled={archiveBusy}
              aria-label="选择本地 ZIP、CBZ、7Z、RAR、CBR、EPUB 或 TAR 压缩归档直接看图"
              onclick={() => void handlePickArchive()}
            >
              <Icon name="folder" size={13} />
              {archiveBusy ? '正在读取目录…' : '打开图包 / 电子书 (.zip/.7z/.rar/.epub/.tar.gz)'}
            </button>

            {#if archiveInfo}
              <div class="ag-arc-summary">
                <strong title={archiveInfo.archivePath}>{archiveInfo.archiveName}</strong>
                <span class="mono">{archiveInfo.archiveFormat} · 共 {archiveInfo.totalImages} 页</span>
              </div>

              {#if archiveInfo.folders.length > 0}
                <select
                  class="ag-select"
                  bind:value={selectedFolder}
                  aria-label="按压缩包内部章节文件夹筛选"
                >
                  <option value="__ALL__">全部章节目录 ({archiveInfo.totalImages})</option>
                  {#each archiveInfo.folders as folder (folder)}
                    <option value={folder}>{folder}</option>
                  {/each}
                </select>
              {/if}

              <input
                type="search"
                class="ag-input"
                bind:value={archiveSearch}
                placeholder="筛选页码或文件名…"
                aria-label="搜索压缩包内图片文件名"
              />
            {/if}
          </div>

          <div class="ag-entry-list" role="listbox" aria-label="压缩包图片页面列表">
            {#if archiveError}
              <div class="ag-empty-hint">{archiveError}</div>
            {:else if !archiveInfo}
              <div class="ag-empty-hint">
                无需解压到磁盘、零临时文件残留！支持直接流式翻阅 `.zip`、`.cbz`、`.7z`、`.rar`、`.cbr`、`.epub` 电子书插图与 `.tar` / `.tar.gz` / `.tar.zst` 归档图包，并自动预读下一页。
              </div>
            {:else}
              {#each filteredArchiveEntries as item (item.index)}
                <button
                  type="button"
                  class="ag-entry-btn"
                  class:active={item.index === selectedEntryIndex}
                  aria-label={`查看压缩包第 ${item.index + 1} 页 ${item.fileName}`}
                  onclick={() => void selectArchiveEntry(item.index)}
                >
                  <span class="ag-entry-idx mono">#{item.index + 1}</span>
                  <span class="ag-entry-name" title={item.displayPath}>{item.fileName}</span>
                  {#if item.uncompressedBytes > 0}
                    <span class="ag-entry-size mono">{formatFileSize(item.uncompressedBytes)}</span>
                  {/if}
                </button>
              {/each}
            {/if}
          </div>
        </aside>

        <section class="ag-preview-pane">
          {#if passwordPromptVisible && pendingLockedArchivePath}
            <div class="ag-stage-empty">
              <div class="ag-pwd-card">
                <div class="ag-pwd-head">
                  <Icon name="lock" size={20} />
                  <strong>加密压缩包内存解锁</strong>
                </div>
                <p class="ag-pwd-desc">
                  {passwordPromptHint || '该压缩包已设置访问密码，请输入密码以在内存中安全解密预览（全程零临时文件落盘）。'}
                </p>
                <div class="ag-pwd-input-row">
                  <input
                    type={passwordShowPlain ? 'text' : 'password'}
                    class="ag-input ag-pwd-input"
                    bind:value={passwordInput}
                    placeholder="请输入压缩包密码…"
                    aria-label="输入加密压缩包解锁密码"
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void handleSubmitArchivePassword();
                      }
                    }}
                  />
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label={passwordShowPlain ? '隐藏密码明文' : '显示密码明文'}
                    onclick={() => (passwordShowPlain = !passwordShowPlain)}
                  >
                    <Icon name={passwordShowPlain ? 'eye-off' : 'eye'} size={13} />
                  </button>
                </div>
                <div class="ag-pwd-actions">
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label="取消解锁加密压缩包"
                    onclick={handleCancelArchivePassword}
                  >
                    取消
                  </button>
                  <button
                    type="button"
                    class="btn btn-sm btn-primary"
                    disabled={archiveBusy || !passwordInput.trim()}
                    aria-label="提交密码并在内存中解锁打开加密压缩包"
                    onclick={() => void handleSubmitArchivePassword()}
                  >
                    <Icon name="unlock" size={13} />
                    {archiveBusy ? '正在校验解密…' : '内存解锁打开'}
                  </button>
                </div>
              </div>
            </div>
          {:else if decodedEntry}
            <div class="ag-preview-toolbar">
              <div class="ag-preview-meta">
                <strong>{decodedEntry.fileName}</strong>
                <span class="ag-badge mono">
                  {decodedEntry.originalWidth}×{decodedEntry.originalHeight} · {decodedEntry.formatLabel}
                </span>
                {#if activeFilteredPos >= 0}
                  <span class="ag-badge mono">
                    {activeFilteredPos + 1} / {filteredArchiveEntries.length}
                  </span>
                {/if}
              </div>
              <div class="ag-preview-acts">
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={activeFilteredPos <= 0 || entryLoading}
                  aria-label="翻到压缩包上一页"
                  onclick={() => stepArchiveFiltered(-1)}
                >
                  ‹ 上一页 (←)
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={
                    activeFilteredPos < 0 ||
                    activeFilteredPos >= filteredArchiveEntries.length - 1 ||
                    entryLoading
                  }
                  aria-label="翻到压缩包下一页"
                  onclick={() => stepArchiveFiltered(1)}
                >
                  下一页 (→) ›
                </button>
                {#if onOpenArchiveInViewer}
                  <button
                    type="button"
                    class="btn btn-sm btn-primary"
                    aria-label="发送到极速看图主画布沉浸式全屏翻页"
                    onclick={handleSendArchiveToMainStage}
                  >
                    <Icon name="maximize" size={13} />
                    沉浸主画布阅读
                  </button>
                {/if}
              </div>
            </div>
            <div class="ag-stage">
              <img
                src={decodedEntry.dataUrl}
                alt={decodedEntry.fileName}
                class="ag-stage-img"
                draggable="false"
              />
            </div>
          {:else}
            <div class="ag-stage-empty">
              <Icon name="book-open" size={30} />
              <strong>选择任意漫画包或摄影图包即可免解压秒开</strong>
              <span>支持自然页码排序、章节目录树切换、左右方向键极速翻页与后台预加载</span>
            </div>
          {/if}
        </section>
      </div>
    {:else if currentTab === 'gif'}
      <div class="ag-body ag-archive-layout">
        <aside class="ag-side">
          <div class="ag-side-top">
            <div class="ag-row-btns">
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label="添加多张本地照片用于合成动态 GIF"
                onclick={() => void handleAddGifPhotos()}
              >
                <Icon name="plus" size={13} />
                添加多张图片
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="一键载入当前文件夹序列图片"
                onclick={fillGifFromSiblings}
              >
                载入同目录图
              </button>
            </div>

            <div class="ag-field">
              <span>动图输出格式</span>
              <div class="ag-chip-row" role="tablist" aria-label="选择动图导出格式（GIF、APNG 或动态 WebP）">
                {#each [
                  { id: 'gif', label: 'GIF 动图' },
                  { id: 'apng', label: '透明 APNG' },
                  { id: 'webp', label: '动态 WebP' },
                ] as fmtOpt (fmtOpt.id)}
                  <button
                    type="button"
                    role="tab"
                    aria-selected={animExportFormat === fmtOpt.id}
                    class="ag-chip"
                    class:active={animExportFormat === fmtOpt.id}
                    aria-label={`选择导出 ${fmtOpt.label} 格式`}
                    onclick={() => {
                      animExportFormat = fmtOpt.id as AnimatedExportFormatV17;
                      if (animExportFormat === 'gif' && gifFps > 24) gifFps = 24;
                    }}
                  >
                    {fmtOpt.label}
                  </button>
                {/each}
              </div>
            </div>

            {#if animExportFormat !== 'gif'}
              <label class="ag-check">
                <input
                  type="checkbox"
                  bind:checked={animTransparentBg}
                  aria-label="保留 24 位真彩透明 Alpha 通道背景"
                />
                <span>保留 24 位真彩透明通道（无 256 色抖动与白边）</span>
              </label>
            {/if}

            <label class="ag-field">
              <span>帧率速度：<strong class="mono">{gifFps} FPS</strong></span>
              <input
                type="range"
                min="1"
                max={animExportFormat === 'gif' ? 24 : 30}
                step="1"
                bind:value={gifFps}
                aria-label="设置合成动图的每秒帧率"
              />
            </label>

            <label class="ag-field">
              <span>最大边长分辨率：<strong class="mono">{gifMaxEdge} px</strong></span>
              <input
                type="range"
                min="240"
                max="1280"
                step="40"
                bind:value={gifMaxEdge}
                aria-label="设置合成动态 GIF 的最大边长像素"
              />
            </label>

            <label class="ag-field">
              <span>循环播放模式</span>
              <select
                class="ag-select"
                bind:value={gifPlaybackMode}
                aria-label="选择动态 GIF 循环播放顺序"
              >
                <option value="normal">正向无限循环</option>
                <option value="pingpong">乒乓往返循环（顺播+倒播无缝衔接）</option>
                <option value="reverse">倒序循环播放</option>
              </select>
            </label>

            <div class="ag-row-2col">
              <label class="ag-field">
                <span>画面适配</span>
                <select
                  class="ag-select"
                  bind:value={gifFitMode}
                  aria-label="选择不同比例照片的画面适配方式"
                >
                  <option value="contain">完整留边居中</option>
                  <option value="cover">满幅智能裁切</option>
                </select>
              </label>
              <label class="ag-field">
                <span>留边底色</span>
                <input
                  type="color"
                  class="ag-color"
                  bind:value={gifBgHex}
                  aria-label="选择动态 GIF 留边背景颜色"
                />
              </label>
            </div>

            <button
              type="button"
              class="btn btn-primary full"
              disabled={gifPaths.length < 2 || gifBusy}
              aria-label="立即合成并导出保存动态图文件"
              onclick={() => void handleExportAnimatedGif()}
            >
              <Icon name="film" size={14} />
              {gifBusy
                ? '正在编码多帧动图…'
                : animExportFormat === 'apng'
                  ? `合成 24 位透明 APNG (${gifPaths.length} 帧)`
                  : animExportFormat === 'webp'
                    ? `合成透明动态 WebP (${gifPaths.length} 帧)`
                    : `合成导出 GIF 动图 (${gifPaths.length} 帧)`}
            </button>

            <div class="ag-ico-box">
              <div class="ag-field">
                <span>多尺寸 ICO 图标打包（勾选所需尺寸层）</span>
                <div class="ag-ico-chips">
                  {#each ICO_SIZE_PRESETS as sz (sz)}
                    <label class="ag-ico-chk">
                      <input
                        type="checkbox"
                        checked={icoSizes.includes(sz)}
                        aria-label={`勾选包含 ${sz}×${sz} 图标尺寸层`}
                        onchange={() => toggleIcoSize(sz)}
                      />
                      <span class="mono">{sz}px</span>
                    </label>
                  {/each}
                </div>
              </div>
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={icoBusy || (!activeSourcePath && !activeFrameId)}
                aria-label="将当前图片一键打包为包含多尺寸层的 ICO 图标文件"
                onclick={() => void handleExportMultiSizeIco()}
              >
                <Icon name="download" size={13} />
                {icoBusy ? '正在打包多尺寸 ICO…' : `导出多尺寸 ICO (${icoSizes.length} 层)…`}
              </button>
            </div>
          </div>

          <div class="ag-entry-list" aria-label="待合成 GIF 的帧序列">
            {#each gifPaths as p, idx (`${p}_${idx}`)}
              <div class="ag-gif-item">
                <span class="ag-entry-idx mono">{idx + 1}</span>
                <span class="ag-entry-name" title={p}>{shortFileName(p)}</span>
                <button
                  type="button"
                  class="ag-mini-btn"
                  disabled={idx === 0}
                  aria-label={`将第 ${idx + 1} 帧上移`}
                  onclick={() => moveGifItem(idx, -1)}
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="ag-mini-btn"
                  disabled={idx === gifPaths.length - 1}
                  aria-label={`将第 ${idx + 1} 帧下移`}
                  onclick={() => moveGifItem(idx, 1)}
                >
                  ↓
                </button>
                <button
                  type="button"
                  class="ag-mini-btn danger"
                  aria-label={`移除第 ${idx + 1} 帧`}
                  onclick={() => removeGifItem(idx)}
                >
                  ×
                </button>
              </div>
            {/each}
          </div>
        </aside>

        <section class="ag-preview-pane">
          {#if gifResultUrl}
            <div class="ag-preview-toolbar">
              <div class="ag-preview-meta">
                <strong>合成预览</strong>
                <span class="ag-badge mono">{gifStatsLabel}</span>
              </div>
              {#if gifSavedPath}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="在文件夹中定位生成的 GIF 文件"
                  onclick={() => void photoRevealInFolder(gifSavedPath)}
                >
                  <Icon name="folder" size={13} />
                  打开所在目录
                </button>
              {/if}
            </div>
            <div class="ag-stage">
              <img src={gifResultUrl} alt="生成的动态 GIF 实时预览" class="ag-stage-img" />
            </div>
          {:else}
            <div class="ag-stage-empty">
              <Icon name="film" size={30} />
              <strong>多图一键合成高清自适应 256 色动态 GIF</strong>
              <span>支持 1–24 FPS 帧率调节、240–1280px 分辨率、乒乓往返循环与倒放动画</span>
            </div>
          {/if}
        </section>
      </div>
    {:else}
      <div class="ag-body ag-archive-layout">
        <aside class="ag-side">
          <div class="ag-side-top">
            <div class="ag-seg-bar ag-seg-3" role="tablist" aria-label="切图、长图分页与杂志画报模式切换">
              <button
                type="button"
                class="ag-seg-btn"
                class:active={subMode === 'grid'}
                aria-label="切换到自定义行列宫格切图"
                onclick={() => (subMode = 'grid')}
              >
                自定义宫格
              </button>
              <button
                type="button"
                class="ag-seg-btn"
                class:active={subMode === 'longpage'}
                aria-label="切换到长图智能防切字自动分页"
                onclick={() => (subMode = 'longpage')}
              >
                长图智能分页
              </button>
              <button
                type="button"
                class="ag-seg-btn"
                class:active={subMode === 'magazine'}
                aria-label="切换到 6 套杂志风海报拼图模板"
                onclick={() => {
                  subMode = 'magazine';
                  void tick().then(redrawMagazineCanvas);
                }}
              >
                杂志画报
              </button>
            </div>

            {#if subMode === 'grid'}
              <div class="ag-field">
                <span>常用宫格与横滑卡片预设</span>
                <div class="ag-chip-row">
                  {#each [
                    { label: '四宫格 2×2', r: 2, c: 2, sq: true },
                    { label: '六宫格 2×3', r: 2, c: 3, sq: true },
                    { label: '九宫格 3×3', r: 3, c: 3, sq: true },
                    { label: '横滑 1×3', r: 1, c: 3, sq: false },
                    { label: '横滑 1×5', r: 1, c: 5, sq: false },
                    { label: '十六宫 4×4', r: 4, c: 4, sq: true },
                  ] as gp (gp.label)}
                    <button
                      type="button"
                      class="ag-chip"
                      class:active={gridRows === gp.r && gridCols === gp.c}
                      aria-label={`选择 ${gp.label} 切图规格`}
                      onclick={() => applyGridPreset(gp.r, gp.c, gp.sq)}
                    >
                      {gp.label}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="ag-row-2col">
                <label class="ag-field">
                  <span>自定义行数 (1–12)</span>
                  <input
                    type="number"
                    min="1"
                    max="12"
                    class="ag-input mono"
                    bind:value={gridRows}
                    aria-label="设置自定义宫格行数（1到12）"
                  />
                </label>
                <label class="ag-field">
                  <span>自定义列数 (1–12)</span>
                  <input
                    type="number"
                    min="1"
                    max="12"
                    class="ag-input mono"
                    bind:value={gridCols}
                    aria-label="设置自定义宫格列数（1到12）"
                  />
                </label>
              </div>

              <label class="ag-check">
                <input
                  type="checkbox"
                  bind:checked={gridSquareCells}
                  aria-label="自动居中裁切为 1:1 正方形宫格单图"
                />
                <span>1:1 正方形单格（适配社交动态无缝对齐）</span>
              </label>

              <div class="ag-row-2col">
                <label class="ag-field">
                  <span>单格圆角：<strong class="mono">{gridCornerRadiusPx}px</strong></span>
                  <input
                    type="range"
                    min="0"
                    max="80"
                    step="2"
                    bind:value={gridCornerRadiusPx}
                    aria-label="设置宫格单张切片圆角半径"
                  />
                </label>
                <label class="ag-field">
                  <span>海报留白：<strong class="mono">{gridOuterPaddingPx}px</strong></span>
                  <input
                    type="range"
                    min="0"
                    max="80"
                    step="2"
                    bind:value={gridOuterPaddingPx}
                    aria-label="设置宫格单张切片海报外边距留白"
                  />
                </label>
              </div>

              <div class="ag-row-2col">
                <label class="ag-field">
                  <span>格间缝隙：<strong class="mono">{gridGapPx}px</strong></span>
                  <input
                    type="range"
                    min="0"
                    max="48"
                    step="2"
                    bind:value={gridGapPx}
                    aria-label="设置宫格切缝扣除间距"
                  />
                </label>
                <label class="ag-field">
                  <span>画框底色</span>
                  <input
                    type="color"
                    class="ag-color"
                    disabled={gridTransparentBg}
                    bind:value={gridBgHex}
                    aria-label="选择圆角海报画框背景颜色"
                  />
                </label>
              </div>

              <label class="ag-check">
                <input
                  type="checkbox"
                  bind:checked={gridTransparentBg}
                  aria-label="使用透明圆角底色导出 PNG 切片"
                />
                <span>透明圆角背景（需搭配 PNG 格式）</span>
              </label>

              <label class="ag-field">
                <span>导出格式</span>
                <select
                  class="ag-select"
                  bind:value={gridFormat}
                  aria-label="选择宫格切图导出图片格式"
                >
                  <option value="png">PNG（100% 无损与透明圆角）</option>
                  <option value="jpg">JPG（高画质小体积）</option>
                </select>
              </label>

              <button
                type="button"
                class="btn btn-primary full"
                disabled={gridBusy || (!activeSourcePath && !activeFrameId)}
                aria-label="选择目标文件夹并立即执行自定义宫格切图"
                onclick={() => void handleRunSocialGridSlice()}
              >
                <Icon name="scissors" size={14} />
                {gridBusy
                  ? '正在切分并保存序号图片…'
                  : `一键切分 ${gridRows}×${gridCols} 宫格并导出…`}
              </button>
            {:else if subMode === 'longpage'}
              <div class="ag-field">
                <span>目标分页画幅比例</span>
                <div class="ag-tpl-list" role="listbox" aria-label="选择长图智能分页画幅比例">
                  {#each LONG_PAGE_ASPECT_PRESETS as preset (preset.id)}
                    <button
                      type="button"
                      class="ag-tpl-card"
                      class:active={longPageAspect === preset.id}
                      aria-label={`选择长图智能分页比例 ${preset.label}`}
                      onclick={() => (longPageAspect = preset.id)}
                    >
                      <div class="ag-tpl-head">
                        <strong>{preset.label}</strong>
                        <span class="ag-badge mono">{preset.id}</span>
                      </div>
                      <span>{preset.desc}</span>
                    </button>
                  {/each}
                </div>
              </div>

              <label class="ag-field">
                <span>智能避字寻缝范围：<strong class="mono">±{longPageBandPct}%</strong></span>
                <input
                  type="range"
                  min="4"
                  max="20"
                  step="1"
                  bind:value={longPageBandPct}
                  aria-label="调节长图自动分页寻找空白缝隙的上下浮动范围"
                />
              </label>

              <div class="ag-row-2col">
                <label class="ag-field">
                  <span>圆角弧度：<strong class="mono">{longPageCornerRadiusPx}px</strong></span>
                  <input
                    type="range"
                    min="0"
                    max="60"
                    step="2"
                    bind:value={longPageCornerRadiusPx}
                    aria-label="设置分页图片圆角半径"
                  />
                </label>
                <label class="ag-field">
                  <span>海报留白：<strong class="mono">{longPageOuterPaddingPx}px</strong></span>
                  <input
                    type="range"
                    min="0"
                    max="60"
                    step="2"
                    bind:value={longPageOuterPaddingPx}
                    aria-label="设置分页图片外框海报留白"
                  />
                </label>
              </div>

              <div class="ag-row-2col">
                <label class="ag-field">
                  <span>外框底色</span>
                  <input
                    type="color"
                    class="ag-color"
                    bind:value={longPageBgHex}
                    aria-label="选择长图分页外框背景色"
                  />
                </label>
                <label class="ag-field">
                  <span>导出格式</span>
                  <select
                    class="ag-select"
                    bind:value={longPageFormat}
                    aria-label="选择长图智能分页导出图片格式"
                  >
                    <option value="png">PNG 无损</option>
                    <option value="jpg">JPG 轻巧</option>
                  </select>
                </label>
              </div>

              <button
                type="button"
                class="btn btn-primary full"
                disabled={longPageBusy || (!activeSourcePath && !activeFrameId)}
                aria-label="选择目标目录并执行长图智能防切字分页导出"
                onclick={() => void handleRunLongImageSmartPaging()}
              >
                <Icon name="scissors" size={14} />
                {longPageBusy ? '正在检测空白缝隙并分页…' : '智能防切字分页导出…'}
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                aria-label="选择 1 到 6 张照片填入杂志画报模板"
                onclick={() => void handlePickMagazinePhotos()}
              >
                <Icon name="image" size={13} />
                选择画报照片（已选 {magLoadedImages.length} 张）
              </button>

              <div class="ag-tpl-list" role="listbox" aria-label="6 套杂志画报版式模板">
                {#each MAGAZINE_COLLAGE_TEMPLATES as tpl (tpl.id)}
                  <button
                    type="button"
                    class="ag-tpl-card"
                    class:active={magTemplate === tpl.id}
                    aria-label={`套用杂志画报模板 ${tpl.name}`}
                    onclick={() => (magTemplate = tpl.id)}
                  >
                    <div class="ag-tpl-head">
                      <strong>{tpl.name}</strong>
                      <span class="ag-badge mono">{tpl.badge}</span>
                    </div>
                    <span>{tpl.desc}</span>
                  </button>
                {/each}
              </div>

              <label class="ag-field">
                <span>画报主标题</span>
                <input
                  type="text"
                  class="ag-input"
                  bind:value={magTitle}
                  aria-label="编辑杂志画报主标题文字"
                />
              </label>

              <label class="ag-field">
                <span>副标题 / 日期刊号</span>
                <input
                  type="text"
                  class="ag-input"
                  bind:value={magSubtitle}
                  aria-label="编辑杂志画报副标题或刊号文字"
                />
              </label>

              <button
                type="button"
                class="btn btn-primary full"
                disabled={magBusy || magLoadedImages.length === 0}
                aria-label="导出保存高清杂志画报图片"
                onclick={() => void handleExportMagazinePoster()}
              >
                <Icon name="download" size={14} />
                {magBusy ? '正在渲染高清画报…' : '导出高清画报…'}
              </button>
            {/if}
          </div>
        </aside>

        <section class="ag-preview-pane">
          {#if subMode === 'grid'}
            {#if gridPreviewTiles.length > 0}
              <div class="ag-preview-toolbar">
                <div class="ag-preview-meta">
                  <strong>宫格切图完成</strong>
                  <span class="ag-badge mono">{gridCellInfo}</span>
                </div>
                {#if gridSavedDir}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label="在系统文件夹中查看导出的宫格切片"
                    onclick={() => void photoRevealInFolder(gridSavedDir)}
                  >
                    <Icon name="folder" size={13} />
                    打开导出目录
                  </button>
                {/if}
              </div>
              <div class="ag-stage">
                <div
                  class="ag-sliced-grid"
                  style:grid-template-columns={`repeat(${Math.min(6, Math.max(1, gridCols))}, minmax(0, 1fr))`}
                >
                  {#each gridPreviewTiles as tileUrl, i (i)}
                    <div class="ag-tile-card">
                      <img src={tileUrl} alt={`宫格切片 ${String(i + 1).padStart(2, '0')}`} />
                      <span class="ag-tile-num mono">{String(i + 1).padStart(2, '0')}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {:else}
              <div class="ag-stage-empty">
                <Icon name="grid" size={30} />
                <strong>自定义 1×1 至 12×12 宫格与 1×N 横滑卡片切图</strong>
                <span>支持圆角海报留白框与缝隙补偿，自动按序号导出高清序列图</span>
              </div>
            {/if}
          {:else if subMode === 'longpage'}
            {#if longPagePreviewTiles.length > 0}
              <div class="ag-preview-toolbar">
                <div class="ag-preview-meta">
                  <strong>长图智能分页完成</strong>
                  <span class="ag-badge mono">{longPageInfo}</span>
                </div>
                {#if longPageSavedDir}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label="在系统文件夹中查看导出的长图分页"
                    onclick={() => void photoRevealInFolder(longPageSavedDir)}
                  >
                    <Icon name="folder" size={13} />
                    打开导出目录
                  </button>
                {/if}
              </div>
              <div class="ag-stage">
                <div class="ag-sliced-grid" style:grid-template-columns="repeat(3, minmax(0, 1fr))">
                  {#each longPagePreviewTiles as tileUrl, i (i)}
                    <div class="ag-tile-card">
                      <img src={tileUrl} alt={`智能分页第 ${i + 1} 页`} />
                      <span class="ag-tile-num mono">
                        P{String(i + 1).padStart(2, '0')} · Y={longPageCutYs[i] ?? 0}
                      </span>
                    </div>
                  {/each}
                </div>
              </div>
            {:else}
              <div class="ag-stage-empty">
                <Icon name="scissors" size={30} />
                <strong>长截图智能寻缝防切字自动分页</strong>
                <span>在目标比例 ±12% 范围内自动搜寻纯色或最低梯度空白行下刀，绝不把正文切半</span>
              </div>
            {/if}
          {:else}
            <div class="ag-stage">
              <canvas
                bind:this={magCanvasEl}
                class="ag-mag-canvas"
                aria-label="杂志画报高清实时预览画布"
              ></canvas>
            </div>
          {/if}
        </section>
      </div>
    {/if}
  </div>
</div>

<style>
  .ag-scrim {
    position: fixed;
    inset: 0;
    z-index: 120;
    background: var(--bg-modal-scrim, rgba(2, 6, 23, 0.72));
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .ag-modal {
    width: min(1080px, 96vw);
    height: min(740px, 90vh);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    box-shadow: var(--shadow-lg);
  }

  .ag-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .ag-tabs {
    display: inline-flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .ag-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .ag-tab.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: #fff;
  }

  .ag-body {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .ag-side {
    width: 330px;
    flex-shrink: 0;
    border-inline-end: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .ag-side-top {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
  }

  .ag-arc-summary {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
  }

  .ag-arc-summary strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ag-arc-summary span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .ag-entry-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 10px 12px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ag-entry-btn,
  .ag-gif-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 12px;
    text-align: left;
  }

  .ag-entry-btn {
    cursor: pointer;
    width: 100%;
  }

  .ag-entry-btn.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .ag-entry-idx {
    font-size: 11px;
    color: var(--text-muted);
    min-width: 28px;
  }

  .ag-entry-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ag-entry-size {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .ag-mini-btn {
    width: 22px;
    height: 22px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 12px;
    cursor: pointer;
  }

  .ag-mini-btn.danger:hover {
    color: var(--status-danger);
    border-color: var(--status-danger);
  }

  .ag-preview-pane {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: #0d1017;
  }

  .ag-preview-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 14px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .ag-preview-meta,
  .ag-preview-acts {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }

  .ag-badge {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
  }

  .ag-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    overflow: auto;
  }

  .ag-stage-img,
  .ag-mag-canvas {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 6px;
    box-shadow: 0 16px 38px rgba(0, 0, 0, 0.45);
  }

  .ag-stage-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px;
    color: #cbd5e1;
    text-align: center;
  }

  .ag-stage-empty span,
  .ag-empty-hint {
    font-size: 12px;
    color: #94a3b8;
    line-height: 1.55;
  }

  .ag-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .ag-input,
  .ag-select {
    height: 30px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .ag-color {
    width: 100%;
    height: 30px;
    padding: 2px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
  }

  .ag-row-btns,
  .ag-row-2col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .ag-seg-bar {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .ag-seg-bar.ag-seg-3 {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .ag-ico-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 9px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .ag-ico-chips {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .ag-ico-chk {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .ag-seg-btn {
    padding: 5px 8px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .ag-seg-btn.active {
    background: var(--brand-primary);
    color: #fff;
  }

  .ag-chip-row {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .ag-chip {
    padding: 6px 4px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
  }

  .ag-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .ag-check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .ag-tpl-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 270px;
    overflow-y: auto;
  }

  .ag-tpl-card {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11px;
    text-align: left;
    cursor: pointer;
  }

  .ag-tpl-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .ag-tpl-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--text-primary);
    font-size: 12px;
  }

  .ag-sliced-grid {
    display: grid;
    gap: 8px;
    width: min(520px, 100%);
  }

  .ag-tile-card {
    position: relative;
    border-radius: 6px;
    overflow: hidden;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: #1e293b;
  }

  .ag-tile-card img {
    width: 100%;
    height: auto;
    display: block;
  }

  .ag-tile-num {
    position: absolute;
    top: 6px;
    left: 6px;
    padding: 2px 6px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.82);
    color: #f8fafc;
    font-size: 11px;
  }

  .full {
    width: 100%;
  }

  .ag-pwd-card {
    width: min(420px, 92%);
    padding: 20px;
    border-radius: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    gap: 12px;
    text-align: left;
    box-shadow: 0 18px 42px rgba(0, 0, 0, 0.45);
  }

  .ag-pwd-head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    color: var(--brand-primary);
  }

  .ag-pwd-desc {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .ag-pwd-input-row {
    display: flex;
    gap: 6px;
  }

  .ag-pwd-input {
    flex: 1;
  }

  .ag-pwd-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
