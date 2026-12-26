<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { subscribeEvent, thumbUrl } from '../lib/api';
  import {
    dragOutCaptureFile,
    dragOutExistingFile,
    listAnnotationProjectKeys,
    openAnnotationProjectInAnnotator,
  } from '../lib/apiCaptureUltimate';
  import { modalFocus } from '../lib/uiUtils';
  import {
    formatFileSize,
    type CaptureHistoryItem,
    type CaptureHistoryKind,
    type HistorySearchHit,
    type MultiStitchDirection,
    type OperationGuideFormat,
    type OperationGuideRequest,
    type PdfPageSizeMode,
  } from '../lib/types';

  interface Props {
    items: CaptureHistoryItem[];
    isPro: boolean;
    uploadEnabled?: boolean;
    stitching?: boolean;
    exportingPdf?: boolean;
    indexingOcr?: boolean;
    exportingGuide?: boolean;
    uploadingId?: string | null;
    onOpenLocalImage: () => void;
    onCopyItem: (item: CaptureHistoryItem) => void;
    onPinItem: (item: CaptureHistoryItem) => void;
    onOcrItem: (item: CaptureHistoryItem) => void;
    onUploadItem?: (item: CaptureHistoryItem) => void;
    onAddToShelf?: (item: CaptureHistoryItem) => void;
    onOpenVideoStudio: (item: CaptureHistoryItem) => void;
    onReAnnotateItem: (item: CaptureHistoryItem) => void;
    onEditPhotoItem?: (item: CaptureHistoryItem) => void;
    onDeleteItem: (item: CaptureHistoryItem) => void;
    onClearAll: () => void;
    onMultiStitch: (itemIds: string[], direction: MultiStitchDirection, gapPx: number) => void;
    onExportPdf?: (itemIds: string[], pageSizeMode: PdfPageSizeMode) => void;
    onSearchHistory?: (
      query: string,
      kind: CaptureHistoryKind | null
    ) => Promise<HistorySearchHit[]>;
    onBatchIndexOcr?: () => void;
    onExportGuide?: (request: OperationGuideRequest) => Promise<boolean> | void;
    onStartSopRecording?: () => void;
    onDockItems?: (selected: CaptureHistoryItem[]) => void;
    onCompareItems?: (selected: CaptureHistoryItem[]) => void;
    pendingSopGuide?: { title: string; historyIds: string[]; nonce: number } | null;
    onOpenProTab?: () => void;
    onToggleStar?: (item: CaptureHistoryItem) => void;
    onRenameItem?: (item: CaptureHistoryItem, title: string) => Promise<boolean> | void;
    onRevealItem?: (item: CaptureHistoryItem) => void;
    onExportItems?: (itemIds: string[]) => Promise<boolean> | void;
    onDeleteItemsBatch?: (itemIds: string[]) => Promise<boolean> | void;
    frameUrl?: (frameId: string) => string;
  }

  let {
    items,
    isPro,
    uploadEnabled = false,
    stitching = false,
    exportingPdf = false,
    indexingOcr = false,
    exportingGuide = false,
    uploadingId = null,
    onOpenLocalImage,
    onCopyItem,
    onPinItem,
    onOcrItem,
    onUploadItem,
    onAddToShelf,
    onOpenVideoStudio,
    onReAnnotateItem,
    onEditPhotoItem,
    onDeleteItem,
    onClearAll,
    onMultiStitch,
    onExportPdf,
    onSearchHistory,
    onBatchIndexOcr,
    onExportGuide,
    onStartSopRecording,
    onDockItems,
    onCompareItems,
    pendingSopGuide = null,
    onOpenProTab,
    onToggleStar,
    onRenameItem,
    onRevealItem,
    onExportItems,
    onDeleteItemsBatch,
  }: Props = $props();

  type FilterKind = 'all' | 'starred' | CaptureHistoryKind;

  interface GuideStepDraft {
    historyId: string;
    frameId: string;
    width: number;
    height: number;
    title: string;
    note: string;
  }

  interface HighlightSegment {
    text: string;
    match: boolean;
  }

  const FILTERS: Array<{ id: FilterKind; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'starred', label: '★ 收藏' },
    { id: 'screenshot', label: '截图' },
    { id: 'long_screenshot', label: '长截图' },
    { id: 'gif', label: 'GIF 动图' },
    { id: 'ocr', label: 'OCR 识字' },
    { id: 'recording', label: '高清录屏' },
  ];

  const GUIDE_FORMATS: Array<{ id: OperationGuideFormat; label: string; hint: string }> = [
    { id: 'html', label: '🌐 单文件高清 HTML', hint: '离线自包含高清图片与目录，微信 / 飞书直接发给同事打开' },
    { id: 'markdown', label: '📝 Markdown 文档', hint: '标准步骤文档，适配飞书 / 语雀 / Notion / GitHub' },
    { id: 'pdf', label: '📄 分页 PDF', hint: 'A4 纵向分页排版，适合正式汇报、打印与归档' },
    { id: 'long_image', label: '🖼️ 竖版长图 PNG', hint: '自动排版步骤卡片与连接箭头，适合微信群 / 飞书 / 工单直接发长图' },
  ];

  let activeFilter = $state<FilterKind>('all');
  let keyword = $state('');
  let searching = $state(false);
  let remoteHits = $state<HistorySearchHit[] | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let searchSeq = 0;

  let stitchMode = $state(false);
  let selectedIds = $state<string[]>([]);

  // Prune stale selectedIds whenever items are deleted or pruned in the background.
  $effect(() => {
    if (selectedIds.length === 0) return;
    const liveIds = new Set(items.map((it) => it.id));
    const pruned = selectedIds.filter((id) => liveIds.has(id));
    if (pruned.length !== selectedIds.length) {
      selectedIds = pruned;
    }
  });
  let stitchDirection = $state<MultiStitchDirection>('vertical');
  let stitchGapPx = $state(12);
  let pdfPageSizeMode = $state<PdfPageSizeMode>('a4_portrait');

  // Operation Guide Builder Modal State
  let guideModalOpen = $state(false);
  let guideTitle = $state('');
  let guideSubtitle = $state('');
  let guideFormat = $state<OperationGuideFormat>('html');
  let guideUploadImages = $state(false);
  let guideSteps = $state<GuideStepDraft[]>([]);
  let lastHandledSopNonce = 0;

  $effect(() => {
    const req = pendingSopGuide;
    if (!req || req.nonce === lastHandledSopNonce || req.historyIds.length === 0) return;
    const byId = new Map(items.map((it) => [it.id, it]));
    const drafts: GuideStepDraft[] = [];
    req.historyIds.forEach((id, idx) => {
      const it = byId.get(id);
      if (!it || !isImageKind(it.kind)) return;
      drafts.push({
        historyId: it.id,
        frameId: it.frameId,
        width: it.width,
        height: it.height,
        title: it.title?.trim() || `步骤 ${idx + 1}`,
        note: (it.ocrPreview || '').trim().slice(0, 180),
      });
    });
    if (drafts.length > 0) {
      lastHandledSopNonce = req.nonce;
      guideTitle = req.title || '操作步骤手册';
      guideSubtitle = '由 瞬贴 PinShot 点击自动录制生成';
      guideFormat = 'long_image';
      guideUploadImages = false;
      guideSteps = drafts;
      guideModalOpen = true;
    }
  });

  const totalImageCount = $derived(items.filter((it) => isImageKind(it.kind)).length);
  const indexedImageCount = $derived(
    items.filter((it) => isImageKind(it.kind) && Boolean(it.ocrIndexed || it.ocrPreview)).length
  );
  const unindexedImageCount = $derived(Math.max(0, totalImageCount - indexedImageCount));

  $effect(() => {
    const q = keyword.trim();
    const filter = activeFilter;

    if (searchTimer) {
      clearTimeout(searchTimer);
      searchTimer = null;
    }

    if (!q || !onSearchHistory) {
      remoteHits = null;
      searching = false;
      return;
    }

    const itemRevision = items
      .map((it) => `${it.id}:${it.ocrIndexed ? 1 : 0}:${it.ocrPreview.length}`)
      .join('|');
    void itemRevision;

    const seq = ++searchSeq;
    searching = true;
    searchTimer = setTimeout(() => {
      const kindArg: CaptureHistoryKind | null =
        filter === 'all' || filter === 'starred' ? null : filter;
      void onSearchHistory(q, kindArg)
        .then((hits) => {
          if (seq === searchSeq) {
            remoteHits = hits;
          }
        })
        .catch(() => {
          if (seq === searchSeq) {
            remoteHits = null;
          }
        })
        .finally(() => {
          if (seq === searchSeq) {
            searching = false;
          }
        });
    }, 150);
  });

  // Clearing deletes every unstarred screenshot and recording file, so it takes a second click to confirm.
  let clearArmed = $state(false);
  let clearArmTimer: ReturnType<typeof setTimeout> | null = null;
  let batchDeleteArmed = $state(false);
  let batchDeleteArmTimer: ReturnType<typeof setTimeout> | null = null;
  const DRAG_OUT_THRESHOLD_PX = 6;
  let editableProjectKeys = $state<Set<string>>(new Set());
  let projectLookupSeq = 0;
  let unlistenProjectsUpdated: (() => void) | null = null;
  let thumbDragCleanup: (() => void) | null = null;
  let historyActionTip = $state('');
  let historyTipTimer: ReturnType<typeof setTimeout> | null = null;

  function showHistoryTip(msg: string): void {
    historyActionTip = msg;
    if (historyTipTimer) clearTimeout(historyTipTimer);
    historyTipTimer = setTimeout(() => {
      historyActionTip = '';
      historyTipTimer = null;
    }, 2400);
  }

  function itemCandidateProjectKeys(item: CaptureHistoryItem): string[] {
    return [item.id, item.filePath, item.frameId].filter((v) => Boolean(v && v.trim()));
  }

  function hasEditableVectorProject(item: CaptureHistoryItem): boolean {
    if (!isImageKind(item.kind)) return false;
    return itemCandidateProjectKeys(item).some((k) => editableProjectKeys.has(k));
  }

  function resolveEditableProjectKey(item: CaptureHistoryItem): string {
    for (const k of itemCandidateProjectKeys(item)) {
      if (editableProjectKeys.has(k)) return k;
    }
    return item.id || item.filePath || item.frameId;
  }

  async function refreshVisibleEditableProjects(entries: Array<{ item: CaptureHistoryItem }>): Promise<void> {
    const seq = ++projectLookupSeq;
    const keys: string[] = [];
    for (const entry of entries) {
      if (!isImageKind(entry.item.kind)) continue;
      for (const k of itemCandidateProjectKeys(entry.item)) {
        if (!keys.includes(k)) keys.push(k);
      }
    }
    if (keys.length === 0) {
      if (seq === projectLookupSeq) editableProjectKeys = new Set();
      return;
    }
    const matched = await listAnnotationProjectKeys(keys).catch(() => [] as string[]);
    if (seq === projectLookupSeq) {
      editableProjectKeys = new Set(matched);
    }
  }

  async function handleOpenVectorLayers(item: CaptureHistoryItem): Promise<void> {
    try {
      await openAnnotationProjectInAnnotator(resolveEditableProjectKey(item));
      showHistoryTip(`已载入「${item.title}」非破坏矢量图层，可自由移动、改字或删打码`);
    } catch (err) {
      showHistoryTip(`打开矢量图层失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }

  async function triggerHistoryFileDragOut(item: CaptureHistoryItem): Promise<void> {
    try {
      if (item.filePath && item.filePath.trim()) {
        await dragOutExistingFile(item.filePath, item.id);
      } else {
        await dragOutCaptureFile({
          itemId: item.id,
          frameId: item.frameId || null,
          filePath: item.filePath || null,
        });
      }
    } catch {
      try {
        await dragOutCaptureFile({
          itemId: item.id,
          frameId: item.frameId || null,
          filePath: item.filePath || null,
        });
      } catch (err) {
        showHistoryTip(`直拖发送文件未完成：${err instanceof Error ? err.message : String(err)}`);
      }
    }
  }

  function handleHistoryThumbPointerDown(e: PointerEvent, item: CaptureHistoryItem): void {
    if (e.button !== 0 || stitchMode) return;
    const targetEl = e.target as HTMLElement | null;
    if (targetEl?.closest('button')) return;

    if (thumbDragCleanup) {
      thumbDragCleanup();
      thumbDragCleanup = null;
    }
    const startX = e.clientX;
    const startY = e.clientY;
    let triggered = false;

    const cleanup = (): void => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (thumbDragCleanup === cleanup) {
        thumbDragCleanup = null;
      }
    };

    const onMove = (pe: PointerEvent): void => {
      if (triggered) return;
      if (Math.hypot(pe.clientX - startX, pe.clientY - startY) > DRAG_OUT_THRESHOLD_PX) {
        triggered = true;
        cleanup();
        void triggerHistoryFileDragOut(item);
      }
    };

    const onUp = (): void => {
      cleanup();
    };

    thumbDragCleanup = cleanup;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }

  onMount(() => {
    let active = true;
    void subscribeEvent('annotation-projects-updated', () => {
      if (active) {
        void refreshVisibleEditableProjects(visibleEntries);
      }
    }).then((fn) => {
      if (!active) fn();
      else unlistenProjectsUpdated = fn;
    });
    return () => {
      active = false;
      if (unlistenProjectsUpdated) {
        unlistenProjectsUpdated();
        unlistenProjectsUpdated = null;
      }
    };
  });

  function resetBatchDeleteArm(): void {
    batchDeleteArmed = false;
    if (batchDeleteArmTimer) {
      clearTimeout(batchDeleteArmTimer);
      batchDeleteArmTimer = null;
    }
  }

  function handleClearClick(): void {
    if (unstarredCount <= 0) return;
    if (!clearArmed) {
      clearArmed = true;
      if (clearArmTimer) clearTimeout(clearArmTimer);
      clearArmTimer = setTimeout(() => {
        clearArmed = false;
        clearArmTimer = null;
      }, 4000);
      return;
    }
    clearArmed = false;
    if (clearArmTimer) {
      clearTimeout(clearArmTimer);
      clearArmTimer = null;
    }
    onClearAll();
  }

  onDestroy(() => {
    searchSeq += 1;
    if (searchTimer) {
      clearTimeout(searchTimer);
      searchTimer = null;
    }
    if (clearArmTimer) {
      clearTimeout(clearArmTimer);
      clearArmTimer = null;
    }
    if (historyTipTimer) {
      clearTimeout(historyTipTimer);
      historyTipTimer = null;
    }
    if (thumbDragCleanup) {
      thumbDragCleanup();
      thumbDragCleanup = null;
    }
    if (unlistenProjectsUpdated) {
      unlistenProjectsUpdated();
      unlistenProjectsUpdated = null;
    }
    resetBatchDeleteArm();
  });

  const HISTORY_PAGE_SIZE = 60;
  let visibleLimit = $state(HISTORY_PAGE_SIZE);

  $effect(() => {
    void activeFilter;
    void keyword;
    visibleLimit = HISTORY_PAGE_SIZE;
  });

  const displayEntries = $derived.by<Array<{ item: CaptureHistoryItem; snippet: string }>>(() => {
    const q = keyword.trim();
    if (q.length > 0 && remoteHits !== null) {
      // Keep remote search results synchronized with live star / rename / delete mutations in `items`.
      const liveById = new Map(items.map((it) => [it.id, it]));
      const synced: Array<{ item: CaptureHistoryItem; snippet: string }> = [];
      for (const hit of remoteHits) {
        const live = liveById.get(hit.item.id);
        if (!live) continue;
        if (activeFilter === 'starred' && !live.starred) continue;
        synced.push({
          item: live,
          snippet: hit.snippet || live.ocrPreview || '',
        });
      }
      return synced;
    }
    const kw = q.toLowerCase();
    return items
      .filter((item) => {
        if (activeFilter === 'starred') {
          if (!item.starred) return false;
        } else if (activeFilter !== 'all' && item.kind !== activeFilter) {
          return false;
        }
        if (kw.length > 0) {
          const ocrPart = isPro ? `${item.ocrPreview} ${item.ocrFullText ?? ''}` : '';
          const hay = `${item.title} ${item.filePath} ${ocrPart}`.toLowerCase();
          if (!hay.includes(kw)) return false;
        }
        return true;
      })
      .map((item) => ({
        item,
        snippet: item.ocrPreview || '',
      }));
  });

  const visibleEntries = $derived(displayEntries.slice(0, visibleLimit));
  const remainingEntryCount = $derived(Math.max(0, displayEntries.length - visibleEntries.length));

  $effect(() => {
    const entries = visibleEntries;
    void refreshVisibleEditableProjects(entries);
  });

  const compiledHighlight = $derived.by<{ re: RegExp; lowerSet: Set<string> } | null>(() => {
    const terms = keyword
      .trim()
      .split(/\s+/)
      .map((t) => t.trim())
      .filter((t) => t.length > 0);
    if (terms.length === 0) return null;
    const escaped = [...terms]
      .sort((a, b) => b.length - a.length)
      .map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
    return {
      re: new RegExp(`(${escaped.join('|')})`, 'gi'),
      lowerSet: new Set(terms.map((t) => t.toLowerCase())),
    };
  });

  function highlightSnippetTokens(text: string): HighlightSegment[] {
    if (!text) return [];
    const compiled = compiledHighlight;
    if (!compiled) {
      return [{ text, match: false }];
    }
    const parts = text.split(compiled.re).filter((p) => p.length > 0);
    return parts.map((part) => ({
      text: part,
      match: compiled.lowerSet.has(part.toLowerCase()),
    }));
  }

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

  const MAX_BATCH_SELECT = 200;

  const selectedImageIds = $derived.by(() => {
    const byId = new Map(items.map((it) => [it.id, it]));
    return selectedIds.filter((id) => {
      const it = byId.get(id);
      return Boolean(it && isImageKind(it.kind));
    });
  });

  function toggleSelect(item: CaptureHistoryItem): void {
    resetBatchDeleteArm();
    const idx = selectedIds.indexOf(item.id);
    if (idx >= 0) {
      selectedIds = selectedIds.filter((id) => id !== item.id);
    } else if (selectedIds.length < MAX_BATCH_SELECT) {
      selectedIds = [...selectedIds, item.id];
    }
  }

  const selectedIndexMap = $derived.by(() => {
    const map = new Map<string, number>();
    for (let i = 0; i < selectedIds.length; i += 1) {
      map.set(selectedIds[i], i);
    }
    return map;
  });

  const allFilteredSelected = $derived.by(() => {
    const limit = Math.min(displayEntries.length, MAX_BATCH_SELECT);
    if (limit === 0) return false;
    for (let i = 0; i < limit; i += 1) {
      if (!selectedIndexMap.has(displayEntries[i].item.id)) return false;
    }
    return true;
  });

  function toggleSelectAllFiltered(): void {
    resetBatchDeleteArm();
    const filteredIds = displayEntries.slice(0, MAX_BATCH_SELECT).map((e) => e.item.id);
    selectedIds = allFilteredSelected ? [] : filteredIds;
  }

  function toggleStitchMode(): void {
    stitchMode = !stitchMode;
    resetBatchDeleteArm();
    if (!stitchMode) {
      selectedIds = [];
    }
  }

  function runStitch(): void {
    if (selectedImageIds.length < 2 || selectedImageIds.length > 6) return;
    onMultiStitch([...selectedImageIds], stitchDirection, stitchGapPx);
    stitchMode = false;
    selectedIds = [];
  }

  function runExportPdf(): void {
    if (!onExportPdf || selectedImageIds.length < 1 || selectedImageIds.length > 50) return;
    onExportPdf([...selectedImageIds], pdfPageSizeMode);
    stitchMode = false;
    selectedIds = [];
  }

  function openGuideBuilder(): void {
    if (selectedImageIds.length < 1 || selectedImageIds.length > 50) return;
    const now = new Date();
    const pad = (n: number): string => String(n).padStart(2, '0');
    const dateStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
    guideTitle = `操作指南 ${dateStr}`;
    guideSubtitle = '';
    guideFormat = 'html';
    guideUploadImages = false;

    const byId = new Map(items.map((it) => [it.id, it]));
    const drafts: GuideStepDraft[] = [];
    selectedImageIds.forEach((id, idx) => {
      const it = byId.get(id);
      if (!it || !isImageKind(it.kind)) return;
      const defaultNote = (it.ocrPreview || '').trim().slice(0, 180);
      drafts.push({
        historyId: it.id,
        frameId: it.frameId,
        width: it.width,
        height: it.height,
        title: it.title?.trim() || `步骤 ${idx + 1}`,
        note: defaultNote,
      });
    });
    if (drafts.length === 0) return;
    guideSteps = drafts;
    guideModalOpen = true;
  }

  function moveGuideStep(index: number, delta: -1 | 1): void {
    const nextIdx = index + delta;
    if (nextIdx < 0 || nextIdx >= guideSteps.length) return;
    const copy = [...guideSteps];
    const [moved] = copy.splice(index, 1);
    copy.splice(nextIdx, 0, moved);
    guideSteps = copy;
  }

  function removeGuideStep(index: number): void {
    guideSteps = guideSteps.filter((_, i) => i !== index);
  }

  async function submitGuideExport(): Promise<void> {
    if (!onExportGuide || guideSteps.length === 0 || exportingGuide) return;
    const req: OperationGuideRequest = {
      title: guideTitle.trim() || '操作指南',
      subtitle: guideSubtitle.trim(),
      format: guideFormat,
      steps: guideSteps.map((s, idx) => ({
        historyId: s.historyId,
        title: s.title.trim() || `步骤 ${idx + 1}`,
        note: s.note.trim(),
      })),
      uploadImages: guideFormat === 'markdown' && uploadEnabled && guideUploadImages,
    };
    const ok = await onExportGuide(req);
    if (ok !== false) {
      guideModalOpen = false;
      stitchMode = false;
      selectedIds = [];
    }
  }

  // Inline rename: click the title, Enter or leaving the field saves, Esc cancels.
  let renamingId = $state<string | null>(null);
  let renameDraft = $state('');
  let renameSaving = false;

  function startRename(item: CaptureHistoryItem): void {
    if (!onRenameItem) return;
    renamingId = item.id;
    renameDraft = item.title;
  }

  async function commitRename(item: CaptureHistoryItem): Promise<void> {
    if (renamingId !== item.id || renameSaving) return;
    const next = renameDraft.trim();
    if (!next || next === item.title || !onRenameItem) {
      renamingId = null;
      return;
    }
    renameSaving = true;
    try {
      const ok = await onRenameItem(item, next);
      if (ok !== false) renamingId = null;
    } finally {
      renameSaving = false;
    }
  }

  function handleRenameKeyDown(e: KeyboardEvent, item: CaptureHistoryItem): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commitRename(item);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      renamingId = null;
    }
  }

  function focusOnMount(node: HTMLInputElement): void {
    requestAnimationFrame(() => {
      node.focus();
      node.select();
    });
  }

  async function runExportToFolder(): Promise<void> {
    if (!onExportItems || selectedIds.length < 1) return;
    const ok = await onExportItems([...selectedIds]);
    if (ok !== false) {
      stitchMode = false;
      selectedIds = [];
      resetBatchDeleteArm();
    }
  }

  async function handleBatchDeleteClick(): Promise<void> {
    if (!onDeleteItemsBatch || selectedIds.length < 1) return;
    if (!batchDeleteArmed) {
      batchDeleteArmed = true;
      if (batchDeleteArmTimer) clearTimeout(batchDeleteArmTimer);
      batchDeleteArmTimer = setTimeout(() => {
        batchDeleteArmed = false;
        batchDeleteArmTimer = null;
      }, 4000);
      return;
    }
    resetBatchDeleteArm();
    const ok = await onDeleteItemsBatch([...selectedIds]);
    if (ok !== false) {
      selectedIds = [];
      stitchMode = false;
    }
  }

  const starredCount = $derived(items.filter((it) => it.starred).length);
  const unstarredCount = $derived(Math.max(0, items.length - starredCount));

  function formatTime(ms: number): string {
    if (!ms) return '';
    const d = new Date(ms);
    const pad = (n: number): string => String(n).padStart(2, '0');
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  function handleGuideKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (guideModalOpen && e.key === 'Escape' && !exportingGuide) {
      e.stopPropagation();
      guideModalOpen = false;
    } else if (stitchMode && !guideModalOpen && !renamingId && e.key === 'Escape') {
      e.stopPropagation();
      toggleStitchMode();
    }
  }
</script>

<svelte:window onkeydown={handleGuideKeyDown} />

<div class="tab-wrap">
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">历史记录与图文操作手册</h2>
      <p class="studio-header-sub">
        共 {items.length} 条本地记录（支持最多 1,000 条） · 全部存储于您的本机目录
        {#if totalImageCount > 0}
          · 文字索引 <strong class="mono">{indexedImageCount}/{totalImageCount}</strong>
        {/if}
      </p>
    </div>

    <div class="studio-header-actions">
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="打开本地图片进行标注"
        onclick={onOpenLocalImage}
      >
        <Icon name="folder" size={14} />
        打开本地图片
      </button>

      {#if onBatchIndexOcr && totalImageCount > 0}
        <button
          type="button"
          class="btn btn-soft"
          disabled={indexingOcr || unindexedImageCount === 0}
          title={unindexedImageCount === 0
            ? '所有历史截图均已建立本地文字搜索索引'
            : `为未索引的 ${unindexedImageCount} 张历史截图后台建立离线文字索引`}
          aria-label="为历史截图批量建立离线文字搜索索引"
          onclick={onBatchIndexOcr}
        >
          {#if indexingOcr}
            <Icon name="loader" size={13} />
            正在建立索引…
          {:else if unindexedImageCount === 0}
            <Icon name="check" size={13} />
            文字索引已就绪
          {:else}
            <Icon name="zap" size={13} />
            批量建立文字索引 ({unindexedImageCount})
          {/if}
          {#if !isPro}<span class="badge-pro">PRO</span>{/if}
        </button>
      {/if}

      {#if onStartSopRecording}
        <button
          type="button"
          class="btn btn-primary"
          title="正常点一遍操作流程，自动抓图画红框并生成图文 SOP 手册"
          aria-label="开启鼠标点击自动录制 SOP 步骤手册"
          onclick={onStartSopRecording}
        >
          <Icon name="camera" size={13} />
          点击自动录制 SOP
          {#if !isPro}<span class="badge-pro">PRO</span>{/if}
        </button>
      {/if}

      <button
        type="button"
        class="btn"
        class:btn-primary={stitchMode}
        class:btn-soft={!stitchMode}
        aria-label="切换多选批处理模式：导出文件夹、操作手册、多图拼图、导出 PDF 或批量删除"
        onclick={toggleStitchMode}
      >
        <Icon name="book-open" size={13} />
        {stitchMode ? '退出多选模式' : '多选批处理'}
      </button>

      {#if items.length > 0}
        <button
          type="button"
          class="btn btn-danger"
          disabled={unstarredCount === 0}
          aria-label={unstarredCount === 0
            ? '当前全部记录均已收藏，暂无未收藏记录可清空'
            : clearArmed
              ? `再次点击确认删除 ${unstarredCount} 条未收藏的历史记录及其文件`
              : '清空未收藏的本地历史记录与缓存'}
          title={unstarredCount === 0
            ? '全部记录均已收藏，暂无未收藏记录可清空'
            : '会删除未收藏的截图与录屏文件（已收藏的保留），需再次点击确认'}
          onclick={handleClearClick}
        >
          {clearArmed ? `确认删除 ${unstarredCount} 条？` : '清空历史'}
        </button>
      {/if}
    </div>
  </header>

  {#if stitchMode}
    <div class="stitch-bar card">
      <div class="stitch-info">
        <strong>多选批处理（导出文件夹 / 批量删除 / 操作手册 / 拼图 / PDF）</strong>
        <span>
          已选 {selectedIds.length} 项（其中图片 {selectedImageIds.length} 张 · 支持全选截图/GIF/录屏批量导出或删除 · Esc 退出）
        </span>
      </div>

      <div class="stitch-controls">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={displayEntries.length === 0}
          aria-label="全选或取消全选当前筛选出的历史记录"
          onclick={toggleSelectAllFiltered}
        >
          {allFilteredSelected
            ? '取消全选'
            : `全选当前 (${Math.min(displayEntries.length, MAX_BATCH_SELECT)})`}
        </button>

        {#if onExportItems}
          <button
            type="button"
            class="btn btn-soft"
            disabled={selectedIds.length < 1}
            title="把选中的图片、GIF 或录屏按标题名称复制到指定文件夹（不覆盖已有文件）"
            aria-label="将选中的历史文件批量导出到文件夹"
            onclick={() => void runExportToFolder()}
          >
            <Icon name="download" size={13} />
            导出到文件夹 ({selectedIds.length})
          </button>
        {/if}

        {#if onDeleteItemsBatch}
          <button
            type="button"
            class="btn btn-danger"
            disabled={selectedIds.length < 1}
            title="批量删除所选历史记录与本地文件（需再次点击确认）"
            aria-label={batchDeleteArmed
              ? `再次点击确认批量删除已选的 ${selectedIds.length} 条记录`
              : `批量删除已选的 ${selectedIds.length} 条历史记录`}
            onclick={() => void handleBatchDeleteClick()}
          >
            {batchDeleteArmed ? `确认删除 ${selectedIds.length} 项？` : `批量删除 (${selectedIds.length})`}
          </button>
        {/if}

        {#if onCompareItems}
          <button
            type="button"
            class="btn btn-soft"
            disabled={selectedImageIds.length < 1 || selectedImageIds.length > 2}
            aria-label="对选中的 1 至 2 张截图打开双图分屏与滑动卷帘对比"
            onclick={() => {
              const byId = new Map(items.map((it) => [it.id, it]));
              const picked = selectedImageIds
                .map((id) => byId.get(id))
                .filter((x): x is CaptureHistoryItem => Boolean(x));
              if (picked.length > 0) onCompareItems(picked);
            }}
          >
            ◫ 双图对比 ({selectedImageIds.length})
          </button>
        {/if}

        {#if onDockItems}
          <button
            type="button"
            class="btn btn-secondary"
            disabled={selectedImageIds.length < 1}
            aria-label="将选中的历史截图送入侧边分屏停靠栏"
            onclick={() => {
              const byId = new Map(items.map((it) => [it.id, it]));
              const picked = selectedImageIds
                .map((id) => byId.get(id))
                .filter((x): x is CaptureHistoryItem => Boolean(x));
              if (picked.length > 0) onDockItems(picked);
            }}
          >
            送入分屏栏 ({selectedImageIds.length})
          </button>
        {/if}

        {#if onExportGuide}
          <button
            type="button"
            class="btn btn-primary"
            disabled={selectedImageIds.length < 1 || selectedImageIds.length > 50 || exportingGuide}
            aria-label="将选中截图编排并生成图文操作手册"
            onclick={openGuideBuilder}
          >
            📘 生成操作手册 ({selectedImageIds.length})
            {#if !isPro}<span class="badge-pro">PRO</span>{/if}
          </button>
          <span class="bar-divider" aria-hidden="true"></span>
        {/if}

        <div class="seg">
          <button
            type="button"
            class="seg-btn"
            class:active={stitchDirection === 'vertical'}
            aria-label="纵向拼图"
            onclick={() => (stitchDirection = 'vertical')}
          >
            ↕ 纵向
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={stitchDirection === 'horizontal'}
            aria-label="横向拼图"
            onclick={() => (stitchDirection = 'horizontal')}
          >
            ↔ 横向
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
          class="btn btn-secondary"
          disabled={selectedImageIds.length < 2 || selectedImageIds.length > 6 || stitching}
          aria-label="立即合成多图拼图"
          onclick={runStitch}
        >
          {stitching ? '拼接中…' : `🧩 拼图 (${selectedImageIds.length})`}
          {#if !isPro}<span class="badge-pro">PRO</span>{/if}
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
              A4
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={pdfPageSizeMode === 'fit_image'}
              aria-label="PDF 页面按原图自适应尺寸"
              onclick={() => (pdfPageSizeMode = 'fit_image')}
            >
              原图
            </button>
          </div>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={selectedImageIds.length < 1 || selectedImageIds.length > 50 || exportingPdf}
            aria-label="将选中图片合并导出为多页 PDF 文件"
            onclick={runExportPdf}
          >
            {exportingPdf ? '生成中…' : `📄 PDF (${selectedImageIds.length})`}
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
          {f.id === 'starred' && starredCount > 0 ? `${f.label} (${starredCount})` : f.label}
        </button>
      {/each}
    </div>

      <div class="search-wrap">
        <span class="search-icon"><Icon name="search" size={14} /></span>
        <input
          type="search"
          class="search-input"
          bind:value={keyword}
          placeholder="搜截图里的字、标题或内容…"
          aria-label="搜索历史截图中的文字、标题或文件路径"
        />
        {#if keyword.trim().length > 0}
          <span class="search-meta mono">
            {searching ? '搜索中…' : `${displayEntries.length} 条命中`}
          </span>
        {/if}
      </div>
  </div>

  {#if historyActionTip}
    <div class="pro-search-hint card" role="status">{historyActionTip}</div>
  {/if}

  {#if !isPro && keyword.trim().length > 0}
    <div class="pro-search-hint card" role="note">
      <span>当前免费版仅匹配标题与文件名；升级专业版即可秒搜全部截图画面里的中英文文字。</span>
      {#if onOpenProTab}
        <button
          type="button"
          class="btn btn-sm btn-primary"
          aria-label="前往了解专业版全文文字搜索"
          onclick={onOpenProTab}
        >
          了解专业版 →
        </button>
      {/if}
    </div>
  {/if}

  {#if displayEntries.length === 0}
    <div class="empty card">
      <div class="empty-icon">
        {keyword.trim().length > 0 ? '🔍' : activeFilter === 'starred' ? '★' : '🗂'}
      </div>
      <h3>
        {keyword.trim().length > 0
          ? '未找到匹配的历史记录'
          : activeFilter === 'starred'
            ? '暂无收藏记录'
            : activeFilter !== 'all'
              ? '当前分类暂无记录'
              : '暂无捕获记录'}
      </h3>
      <p>
        {#if keyword.trim().length > 0}
          试试更换关键词；若刚升级专业版，可点击右上角「批量建立文字索引」为旧截图建立离线全文索引。
        {:else if activeFilter === 'starred'}
          点击任意历史卡片缩略图右下角的 ☆ 即可收藏，自动清理、数量上限与清空历史都会永久保留已收藏内容。
        {:else}
          按下 <kbd class="studio-kbd">F1</kbd> 开始区域截图，或点击上方「打开本地图片」载入现有图片。
        {/if}
      </p>
    </div>
  {:else}
    <div class="grid">
      {#each visibleEntries as entry (entry.item.id)}
        {@const item = entry.item}
        {@const selectIdx = selectedIndexMap.get(item.id) ?? -1}
        <article
          class="hist-card card"
          class:selected={selectIdx >= 0}
          class:is-starred={Boolean(item.starred)}
        >
          {#if stitchMode}
            <button
              type="button"
              class="thumb-wrap thumb-selectable"
              aria-label={`选择或取消记录 ${item.title}`}
              onclick={() => toggleSelect(item)}
            >
              {#if item.frameId}
                <img
                  src={thumbUrl(item.frameId)}
                  alt={item.title}
                  class="thumb-img"
                  loading="lazy"
                  decoding="async"
                />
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
            {@const hasVectorProj = hasEditableVectorProject(item)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="thumb-wrap thumb-draggable"
              title="按住缩略图可直拖发送文件到聊天窗口、文档或桌面"
              onpointerdown={(e) => handleHistoryThumbPointerDown(e, item)}
            >
              {#if item.frameId}
                <img
                  src={thumbUrl(item.frameId)}
                  alt={item.title}
                  class="thumb-img"
                  draggable="false"
                  loading="lazy"
                  decoding="async"
                />
              {:else}
                <div class="thumb-placeholder">
                  <span>{item.kind === 'recording' ? '🎬' : item.kind === 'gif' ? '🎞' : '🖼'}</span>
                  <span class="mono">{item.width}×{item.height}</span>
                </div>
              {/if}

              <span class="kind-pill">{kindLabel(item.kind)}</span>
              {#if hasVectorProj}
                <span
                  class="layer-editable-pill"
                  title="已保存纯净底图与非破坏矢量标注图层，可随时二次移箭头、改字、删打码"
                >
                  图层可改
                </span>
              {/if}
              {#if isImageKind(item.kind) && item.ocrIndexed}
                <span class="indexed-pill" title="已建立本地文字搜索索引">字</span>
              {/if}
              <span class="drag-grip-pill" aria-hidden="true">
                ⠿ 按住缩略图可直拖发送文件
              </span>
              {#if onToggleStar}
                <button
                  type="button"
                  class="star-btn"
                  class:on={item.starred}
                  title={item.starred ? '取消收藏' : '收藏：自动清理、数量上限和清空历史都不会删除它'}
                  aria-label={item.starred ? `取消收藏 ${item.title}` : `收藏 ${item.title}`}
                  aria-pressed={Boolean(item.starred)}
                  onclick={() => onToggleStar(item)}
                >
                  {item.starred ? '★' : '☆'}
                </button>
              {/if}
            </div>
          {/if}

          <div class="card-body">
            {#if renamingId === item.id}
              <input
                class="card-title-input"
                type="text"
                maxlength="120"
                bind:value={renameDraft}
                aria-label={`重命名 ${item.title}`}
                use:focusOnMount
                onkeydown={(e) => handleRenameKeyDown(e, item)}
                onblur={() => void commitRename(item)}
              />
            {:else if onRenameItem && !stitchMode}
              <button
                type="button"
                class="card-title card-title-btn"
                title={`${item.title}（点击重命名）`}
                aria-label={`重命名 ${item.title}`}
                onclick={() => startRename(item)}
              >
                {item.title}
              </button>
            {:else}
              <div class="card-title" title={item.title}>{item.title}</div>
            {/if}
            <div class="card-meta mono">
              <span>{item.width}×{item.height}</span>
              <span>{formatFileSize(item.fileSizeBytes)}</span>
              <span>{formatTime(item.createdAt)}</span>
            </div>

            {#if entry.snippet}
              <p class="ocr-snippet" data-i18n-skip class:hit-snippet={keyword.trim().length > 0}>
                {#each highlightSnippetTokens(entry.snippet) as seg}
                  {#if seg.match}
                    <mark class="ocr-mark">{seg.text}</mark>
                  {:else}
                    {seg.text}
                  {/if}
                {/each}
              </p>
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
                {#if onUploadItem}
                  <button
                    type="button"
                    class="btn btn-sm btn-soft"
                    disabled={uploadingId === item.id}
                    title="上传录屏视频至已配置的云盘 / NAS 并复制链接"
                    aria-label={`将 ${item.title} 上传到云盘或 NAS`}
                    onclick={() => onUploadItem(item)}
                  >
                    {uploadingId === item.id ? '上传中…' : '☁ 上传'}
                  </button>
                {/if}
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
                  {#if hasEditableVectorProject(item)}
                    <button
                      type="button"
                      class="btn btn-sm btn-primary"
                      title="还原纯净无损底图与全部可编辑矢量标注图层（移箭头、改文字、删打码、换样机外壳）"
                      aria-label={`二次编辑 ${item.title} 的非破坏矢量图层`}
                      onclick={() => void handleOpenVectorLayers(item)}
                    >
                      二次编辑图层
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label={`重新标注 ${item.title}`}
                    onclick={() => onReAnnotateItem(item)}
                  >
                    标注
                  </button>
                  {#if onEditPhotoItem}
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      title="在全格式照片编辑工作台中调色、裁剪、滤镜与导出"
                      aria-label={`在照片编辑器中精修 ${item.title}`}
                      onclick={() => onEditPhotoItem(item)}
                    >
                      精修
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label={`对 ${item.title} 执行离线 OCR`}
                    onclick={() => onOcrItem(item)}
                  >
                    识字
                  </button>
                  {#if onDockItems}
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      aria-label={`将 ${item.title} 放入侧边分屏停靠栏`}
                      onclick={() => onDockItems([item])}
                    >
                      分屏栏
                    </button>
                  {/if}
                  {#if onCompareItems}
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      aria-label={`以 ${item.title} 打开双图分屏对比`}
                      onclick={() => onCompareItems([item])}
                    >
                      对比
                    </button>
                  {/if}
                {/if}
                {#if onUploadItem}
                  <button
                    type="button"
                    class="btn btn-sm btn-soft"
                    disabled={uploadingId === item.id}
                    title="上传至已配置的云盘 / NAS 或图床并自动复制链接"
                    aria-label={`将 ${item.title} 上传到云盘、NAS 或图床并复制链接`}
                    onclick={() => onUploadItem(item)}
                  >
                    {uploadingId === item.id ? '上传中…' : '☁ 上传'}
                  </button>
                {/if}
              {/if}

              {#if onRevealItem}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  title="在系统文件管理器中定位并选中这个文件"
                  aria-label={`在文件夹中显示 ${item.title}`}
                  onclick={() => onRevealItem(item)}
                >
                  <Icon name="folder" size={12} />
                  位置
                </button>
              {/if}

              {#if onAddToShelf}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  title="放入中转暂存篮，与其他素材统一批量上传或生成手册"
                  aria-label={`将 ${item.title} 放入中转暂存篮`}
                  onclick={() => onAddToShelf(item)}
                >
                  🧺 暂存
                </button>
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
    {#if remainingEntryCount > 0}
      <div class="load-more-row">
        <button
          type="button"
          class="btn btn-secondary"
          aria-label={`再加载 ${Math.min(HISTORY_PAGE_SIZE, remainingEntryCount)} 条历史记录`}
          onclick={() => (visibleLimit += HISTORY_PAGE_SIZE)}
        >
          加载更多（剩余 {remainingEntryCount} 条）
        </button>
        <button
          type="button"
          class="btn btn-soft"
          aria-label={`展开全部 ${displayEntries.length} 条历史记录`}
          onclick={() => (visibleLimit = displayEntries.length)}
        >
          全部展开
        </button>
      </div>
    {/if}
  {/if}
</div>

<!-- Operation Guide Builder Modal -->
{#if guideModalOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="modal-scrim studio-modal-scrim"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label="生成图文操作手册编排窗口"
    onmousedown={(e) => {
      if (e.target === e.currentTarget && !exportingGuide) guideModalOpen = false;
    }}
  >
    <div class="guide-modal studio-modal-card" use:modalFocus>
      <div class="gm-head">
        <div>
          <h3>📘 生成图文操作手册</h3>
          <p class="subtitle">调整步骤顺序、补充说明文字，一键导出高清图文操作文档</p>
        </div>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={exportingGuide}
          aria-label="关闭操作手册编排窗口"
          onclick={() => (guideModalOpen = false)}
        >
          ✕
        </button>
      </div>

      <div class="gm-meta-grid">
        <label class="gm-field">
          <span>手册标题</span>
          <input
            type="text"
            class="gm-input"
            bind:value={guideTitle}
            placeholder="例如：系统后台配置操作指南"
            aria-label="操作手册标题"
          />
        </label>
        <label class="gm-field">
          <span>副标题 / 作者（选填）</span>
          <input
            type="text"
            class="gm-input"
            bind:value={guideSubtitle}
            placeholder="例如：运维团队 · 内部 SOP 文档"
            aria-label="操作手册副标题或作者"
          />
        </label>
      </div>

      <div class="gm-format-row">
        <span class="gm-label">导出格式</span>
        <div class="gm-format-cards" role="radiogroup" aria-label="选择操作手册导出格式">
          {#each GUIDE_FORMATS as fmt (fmt.id)}
            <button
              type="button"
              class="gm-fmt-btn"
              class:active={guideFormat === fmt.id}
              role="radio"
              aria-checked={guideFormat === fmt.id}
              aria-label={`选择导出格式：${fmt.label}`}
              onclick={() => (guideFormat = fmt.id)}
            >
              <strong>{fmt.label}</strong>
              <span>{fmt.hint}</span>
            </button>
          {/each}
        </div>
      </div>

      {#if guideFormat === 'markdown'}
        {#if uploadEnabled}
          <label class="gm-upload-toggle">
            <input
              type="checkbox"
              bind:checked={guideUploadImages}
              aria-label="导出 Markdown 时自动将步骤截图上传到已配置图床"
            />
            <span>自动上传步骤图片为云端外链（可直接整篇粘贴至公众号 / 飞书 / 语雀）</span>
          </label>
        {:else}
          <div class="gm-hint-note">
            提示：当前未启用云端图床，步骤截图将自动保存在文档同目录的 <code>_assets</code> 文件夹并以相对路径引用。
          </div>
        {/if}
      {/if}

      <div class="gm-steps-list">
        {#each guideSteps as step, idx (step.historyId)}
          <div class="gm-step-row">
            <div class="gm-step-left">
              <span class="gm-step-badge mono">步骤 {String(idx + 1).padStart(2, '0')}</span>
              {#if step.frameId}
                <img
                  src={thumbUrl(step.frameId)}
                  alt={step.title}
                  class="gm-step-thumb"
                  loading="lazy"
                  decoding="async"
                />
              {:else}
                <div class="gm-step-thumb placeholder mono">{step.width}×{step.height}</div>
              {/if}
              <div class="gm-step-order">
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={idx === 0}
                  aria-label={`将步骤 ${idx + 1} 上移`}
                  onclick={() => moveGuideStep(idx, -1)}
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={idx === guideSteps.length - 1}
                  aria-label={`将步骤 ${idx + 1} 下移`}
                  onclick={() => moveGuideStep(idx, 1)}
                >
                  ↓
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  aria-label={`从手册移除步骤 ${idx + 1}`}
                  onclick={() => removeGuideStep(idx)}
                >
                  ✕
                </button>
              </div>
            </div>

            <div class="gm-step-inputs">
              <input
                type="text"
                class="gm-input"
                bind:value={step.title}
                placeholder={`步骤 ${idx + 1} 标题`}
                aria-label={`步骤 ${idx + 1} 标题`}
              />
              <textarea
                class="gm-textarea"
                rows="2"
                bind:value={step.note}
                placeholder="补充操作说明（选填，已自动预填截图识别文字）"
                aria-label={`步骤 ${idx + 1} 操作说明`}
              ></textarea>
            </div>
          </div>
        {/each}
      </div>

      <div class="gm-footer">
        <span class="subtitle">共 {guideSteps.length} 个步骤</span>
        <div class="gm-foot-btns">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={exportingGuide}
            aria-label="取消生成操作手册"
            onclick={() => (guideModalOpen = false)}
          >
            取消
          </button>
          <button
            type="button"
            class="btn btn-primary"
            disabled={exportingGuide || guideSteps.length === 0}
            aria-label="立即导出图文操作手册"
            onclick={submitGuideExport}
          >
            {exportingGuide ? '正在生成操作手册…' : '📘 立即导出操作手册'}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  h3 {
    margin: 0;
  }

  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .search-icon {
    position: absolute;
    inset-inline-start: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-muted);
    pointer-events: none;
    display: inline-flex;
    align-items: center;
  }

  .search-wrap .search-input {
    padding-inline-start: 30px;
  }

  .stitch-bar {
    padding: 12px 15px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    border-color: color-mix(in srgb, var(--brand-primary) 34%, var(--border-subtle));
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
    gap: 8px;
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
    padding: 0 9px;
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
    width: 270px;
    height: 32px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .search-input:focus {
    outline: none;
    border-color: var(--brand-primary);
  }

  .search-meta {
    font-size: 11.5px;
    color: var(--brand-text);
    white-space: nowrap;
  }

  .pro-search-hint {
    padding: 10px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--text-secondary);
    background: var(--brand-soft);
    border-color: color-mix(in srgb, var(--brand-primary) 26%, var(--border-subtle));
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
    font-size: 15px;
  }

  .empty p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 12px;
  }

  .hist-card {
    overflow: hidden;
    display: flex;
    flex-direction: column;
    content-visibility: auto;
    contain-intrinsic-size: auto 260px;
    transition: border-color 140ms ease, box-shadow 140ms ease, transform 120ms ease;
  }

  .hist-card:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-md);
    transform: translateY(-1px);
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

  .thumb-draggable {
    cursor: grab;
    user-select: none;
  }

  .thumb-draggable:active {
    cursor: grabbing;
  }

  .layer-editable-pill {
    position: absolute;
    top: 8px;
    inset-inline-start: 62px;
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(5, 150, 105, 0.92);
    color: #ecfdf5;
    border: 1px solid rgba(110, 231, 183, 0.45);
    pointer-events: none;
  }

  .drag-grip-pill {
    position: absolute;
    inset-inline-start: 8px;
    bottom: 8px;
    max-width: calc(100% - 48px);
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 600;
    background: rgba(15, 23, 42, 0.78);
    color: #e2e8f0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0.86;
    pointer-events: none;
    transition: opacity 130ms ease, background-color 130ms ease;
  }

  .hist-card:hover .drag-grip-pill {
    opacity: 1;
    background: rgba(15, 23, 42, 0.92);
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
    inset-inline-start: 8px;
    padding: 2px 7px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    background: rgba(15, 23, 42, 0.8);
    color: #f8fafc;
  }

  .indexed-pill {
    position: absolute;
    top: 8px;
    inset-inline-end: 8px;
    width: 20px;
    height: 20px;
    border-radius: 99px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 10px;
    font-weight: 700;
    background: rgba(16, 185, 129, 0.9);
    color: #ffffff;
  }

  .select-badge {
    position: absolute;
    top: 8px;
    inset-inline-end: 8px;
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

  .card-title-btn {
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font-family: inherit;
    text-align: left;
    cursor: text;
  }

  .card-title-btn:hover {
    text-decoration: underline dotted;
  }

  .card-title-input {
    width: 100%;
    font-size: 13px;
    font-weight: 600;
    padding: 2px 6px;
    border-radius: 6px;
    border: 1px solid var(--brand-primary);
    background: var(--bg-card);
    color: inherit;
  }

  .hist-card.is-starred:not(.selected) {
    border-color: var(--pro-badge-border);
  }

  .star-btn {
    position: absolute;
    inset-inline-end: 8px;
    bottom: 8px;
    width: 26px;
    height: 26px;
    border-radius: 99px;
    border: none;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 15px;
    line-height: 1;
    cursor: pointer;
    background: rgba(15, 23, 42, 0.64);
    color: #f8fafc;
    transition: transform 120ms ease, background-color 140ms ease;
  }

  .star-btn:hover {
    transform: scale(1.08);
    background: rgba(15, 23, 42, 0.85);
  }

  .star-btn.on {
    background: rgba(245, 158, 11, 0.95);
    color: #ffffff;
  }

  .star-btn.on:hover {
    background: #d97706;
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
    line-height: 1.48;
    color: var(--text-secondary);
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .ocr-snippet.hit-snippet {
    padding: 5px 7px;
    border-radius: 6px;
    background: var(--bg-input);
    line-clamp: 3;
    -webkit-line-clamp: 3;
  }

  .ocr-mark {
    background: rgba(250, 204, 21, 0.36);
    color: var(--text-primary);
    padding: 0 2px;
    border-radius: 3px;
    font-weight: 700;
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

  /* Guide Builder Modal */
  .modal-scrim {
    z-index: 90;
  }

  .guide-modal {
    width: min(760px, 96vw);
    max-height: 88vh;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 13px;
    overflow: hidden;
    color: var(--text-primary);
  }

  .gm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .gm-head h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 800;
    color: var(--text-primary);
  }

  .subtitle {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .gm-meta-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .gm-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .gm-input,
  .gm-textarea {
    width: 100%;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
    font-family: inherit;
  }

  .gm-textarea {
    resize: vertical;
    min-height: 48px;
  }

  .gm-format-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .gm-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .gm-format-cards {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  @media (max-width: 720px) {
    .gm-format-cards {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  .gm-fmt-btn {
    padding: 9px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 3px;
    color: var(--text-primary);
  }

  .gm-fmt-btn strong {
    font-size: 12.5px;
  }

  .gm-fmt-btn span {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.4;
  }

  .gm-fmt-btn.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .gm-upload-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    cursor: pointer;
  }

  .gm-hint-note {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
  }

  .gm-steps-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding-right: 4px;
  }

  .gm-step-row {
    display: grid;
    grid-template-columns: 118px 1fr;
    gap: 10px;
    padding: 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
  }

  .gm-step-left {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
  }

  .gm-step-badge {
    font-size: 11px;
    font-weight: 700;
    color: var(--brand-text);
  }

  .gm-step-thumb {
    width: 110px;
    height: 66px;
    object-fit: cover;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .gm-step-thumb.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .gm-step-order {
    display: flex;
    gap: 4px;
  }

  .gm-step-inputs {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .gm-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .gm-foot-btns {
    display: flex;
    gap: 8px;
  }

  .load-more-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 8px 0 4px;
  }
</style>
