<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import BeautifyPanel from '../components/BeautifyPanel.svelte';
  import ShareLinkModal, {
    type OfficialShareMediaPayload,
    type SharePagePublishResult,
    type SharePagePublishSpec,
  } from '../components/ShareLinkModal.svelte';
  import {
    MOCKUP_BACKDROP_OPTIONS,
    MOCKUP_FRAME_PRESETS,
    computeMockupLayout,
    createDefaultMockupFrameConfig,
    drawMockupFrameToContext,
    type MockupBackdropStyle,
    type MockupFrameConfig,
    type MockupFrameId,
  } from '../lib/mockupFrames';
  import {
    ANNOTATION_COLORS,
    STICKER_PRESETS,
    STROKE_WIDTH_PRESETS,
    TEXT_BG_PRESETS,
    alignAnnotations,
    bringAnnotationToFront,
    cloneAnnotationList,
    computeTextFontSize,
    constrainPointWithShift,
    duplicateAnnotation,
    exportAnnotatedSelectionRgba,
    getAnnotationBounds,
    getCachedOverlayImage,
    getCalloutTailPoint,
    getNextStepNumber,
    hitTestAnnotation,
    isLightHexColor,
    moveAnnotationsByIds,
    normalizeTextBackgroundColor,
    renderAnnotationsToContext,
    renderWatermarkToContext,
    resizeAnnotationHandle,
    sendAnnotationToBack,
    type AnnotationAlignMode,
    type AnnotationItem,
    type AnnotationToolId,
    type BoundsRect,
    type HandleKind,
  } from '../lib/annotationEngine';
  import {
    clampCropBounds,
    createCroppedCanvas,
    createExtendedCanvas,
    translateAnnotationsForCrop,
    translateAnnotationsForExtend,
  } from '../lib/annotationCanvasOps';
  import {
    completeCaptureActionBinary,
    copyTextToClipboard,
    frameUrl,
    getActiveCaptureSession,
    getAppSettings,
    getEntitlementStatus,
    openLocalImageForAnnotation,
    openPaywall,
    pickLocalImagePath,
    resolveSaveTargetPath,
    saveAppSettings,
    subscribeEvent,
    uploadCaptureBinary,
    uploadSharePageBinary,
  } from '../lib/api';
  import { isEditableEventTarget } from '../lib/studioHelpers';
  import {
    createDefaultAppSettings,
    createDefaultBeautifyConfig,
    createDefaultEntitlementStatus,
    previewFilenameTemplate,
    type AppSettings,
    type BeautifyConfig,
    type CaptureSessionData,
    type EntitlementStatus,
  } from '../lib/types';
  import {
    loadAnnotationProjectSidecar,
    saveAnnotationProjectSidecar,
    takePendingAnnotatorProject,
    type LoadedAnnotationProjectSidecar,
  } from '../lib/apiCaptureUltimate';

  type BackdropMode = 'dark' | 'light' | 'checker';
  type CropDragMode = 'none' | 'move' | 'nw' | 'ne' | 'sw' | 'se';

  interface ToolRailDef {
    id: AnnotationToolId;
    icon: string;
    label: string;
    shortcut: string;
    isPro: boolean;
  }

  interface StudioSnapshot {
    annotations: AnnotationItem[];
    canvasWidth: number;
    canvasHeight: number;
    canvasSnapshot?: HTMLCanvasElement;
  }

  const TOOL_RAIL: readonly ToolRailDef[] = [
    { id: 'select', icon: '↖', label: '选择与多选调整', shortcut: 'V', isPro: false },
    { id: 'rect', icon: '▭', label: '矩形框', shortcut: '1', isPro: false },
    { id: 'ellipse', icon: '◯', label: '椭圆框', shortcut: '2', isPro: false },
    { id: 'arrow', icon: '↗', label: '直线箭头', shortcut: '3', isPro: false },
    { id: 'curvedArrow', icon: '⤴', label: '弯曲弧线箭头', shortcut: 'U', isPro: false },
    { id: 'line', icon: '╱', label: '直线段', shortcut: '4', isPro: false },
    { id: 'pen', icon: '✎', label: '自由画笔', shortcut: '5', isPro: false },
    { id: 'highlight', icon: '🖍', label: '荧光笔', shortcut: '6', isPro: false },
    { id: 'stepNumber', icon: '①', label: '步骤序号', shortcut: '7', isPro: false },
    { id: 'text', icon: 'T', label: '文字标注', shortcut: '8', isPro: false },
    { id: 'callout', icon: '💬', label: '指向对话气泡', shortcut: 'Q', isPro: false },
    { id: 'sticker', icon: '⭐', label: '印章贴纸', shortcut: 'J', isPro: false },
    { id: 'imageOverlay', icon: '🖼', label: '叠加图片 / 拼图', shortcut: 'I', isPro: false },
    { id: 'mosaic', icon: '▦', label: '免费马赛克打码', shortcut: 'M', isPro: false },
    { id: 'blur', icon: '◌', label: '免费高斯模糊', shortcut: 'B', isPro: false },
    { id: 'redact', icon: '▬', label: '免费纯色遮挡条', shortcut: 'K', isPro: false },
    { id: 'eraser', icon: '◫', label: '智能擦除改字', shortcut: 'E', isPro: false },
    { id: 'loupe', icon: '🔍', label: '2× 局部放大镜', shortcut: 'L', isPro: false },
    { id: 'spotlight', icon: '✦', label: '聚光灯高亮', shortcut: 'S', isPro: true },
    { id: 'ruler', icon: '📏', label: '像素测距标尺', shortcut: '9', isPro: false },
  ];

  let session = $state<CaptureSessionData | null>(null);
  let settings = $state<AppSettings>(createDefaultAppSettings());
  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let beautifyConfig = $state<BeautifyConfig>(createDefaultBeautifyConfig());

  // Offscreen editable bitmap (updated on session load, crop, extend, undo/redo)
  let workCanvas: HTMLCanvasElement | null = null;
  let canvasWidth = $state(0);
  let canvasHeight = $state(0);
  let frameLoaded = $state(false);
  let loadingFrame = $state(false);

  // Viewport & zoom/backdrop state
  let stageScrollEl = $state<HTMLElement | null>(null);
  let displayCanvasEl = $state<HTMLCanvasElement | null>(null);
  let overlayFileInputEl = $state<HTMLInputElement | null>(null);
  let zoom = $state(1.0);
  let backdrop = $state<BackdropMode>('dark');

  // Tool & style state
  let activeTool = $state<AnnotationToolId>('select');
  let activeColor = $state('#EF4444');
  let strokeWidth = $state(4);
  let activeTextBg = $state<string>('transparent');
  let activeSticker = $state<string>(STICKER_PRESETS[0]);
  let shapeFilled = $state(false);
  let annotationShadow = $state(true);
  let redactionStrength = $state(12);
  let customStepNext = $state<number | null>(null);

  // Annotations & multi-select state
  let annotations = $state<AnnotationItem[]>([]);
  let draftItem = $state<AnnotationItem | null>(null);
  let selectedIds = $state<string[]>([]);

  // Unified snapshot undo/redo (handles both annotations and bitmap crop/extend)
  let undoStack: StudioSnapshot[] = [];
  let redoStack: StudioSnapshot[] = [];
  let historyTick = $state(0);

  // Pointer drag state
  let dragMode = $state<'none' | 'draw' | 'move' | 'handle'>('none');
  let dragHandle = $state<HandleKind | null>(null);
  let dragStartPos = { x: 0, y: 0 };
  let dragPrevPos = { x: 0, y: 0 };
  let dragDirty = false;

  // Crop overlay state
  let cropMode = $state(false);
  let cropRect = $state<BoundsRect>({ x: 0, y: 0, width: 100, height: 100 });
  let cropDragMode = $state<CropDragMode>('none');
  let cropDragPrev = { x: 0, y: 0 };

  // Inline text / callout editor
  let textDraft = $state<{
    x: number;
    y: number;
    value: string;
    editingId: string | null;
    kind: 'text' | 'callout';
  } | null>(null);
  let textAreaEl = $state<HTMLTextAreaElement | null>(null);

  // Panels, modals & feedback
  let showBeautifyPanel = $state(false);
  let showMockupPanel = $state(false);
  let mockupConfig = $state<MockupFrameConfig>(createDefaultMockupFrameConfig());
  let contentCompositeCanvas: HTMLCanvasElement | null = null;
  let showShareModal = $state(false);
  let busy = $state(false);
  let statusNotice = $state('');
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let beautifySaveTimer: ReturnType<typeof setTimeout> | null = null;
  let pixelPatchCache = new Map<string, ImageData>();
  let disposed = false;
  let itemSeq = 0;
  let activeProjectKey = $state<string | null>(null);
  let activeProjectHistoryId = $state<string | null>(null);
  let activeProjectSavedPath = $state<string | null>(null);
  let baseBitmapModified = $state(false);
  let restoredLayerCount = $state(0);
  let savingVectorProject = $state(false);
  let hydrateSeq = 0;

  const isPro = $derived(entitlement.isPro);
  const canUndo = $derived.by(() => {
    void historyTick;
    return undoStack.length > 0;
  });
  const canRedo = $derived.by(() => {
    void historyTick;
    return redoStack.length > 0;
  });
  const primarySelectedId = $derived(selectedIds.length === 1 ? selectedIds[0] : null);
  const hasSelection = $derived(selectedIds.length > 0);
  const hasMultiSelection = $derived(selectedIds.length >= 2);
  const effectiveStepNext = $derived(customStepNext ?? getNextStepNumber(annotations));
  const mockupLayout = $derived(
    computeMockupLayout(Math.max(1, canvasWidth), Math.max(1, canvasHeight), mockupConfig)
  );
  const displayWidthPx = $derived(Math.max(1, Math.round(mockupLayout.totalWidth * zoom)));
  const displayHeightPx = $derived(Math.max(1, Math.round(mockupLayout.totalHeight * zoom)));
  const activeMockupPreset = $derived(
    MOCKUP_FRAME_PRESETS.find((p) => p.id === mockupConfig.frameId) ?? MOCKUP_FRAME_PRESETS[0]
  );

  const showShapeFillControl = $derived(activeTool === 'rect' || activeTool === 'ellipse');
  const showTextBgControl = $derived(activeTool === 'text' || activeTool === 'callout');
  const showRedactionControl = $derived(activeTool === 'mosaic' || activeTool === 'blur');
  const showStepControl = $derived(activeTool === 'stepNumber');
  const showStickerStrip = $derived(activeTool === 'sticker');

  function nextId(prefix: string): string {
    itemSeq += 1;
    return `${prefix}_${itemSeq}_${Date.now().toString(36)}`;
  }

  function showNotice(msg: string): void {
    statusNotice = msg;
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      statusNotice = '';
    }, 2600);
  }

  function cloneCanvasBitmap(src: HTMLCanvasElement | null): HTMLCanvasElement | undefined {
    if (!src || src.width <= 0 || src.height <= 0) return undefined;
    const copy = document.createElement('canvas');
    copy.width = src.width;
    copy.height = src.height;
    const ctx = copy.getContext('2d');
    if (ctx) {
      ctx.drawImage(src, 0, 0);
    }
    return copy;
  }

  function captureSnapshot(includeBitmap: boolean): StudioSnapshot {
    return {
      annotations: cloneAnnotationList(annotations),
      canvasWidth,
      canvasHeight,
      canvasSnapshot: includeBitmap ? cloneCanvasBitmap(workCanvas) : undefined,
    };
  }

  function pushUndo(includeBitmap: boolean = false): void {
    undoStack.push(captureSnapshot(includeBitmap));
    if (undoStack.length > 60) {
      undoStack.shift();
    }
    redoStack = [];
    historyTick += 1;
  }

  function handleUndo(): void {
    if (textDraft) commitTextDraft();
    const prev = undoStack.pop();
    if (!prev) return;
    const needsBitmap = Boolean(prev.canvasSnapshot);
    redoStack.push(captureSnapshot(needsBitmap));
    if (prev.canvasSnapshot) {
      workCanvas = cloneCanvasBitmap(prev.canvasSnapshot) ?? workCanvas;
      canvasWidth = prev.canvasWidth;
      canvasHeight = prev.canvasHeight;
      baseBitmapModified = true;
      pixelPatchCache.clear();
    }
    annotations = cloneAnnotationList(prev.annotations);
    selectedIds = selectedIds.filter((id) => annotations.some((it) => it.id === id));
    historyTick += 1;
    redrawStage();
  }

  function handleRedo(): void {
    if (textDraft) commitTextDraft();
    const next = redoStack.pop();
    if (!next) return;
    const needsBitmap = Boolean(next.canvasSnapshot);
    undoStack.push(captureSnapshot(needsBitmap));
    if (next.canvasSnapshot) {
      workCanvas = cloneCanvasBitmap(next.canvasSnapshot) ?? workCanvas;
      canvasWidth = next.canvasWidth;
      canvasHeight = next.canvasHeight;
      baseBitmapModified = true;
      pixelPatchCache.clear();
    }
    annotations = cloneAnnotationList(next.annotations);
    selectedIds = selectedIds.filter((id) => annotations.some((it) => it.id === id));
    historyTick += 1;
    redrawStage();
  }

  function fitCanvasToViewport(): void {
    if (!stageScrollEl || canvasWidth <= 0 || canvasHeight <= 0) {
      zoom = 1;
      return;
    }
    const totalW = Math.max(1, mockupLayout.totalWidth);
    const totalH = Math.max(1, mockupLayout.totalHeight);
    const availW = Math.max(240, stageScrollEl.clientWidth - 64);
    const availH = Math.max(200, stageScrollEl.clientHeight - 64);
    const ratio = Math.min(1, availW / totalW, availH / totalH);
    zoom = Math.max(0.25, Math.min(4, Math.round(ratio * 100) / 100));
  }

  function setZoomClamped(next: number): void {
    zoom = Math.max(0.25, Math.min(4, Math.round(next * 100) / 100));
  }

  function loadImageIntoWorkCanvas(img: HTMLImageElement): void {
    const off = document.createElement('canvas');
    off.width = Math.max(1, img.naturalWidth);
    off.height = Math.max(1, img.naturalHeight);
    const ctx = off.getContext('2d', { willReadFrequently: true });
    if (ctx) {
      ctx.drawImage(img, 0, 0);
    }
    workCanvas = off;
    canvasWidth = off.width;
    canvasHeight = off.height;
    frameLoaded = true;
    loadingFrame = false;
    cropMode = false;
    annotations = [];
    draftItem = null;
    selectedIds = [];
    textDraft = null;
    undoStack = [];
    redoStack = [];
    pixelPatchCache.clear();
    historyTick += 1;
    requestAnimationFrame(() => {
      fitCanvasToViewport();
      redrawStage();
    });
  }

  function hydrateFromProjectSidecar(proj: LoadedAnnotationProjectSidecar): void {
    const token = ++hydrateSeq;
    loadingFrame = true;
    frameLoaded = false;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      if (disposed || token !== hydrateSeq) return;
      loadImageIntoWorkCanvas(img);
      activeProjectKey = proj.projectKey || null;
      activeProjectHistoryId = proj.historyId || null;
      activeProjectSavedPath = proj.savedPath || null;
      baseBitmapModified = false;
      annotations = cloneAnnotationList(proj.annotations ?? []);
      restoredLayerCount = annotations.length;
      if (proj.beautify) {
        beautifyConfig = { ...beautifyConfig, ...proj.beautify };
      }
      showBeautifyPanel = Boolean(proj.showBeautifyPanel);
      if (proj.mockup) {
        mockupConfig = { ...createDefaultMockupFrameConfig(), ...proj.mockup };
      } else {
        mockupConfig = createDefaultMockupFrameConfig();
      }
      for (const it of annotations) {
        if (it.tool === 'imageOverlay' && it.imageDataUrl) {
          getCachedOverlayImage(it.imageDataUrl, () => redrawStage());
        }
      }
      requestAnimationFrame(() => {
        fitCanvasToViewport();
        redrawStage();
      });
      showNotice(
        `已还原非破坏矢量图层工程（${annotations.length} 个图层可自由移动、改字、删打码或切换外壳）`
      );
    };
    img.onerror = () => {
      if (disposed || token !== hydrateSeq) return;
      loadingFrame = false;
      showNotice('载入矢量标注工程底图失败，请重试');
    };
    img.src = `${frameUrl(proj.baseFrameId)}?t=${proj.updatedAt || Date.now()}`;
  }

  function loadSession(next: CaptureSessionData): void {
    const token = ++hydrateSeq;
    session = next;
    loadingFrame = true;
    frameLoaded = false;
    void (async () => {
      const existingProj = await loadAnnotationProjectSidecar(next.sessionId).catch(() => null);
      if (disposed || token !== hydrateSeq) return;
      if (existingProj && existingProj.baseFrameId) {
        hydrateFromProjectSidecar(existingProj);
        return;
      }
      activeProjectKey = null;
      activeProjectHistoryId = null;
      activeProjectSavedPath = null;
      baseBitmapModified = false;
      restoredLayerCount = 0;
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => {
        if (disposed || token !== hydrateSeq || session?.sessionId !== next.sessionId) return;
        loadImageIntoWorkCanvas(img);
      };
      img.onerror = () => {
        if (disposed || token !== hydrateSeq) return;
        loadingFrame = false;
        showNotice('载入截图画面失败，请尝试重新打开图片');
      };
      img.src = `${frameUrl(next.frameId)}?t=${next.createdAt}`;
    })();
  }

  function renderAnnotatedContentCanvas(includeSelectionHandles: boolean): HTMLCanvasElement {
    if (!contentCompositeCanvas) {
      contentCompositeCanvas = document.createElement('canvas');
    }
    if (
      contentCompositeCanvas.width !== canvasWidth ||
      contentCompositeCanvas.height !== canvasHeight
    ) {
      contentCompositeCanvas.width = Math.max(1, canvasWidth);
      contentCompositeCanvas.height = Math.max(1, canvasHeight);
    }
    const cctx = contentCompositeCanvas.getContext('2d');
    if (!cctx || !workCanvas) return contentCompositeCanvas;

    cctx.clearRect(0, 0, canvasWidth, canvasHeight);
    cctx.drawImage(workCanvas, 0, 0);

    const visibleAnnotations =
      includeSelectionHandles && textDraft?.editingId
        ? annotations.filter((it) => it.id !== textDraft?.editingId)
        : annotations;
    const renderItems =
      includeSelectionHandles && draftItem
        ? [...visibleAnnotations, draftItem]
        : visibleAnnotations;

    if (renderItems.length > 0) {
      renderAnnotationsToContext(
        cctx,
        renderItems,
        canvasWidth,
        canvasHeight,
        1,
        includeSelectionHandles ? primarySelectedId : null,
        includeSelectionHandles && activeTool === 'select' && !cropMode,
        1,
        pixelPatchCache,
        includeSelectionHandles ? selectedIds : []
      );
    }

    if (
      showBeautifyPanel &&
      isPro &&
      beautifyConfig.watermark.enabled &&
      beautifyConfig.watermark.text.trim().length > 0
    ) {
      renderWatermarkToContext(cctx, canvasWidth, canvasHeight, beautifyConfig.watermark, 1);
    }
    return contentCompositeCanvas;
  }

  function redrawStage(): void {
    if (!displayCanvasEl || !workCanvas || !frameLoaded) return;
    const contentSurf = renderAnnotatedContentCanvas(true);
    const layout = computeMockupLayout(canvasWidth, canvasHeight, mockupConfig);

    if (
      displayCanvasEl.width !== layout.totalWidth ||
      displayCanvasEl.height !== layout.totalHeight
    ) {
      displayCanvasEl.width = layout.totalWidth;
      displayCanvasEl.height = layout.totalHeight;
    }
    const ctx = displayCanvasEl.getContext('2d');
    if (!ctx) return;

    drawMockupFrameToContext(ctx, contentSurf, mockupConfig, layout, {
      width: canvasWidth,
      height: canvasHeight,
    });
  }

  $effect(() => {
    void frameLoaded;
    void canvasWidth;
    void canvasHeight;
    void annotations;
    void draftItem;
    void selectedIds;
    void activeTool;
    void cropMode;
    void showBeautifyPanel;
    void beautifyConfig;
    void mockupConfig;
    void textDraft;
    redrawStage();
  });

  $effect(() => {
    const el = textAreaEl;
    if (textDraft && el) {
      requestAnimationFrame(() => {
        el.focus({ preventScroll: true });
        el.setSelectionRange(el.value.length, el.value.length);
      });
    }
  });

  function clientToCanvasPoint(clientX: number, clientY: number): { x: number; y: number } {
    if (!displayCanvasEl) return { x: 0, y: 0 };
    const rect = displayCanvasEl.getBoundingClientRect();
    const scaleX = rect.width > 0 ? mockupLayout.totalWidth / rect.width : 1;
    const scaleY = rect.height > 0 ? mockupLayout.totalHeight / rect.height : 1;
    return {
      x: (clientX - rect.left) * scaleX - mockupLayout.contentX,
      y: (clientY - rect.top) * scaleY - mockupLayout.contentY,
    };
  }

  async function selectTool(tool: AnnotationToolId): Promise<void> {
    if (textDraft) commitTextDraft();
    if (cropMode) cropMode = false;
    const def = TOOL_RAIL.find((t) => t.id === tool);
    if (def?.isPro && !isPro) {
      showNotice('聚光灯为专业版标注工具');
      await openPaywall('advanced_annotation').catch(() => {});
      return;
    }
    if (tool === 'imageOverlay') {
      activeTool = 'select';
      overlayFileInputEl?.click();
      return;
    }
    activeTool = tool;
    if (tool !== 'select') {
      selectedIds = [];
    }
  }

  function insertImageOverlayFromDataUrl(dataUrl: string): void {
    if (!frameLoaded || canvasWidth <= 0 || canvasHeight <= 0) {
      // Load as base canvas when studio is empty
      const baseImg = new Image();
      baseImg.onload = () => loadImageIntoWorkCanvas(baseImg);
      baseImg.src = dataUrl;
      return;
    }
    const probe = new Image();
    probe.onload = () => {
      const maxW = Math.max(96, Math.round(canvasWidth * 0.45));
      const maxH = Math.max(96, Math.round(canvasHeight * 0.45));
      const ratio = Math.min(1, maxW / Math.max(1, probe.naturalWidth), maxH / Math.max(1, probe.naturalHeight));
      const w = Math.max(48, Math.round(probe.naturalWidth * ratio));
      const h = Math.max(48, Math.round(probe.naturalHeight * ratio));
      const x = Math.round((canvasWidth - w) / 2);
      const y = Math.round((canvasHeight - h) / 2);
      getCachedOverlayImage(dataUrl, () => redrawStage());
      const nextItem: AnnotationItem = {
        id: nextId('img'),
        tool: 'imageOverlay',
        color: '#FFFFFF',
        strokeWidth: 2,
        startX: x,
        startY: y,
        endX: x + w,
        endY: y + h,
        points: [],
        imageDataUrl: dataUrl,
        shadow: true,
      };
      pushUndo(false);
      annotations = [...annotations, nextItem];
      activeTool = 'select';
      selectedIds = [nextItem.id];
      showNotice('已叠加图片，可拖动与缩放四角调整位置');
      redrawStage();
    };
    probe.src = dataUrl;
  }

  function readBlobAsOverlay(blob: Blob): void {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string' && reader.result.startsWith('data:image/')) {
        insertImageOverlayFromDataUrl(reader.result);
      }
    };
    reader.readAsDataURL(blob);
  }

  function handleOverlayFilePicked(e: Event): void {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    readBlobAsOverlay(file);
  }

  function handlePaste(e: ClipboardEvent): void {
    if (textDraft || isEditableEventTarget(e.target)) return;
    const items = e.clipboardData?.items;
    if (!items) return;
    for (let i = 0; i < items.length; i++) {
      const it = items[i];
      if (it.type.startsWith('image/')) {
        const blob = it.getAsFile();
        if (blob) {
          e.preventDefault();
          readBlobAsOverlay(blob);
          return;
        }
      }
    }
  }

  function handleStageDrop(e: DragEvent): void {
    e.preventDefault();
    const file = e.dataTransfer?.files?.[0];
    if (file && file.type.startsWith('image/')) {
      readBlobAsOverlay(file);
    }
  }

  async function handleOpenLocalFile(): Promise<void> {
    try {
      const picked = await pickLocalImagePath('选择要标注的图片文件');
      if (!picked) return;
      const sidecar = await loadAnnotationProjectSidecar(picked).catch(() => null);
      if (sidecar && sidecar.baseFrameId) {
        hydrateFromProjectSidecar(sidecar);
        return;
      }
      const next = await openLocalImageForAnnotation(picked);
      loadSession(next);
    } catch (err) {
      showNotice(`打开本地图片失败：${String(err)}`);
    }
  }

  function handleExtendCanvas(padPx: number = 48): void {
    if (!workCanvas || !frameLoaded) return;
    if (textDraft) commitTextDraft();
    const fillColor =
      backdrop === 'light' ? '#FFFFFF' : backdrop === 'dark' ? '#0F172A' : 'transparent';
    pushUndo(true);
    workCanvas = createExtendedCanvas(workCanvas, {
      top: padPx,
      right: padPx,
      bottom: padPx,
      left: padPx,
      fillColor,
    });
    canvasWidth = workCanvas.width;
    canvasHeight = workCanvas.height;
    baseBitmapModified = true;
    annotations = translateAnnotationsForExtend(annotations, padPx, padPx);
    pixelPatchCache.clear();
    showNotice(`画布四周已外扩 +${padPx}px 留白`);
    redrawStage();
  }

  function handleToggleCropMode(): void {
    if (!frameLoaded) return;
    if (textDraft) commitTextDraft();
    if (!cropMode) {
      const marginX = Math.round(canvasWidth * 0.08);
      const marginY = Math.round(canvasHeight * 0.08);
      cropRect = clampCropBounds(
        {
          x: marginX,
          y: marginY,
          width: Math.max(32, canvasWidth - marginX * 2),
          height: Math.max(32, canvasHeight - marginY * 2),
        },
        canvasWidth,
        canvasHeight
      );
      cropMode = true;
      selectedIds = [];
    } else {
      cropMode = false;
    }
  }

  function handleApplyCrop(): void {
    if (!workCanvas || !cropMode) return;
    const safe = clampCropBounds(cropRect, workCanvas.width, workCanvas.height);
    if (safe.width < 8 || safe.height < 8) {
      showNotice('裁剪区域过小，请扩大范围');
      return;
    }
    pushUndo(true);
    workCanvas = createCroppedCanvas(workCanvas, safe);
    canvasWidth = workCanvas.width;
    canvasHeight = workCanvas.height;
    baseBitmapModified = true;
    annotations = translateAnnotationsForCrop(annotations, safe.x, safe.y);
    pixelPatchCache.clear();
    cropMode = false;
    showNotice(`画布已裁剪为 ${canvasWidth} × ${canvasHeight}`);
    requestAnimationFrame(() => {
      fitCanvasToViewport();
      redrawStage();
    });
  }

  function handleCropHandleDown(mode: CropDragMode, e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
    cropDragMode = mode;
    cropDragPrev = clientToCanvasPoint(e.clientX, e.clientY);
  }

  function handleCanvasMouseDown(e: MouseEvent): void {
    if (e.button !== 0 || !frameLoaded || cropMode) return;
    if (textDraft) {
      commitTextDraft();
    }
    const pt = clientToCanvasPoint(e.clientX, e.clientY);

    if (activeTool === 'select') {
      const hit = hitTestAnnotation(annotations, pt.x, pt.y, primarySelectedId);
      if (!hit) {
        if (!e.shiftKey) {
          selectedIds = [];
        }
        return;
      }

      if (e.shiftKey) {
        if (selectedIds.includes(hit.itemId)) {
          selectedIds = selectedIds.filter((id) => id !== hit.itemId);
        } else {
          selectedIds = [...selectedIds, hit.itemId];
        }
        return;
      }

      if (hit.handle && primarySelectedId === hit.itemId) {
        dragMode = 'handle';
        dragHandle = hit.handle;
        dragPrevPos = pt;
        dragDirty = false;
        return;
      }

      if (!selectedIds.includes(hit.itemId)) {
        selectedIds = [hit.itemId];
      }
      dragMode = 'move';
      dragHandle = null;
      dragPrevPos = pt;
      dragDirty = false;
      return;
    }

    if (activeTool === 'stepNumber') {
      const stepNum = effectiveStepNext;
      const item: AnnotationItem = {
        id: nextId('step'),
        tool: 'stepNumber',
        color: activeColor,
        strokeWidth,
        startX: pt.x,
        startY: pt.y,
        endX: pt.x,
        endY: pt.y,
        points: [],
        stepNumber: stepNum,
      };
      pushUndo(false);
      annotations = [...annotations, item];
      if (customStepNext !== null) {
        customStepNext = stepNum + 1;
      }
      return;
    }

    if (activeTool === 'text') {
      textDraft = {
        x: pt.x,
        y: pt.y,
        value: '',
        editingId: null,
        kind: 'text',
      };
      return;
    }

    if (activeTool === 'sticker') {
      const half = 28;
      draftItem = {
        id: nextId('stk'),
        tool: 'sticker',
        color: activeColor,
        strokeWidth,
        startX: pt.x - half,
        startY: pt.y - half,
        endX: pt.x + half,
        endY: pt.y + half,
        points: [],
        text: activeSticker,
        shadow: annotationShadow,
      };
      dragMode = 'draw';
      dragStartPos = pt;
      dragPrevPos = pt;
      return;
    }

    draftItem = {
      id: nextId(activeTool),
      tool: activeTool,
      color: activeColor,
      strokeWidth,
      startX: pt.x,
      startY: pt.y,
      endX: pt.x,
      endY: pt.y,
      points: activeTool === 'pen' || activeTool === 'highlight' ? [{ x: pt.x, y: pt.y }] : [],
      text: activeTool === 'callout' ? '' : undefined,
      backgroundColor: activeTool === 'callout' ? activeTextBg : undefined,
      filled: activeTool === 'rect' || activeTool === 'ellipse' ? shapeFilled : undefined,
      shadow: annotationShadow,
      mosaicBlockSize: activeTool === 'mosaic' ? redactionStrength : undefined,
      blurRadius: activeTool === 'blur' ? Math.max(4, Math.round(redactionStrength * 0.75)) : undefined,
    };
    dragMode = 'draw';
    dragStartPos = pt;
    dragPrevPos = pt;
  }

  function handleWindowMouseMove(e: MouseEvent): void {
    if (cropMode && cropDragMode !== 'none') {
      const pt = clientToCanvasPoint(e.clientX, e.clientY);
      const dx = pt.x - cropDragPrev.x;
      const dy = pt.y - cropDragPrev.y;
      cropDragPrev = pt;
      let { x, y, width, height } = cropRect;
      if (cropDragMode === 'move') {
        x = Math.max(0, Math.min(canvasWidth - width, Math.round(x + dx)));
        y = Math.max(0, Math.min(canvasHeight - height, Math.round(y + dy)));
      } else {
        let left = x;
        let top = y;
        let right = x + width;
        let bottom = y + height;
        if (cropDragMode === 'nw' || cropDragMode === 'sw') {
          left = Math.max(0, Math.min(right - 24, Math.round(pt.x)));
        }
        if (cropDragMode === 'ne' || cropDragMode === 'se') {
          right = Math.min(canvasWidth, Math.max(left + 24, Math.round(pt.x)));
        }
        if (cropDragMode === 'nw' || cropDragMode === 'ne') {
          top = Math.max(0, Math.min(bottom - 24, Math.round(pt.y)));
        }
        if (cropDragMode === 'sw' || cropDragMode === 'se') {
          bottom = Math.min(canvasHeight, Math.max(top + 24, Math.round(pt.y)));
        }
        x = left;
        y = top;
        width = right - left;
        height = bottom - top;
      }
      cropRect = clampCropBounds({ x, y, width, height }, canvasWidth, canvasHeight);
      return;
    }

    if (dragMode === 'none') return;
    const pt = clientToCanvasPoint(e.clientX, e.clientY);

    if (dragMode === 'draw' && draftItem) {
      if (draftItem.tool === 'pen' || draftItem.tool === 'highlight') {
        draftItem = {
          ...draftItem,
          endX: pt.x,
          endY: pt.y,
          points: [...draftItem.points, { x: pt.x, y: pt.y }],
        };
      } else if (draftItem.tool === 'sticker') {
        const dist = Math.hypot(pt.x - dragStartPos.x, pt.y - dragStartPos.y);
        if (dist > 6) {
          const end = constrainPointWithShift('sticker', dragStartPos, pt, e.shiftKey);
          draftItem = {
            ...draftItem,
            startX: dragStartPos.x,
            startY: dragStartPos.y,
            endX: end.x,
            endY: end.y,
          };
        }
      } else {
        const end = constrainPointWithShift(draftItem.tool, dragStartPos, pt, e.shiftKey);
        draftItem = {
          ...draftItem,
          endX: end.x,
          endY: end.y,
        };
      }
      return;
    }

    if (dragMode === 'move' && selectedIds.length > 0) {
      const dx = pt.x - dragPrevPos.x;
      const dy = pt.y - dragPrevPos.y;
      if (Math.abs(dx) < 0.01 && Math.abs(dy) < 0.01) return;
      if (!dragDirty) {
        pushUndo(false);
        dragDirty = true;
      }
      dragPrevPos = pt;
      annotations = moveAnnotationsByIds(annotations, selectedIds, dx, dy);
      return;
    }

    if (dragMode === 'handle' && primarySelectedId && dragHandle) {
      if (!dragDirty) {
        pushUndo(false);
        dragDirty = true;
      }
      annotations = annotations.map((it) =>
        it.id === primarySelectedId ? resizeAnnotationHandle(it, dragHandle!, pt.x, pt.y) : it
      );
    }
  }

  function handleWindowMouseUp(): void {
    if (cropDragMode !== 'none') {
      cropDragMode = 'none';
    }
    if (dragMode === 'draw' && draftItem) {
      const finished = draftItem;
      draftItem = null;
      dragMode = 'none';
      const b = getAnnotationBounds(finished);
      const isTiny =
        finished.tool !== 'pen' &&
        finished.tool !== 'highlight' &&
        finished.tool !== 'sticker' &&
        b.width < 6 &&
        b.height < 6;
      if (finished.tool === 'callout') {
        const finalBox: AnnotationItem = isTiny
          ? {
              ...finished,
              startX: finished.startX,
              startY: finished.startY,
              endX: finished.startX + 160,
              endY: finished.startY + 56,
            }
          : finished;
        const tail = getCalloutTailPoint(finalBox);
        finalBox.controlX = tail.x;
        finalBox.controlY = tail.y;
        pushUndo(false);
        annotations = [...annotations, finalBox];
        selectedIds = [finalBox.id];
        const fb = getAnnotationBounds(finalBox);
        textDraft = {
          x: fb.x,
          y: fb.y,
          value: '',
          editingId: finalBox.id,
          kind: 'callout',
        };
        return;
      }
      if (!isTiny) {
        pushUndo(false);
        annotations = [...annotations, finished];
        if (finished.tool === 'sticker') {
          selectedIds = [finished.id];
        }
      }
      return;
    }
    dragMode = 'none';
    dragHandle = null;
    dragDirty = false;
  }

  function handleCanvasDoubleClick(e: MouseEvent): void {
    if (!frameLoaded || cropMode) return;
    const pt = clientToCanvasPoint(e.clientX, e.clientY);
    const hit = hitTestAnnotation(annotations, pt.x, pt.y, primarySelectedId);
    if (!hit) return;
    const found = annotations.find((it) => it.id === hit.itemId);
    if (found && (found.tool === 'text' || found.tool === 'callout')) {
      const b = getAnnotationBounds(found);
      selectedIds = [found.id];
      textDraft = {
        x: found.tool === 'text' ? found.startX : b.x,
        y: found.tool === 'text' ? found.startY : b.y,
        value: found.text ?? '',
        editingId: found.id,
        kind: found.tool,
      };
    }
  }

  function commitTextDraft(): void {
    if (!textDraft) return;
    const draft = textDraft;
    textDraft = null;
    const content = draft.value.trim();

    if (draft.editingId) {
      if (draft.kind === 'text' && !content) {
        pushUndo(false);
        annotations = annotations.filter((it) => it.id !== draft.editingId);
        selectedIds = selectedIds.filter((id) => id !== draft.editingId);
        return;
      }
      pushUndo(false);
      annotations = annotations.map((it) =>
        it.id === draft.editingId ? { ...it, text: content } : it
      );
      return;
    }

    if (!content) return;
    const item: AnnotationItem = {
      id: nextId('txt'),
      tool: 'text',
      color: activeColor,
      strokeWidth,
      startX: draft.x,
      startY: draft.y,
      endX: draft.x + 120,
      endY: draft.y + 32,
      points: [],
      text: content,
      fontSize: computeTextFontSize(strokeWidth),
      backgroundColor: activeTextBg,
    };
    pushUndo(false);
    annotations = [...annotations, item];
    selectedIds = [item.id];
  }

  function handleDuplicateSelected(): void {
    if (selectedIds.length === 0) return;
    const selectedSet = new Set(selectedIds);
    const copies = annotations
      .filter((it) => selectedSet.has(it.id))
      .map((it) => duplicateAnnotation(it, 20));
    if (copies.length === 0) return;
    pushUndo(false);
    annotations = [...annotations, ...copies];
    selectedIds = copies.map((it) => it.id);
    showNotice(`已复制 ${copies.length} 项标注`);
  }

  function handleBringToFront(): void {
    if (selectedIds.length === 0) return;
    pushUndo(false);
    let next = annotations;
    for (const id of selectedIds) {
      next = bringAnnotationToFront(next, id);
    }
    annotations = next;
  }

  function handleSendToBack(): void {
    if (selectedIds.length === 0) return;
    pushUndo(false);
    let next = annotations;
    for (let i = selectedIds.length - 1; i >= 0; i--) {
      next = sendAnnotationToBack(next, selectedIds[i]);
    }
    annotations = next;
  }

  function handleAlignSelected(mode: AnnotationAlignMode): void {
    if (selectedIds.length < 2) return;
    pushUndo(false);
    annotations = alignAnnotations(annotations, selectedIds, mode);
  }

  function handleDeleteSelected(): void {
    if (selectedIds.length === 0) return;
    const delSet = new Set(selectedIds);
    pushUndo(false);
    annotations = annotations.filter((it) => !delSet.has(it.id));
    selectedIds = [];
  }

  function handleClearAnnotations(): void {
    if (annotations.length === 0) return;
    pushUndo(false);
    annotations = [];
    selectedIds = [];
  }

  function handleWheel(e: WheelEvent): void {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      const delta = e.deltaY < 0 ? 0.15 : -0.15;
      setZoomClamped(zoom + delta);
    }
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (showShareModal) return;

    if (textDraft) {
      if (((e.ctrlKey || e.metaKey) && e.key === 'Enter') || (e.key === 'Enter' && !e.shiftKey)) {
        e.preventDefault();
        commitTextDraft();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        textDraft = null;
      }
      return;
    }

    if (isEditableEventTarget(e.target)) return;

    const k = e.key.toLowerCase();
    if (e.ctrlKey || e.metaKey) {
      if (k === 'z') {
        e.preventDefault();
        if (e.shiftKey) handleRedo();
        else handleUndo();
      } else if (k === 'y') {
        e.preventDefault();
        handleRedo();
      } else if (k === 'd') {
        e.preventDefault();
        handleDuplicateSelected();
      } else if (k === 'c') {
        e.preventDefault();
        void handleExportAction('copy');
      } else if (k === 's') {
        e.preventDefault();
        void handleExportAction('save');
      } else if (k === '0') {
        e.preventDefault();
        fitCanvasToViewport();
      } else if (k === '1') {
        e.preventDefault();
        setZoomClamped(1);
      }
      return;
    }

    if (e.key === 'Delete' || e.key === 'Backspace') {
      if (selectedIds.length > 0) {
        e.preventDefault();
        handleDeleteSelected();
      }
      return;
    }

    if (e.key === 'Escape') {
      if (cropMode) {
        cropMode = false;
      } else if (showMockupPanel) {
        showMockupPanel = false;
      } else if (showBeautifyPanel) {
        showBeautifyPanel = false;
      } else if (activeTool !== 'select') {
        activeTool = 'select';
      } else {
        selectedIds = [];
      }
      return;
    }

    if (k === 'p') {
      void handleExportAction('pin');
      return;
    }

    const shortcutMap: Record<string, AnnotationToolId> = {
      v: 'select',
      '1': 'rect',
      '2': 'ellipse',
      '3': 'arrow',
      u: 'curvedArrow',
      '4': 'line',
      '5': 'pen',
      '6': 'highlight',
      '7': 'stepNumber',
      '8': 'text',
      t: 'text',
      q: 'callout',
      j: 'sticker',
      i: 'imageOverlay',
      m: 'mosaic',
      b: 'blur',
      k: 'redact',
      e: 'eraser',
      l: 'loupe',
      s: 'spotlight',
      '9': 'ruler',
    };
    const mapped = shortcutMap[k];
    if (mapped) {
      e.preventDefault();
      void selectTool(mapped);
    }
  }

  function selectMockupPreset(frameId: MockupFrameId): void {
    const found = MOCKUP_FRAME_PRESETS.find((p) => p.id === frameId);
    const prevPreset = MOCKUP_FRAME_PRESETS.find((p) => p.id === mockupConfig.frameId);
    const shouldSwapTitle =
      found &&
      (!mockupConfig.titleText.trim() ||
        (prevPreset && mockupConfig.titleText.trim() === prevPreset.defaultTitle));
    mockupConfig = {
      ...mockupConfig,
      frameId,
      titleText: shouldSwapTitle ? found.defaultTitle : mockupConfig.titleText,
    };
    requestAnimationFrame(() => {
      fitCanvasToViewport();
      redrawStage();
    });
  }

  function flattenForExport(): { rgba: Uint8Array; width: number; height: number } {
    if (!workCanvas || canvasWidth <= 0 || canvasHeight <= 0) {
      throw new Error('当前没有可导出的图片画面');
    }
    const useBeautify = showBeautifyPanel && isPro && beautifyConfig.enabled;
    if (mockupConfig.frameId === 'none') {
      return exportAnnotatedSelectionRgba(
        workCanvas,
        { x: 0, y: 0, width: canvasWidth, height: canvasHeight },
        annotations,
        1,
        { x: 0, y: 0, width: canvasWidth, height: canvasHeight },
        useBeautify ? beautifyConfig.watermark : null
      );
    }

    const cleanContent = renderAnnotatedContentCanvas(false);
    const layout = computeMockupLayout(canvasWidth, canvasHeight, mockupConfig);
    const outCanvas = document.createElement('canvas');
    outCanvas.width = Math.max(1, layout.totalWidth);
    outCanvas.height = Math.max(1, layout.totalHeight);
    const octx = outCanvas.getContext('2d');
    if (!octx) {
      throw new Error('初始化样机导出画布失败');
    }
    drawMockupFrameToContext(octx, cleanContent, mockupConfig, layout, {
      width: canvasWidth,
      height: canvasHeight,
    });
    const imgData = octx.getImageData(0, 0, outCanvas.width, outCanvas.height);
    return {
      rgba: new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength),
      width: outCanvas.width,
      height: outCanvas.height,
    };
  }

  async function buildOfficialSharePayload(): Promise<OfficialShareMediaPayload> {
    if (!workCanvas || !frameLoaded) {
      throw new Error('请先载入需要分享的截图画面');
    }
    if (textDraft) commitTextDraft();
    const flat = flattenForExport();
    const useBeautify =
      showBeautifyPanel && isPro && beautifyConfig.enabled && mockupConfig.frameId === 'none';
    return {
      bytes: flat.rgba,
      pixelFormat: 'rgba',
      mimeType: 'image/png',
      width: flat.width,
      height: flat.height,
      beautify: useBeautify ? beautifyConfig : undefined,
    };
  }

  async function persistVectorProjectSidecar(opts?: {
    savedPath?: string | null;
    quickAccessFrameId?: string | null;
    manual?: boolean;
  }): Promise<void> {
    if (!workCanvas || !frameLoaded || canvasWidth <= 0 || canvasHeight <= 0) return;
    const hasRichLayers =
      annotations.length > 0 ||
      Boolean(activeProjectKey) ||
      mockupConfig.frameId !== 'none' ||
      (showBeautifyPanel && beautifyConfig.enabled);
    if (!opts?.manual && !hasRichLayers) return;

    if (opts?.manual) {
      savingVectorProject = true;
    }
    try {
      const canReuseRamBase =
        !baseBitmapModified && !activeProjectKey && Boolean(session?.frameId);
      const basePngBase64 = canReuseRamBase ? null : workCanvas.toDataURL('image/png');
      const summary = await saveAnnotationProjectSidecar({
        projectKey: activeProjectKey,
        historyId: activeProjectHistoryId,
        savedPath: opts?.savedPath ?? activeProjectSavedPath,
        quickAccessFrameId: opts?.quickAccessFrameId ?? null,
        sourceSessionId: session?.sessionId ?? null,
        baseFrameId: canReuseRamBase ? (session?.frameId ?? null) : null,
        basePngBase64,
        canvasWidth,
        canvasHeight,
        annotations: cloneAnnotationList(annotations),
        beautify: beautifyConfig,
        showBeautifyPanel,
        mockup: mockupConfig,
      });
      if (summary) {
        activeProjectKey = summary.projectKey;
        restoredLayerCount = summary.annotationCount;
        if (opts?.savedPath) {
          activeProjectSavedPath = opts.savedPath;
        }
        if (opts?.manual) {
          showNotice(`矢量图层工程已保存（${summary.annotationCount} 个图层随时可二次修改）`);
        }
      }
    } catch (err) {
      if (opts?.manual) {
        showNotice(`保存矢量图层工程失败：${String(err)}`);
      }
    } finally {
      if (opts?.manual) {
        savingVectorProject = false;
      }
    }
  }

  async function handleExportAction(action: 'copy' | 'save' | 'pin'): Promise<void> {
    if (!workCanvas || !frameLoaded || busy) return;
    if (textDraft) commitTextDraft();
    busy = true;
    try {
      let targetPath: string | undefined;
      if (action === 'save') {
        const ext =
          settings.exportFormat === 'jpeg'
            ? 'jpg'
            : settings.exportFormat === 'webp'
              ? 'webp'
              : 'png';
        const baseName = previewFilenameTemplate(settings.filenameTemplate, 'annotated');
        const resolved = await resolveSaveTargetPath(
          settings.autoSaveToDownloadDir,
          baseName,
          ext,
          `${ext.toUpperCase()} 图片`,
          settings.storageLocations?.imagesDir
        );
        if (resolved === null) {
          busy = false;
          return;
        }
        targetPath = resolved;
      }

      const flat = flattenForExport();
      const useBeautify = showBeautifyPanel && isPro && beautifyConfig.enabled;
      const res = await completeCaptureActionBinary({
        action,
        bytes: flat.rgba,
        pixelFormat: 'rgba',
        width: flat.width,
        height: flat.height,
        beautify: useBeautify ? beautifyConfig : undefined,
        targetPath,
      });

      if (res.success) {
        void persistVectorProjectSidecar({
          savedPath: res.savedPath || targetPath || null,
          quickAccessFrameId: res.frameId || null,
        });
        if (action === 'copy') showNotice('已复制高清标注图到剪贴板（矢量图层已自动归档可改）');
        else if (action === 'save') showNotice(`已保存并同步矢量工程：${res.savedPath || '目标目录'}`);
        else if (action === 'pin') showNotice('已创建桌面置顶贴图');
      } else if (res.message) {
        showNotice(res.message);
      }
    } catch (err) {
      showNotice(`处理失败：${String(err)}`);
    } finally {
      busy = false;
    }
  }

  async function handleUploadImage(): Promise<void> {
    if (!workCanvas || !frameLoaded || busy) return;
    if (!isPro) {
      await openPaywall('cloud_upload').catch(() => {});
      return;
    }
    if (textDraft) commitTextDraft();
    busy = true;
    try {
      const flat = flattenForExport();
      const useBeautify = showBeautifyPanel && isPro && beautifyConfig.enabled;
      const res = await uploadCaptureBinary({
        bytes: flat.rgba,
        pixelFormat: 'rgba',
        width: flat.width,
        height: flat.height,
        beautify: useBeautify ? beautifyConfig : undefined,
      });
      void persistVectorProjectSidecar();
      await copyTextToClipboard(res.formattedLink || res.url).catch(() => {});
      showNotice('已上传图床并复制链接');
    } catch (err) {
      showNotice(`上传失败：${String(err)}`);
    } finally {
      busy = false;
    }
  }

  async function handlePublishSharePage(
    spec: SharePagePublishSpec
  ): Promise<SharePagePublishResult> {
    if (!workCanvas || !frameLoaded) {
      throw new Error('请先载入需要分享的图片');
    }
    if (textDraft) commitTextDraft();
    const flat = flattenForExport();
    const useBeautify = showBeautifyPanel && isPro && beautifyConfig.enabled;

    // 1. Upload the flattened image binary first to get its static media URL
    const uploadedImage = await uploadCaptureBinary({
      bytes: flat.rgba,
      pixelFormat: 'rgba',
      width: flat.width,
      height: flat.height,
      beautify: useBeautify ? beautifyConfig : undefined,
    });

    // 2. If password protection is enabled, encrypt the media URL locally so plaintext never leaves
    let encryptedPayloadB64 = '';
    let saltB64 = '';
    let ivB64 = '';
    let plaintextMediaUrl = uploadedImage.url;

    if (spec.passwordPlain) {
      const enc = await spec.encryptMediaUrl(uploadedImage.url, spec.passwordHint);
      encryptedPayloadB64 = enc.encryptedPayloadB64;
      saltB64 = enc.saltB64;
      ivB64 = enc.ivB64;
      plaintextMediaUrl = '';
    }

    // 3. Render & upload branded static HTML share page via configured cloud storage
    const shareRes = await uploadSharePageBinary({
      title: spec.title,
      brandName: spec.brandName,
      mediaUrl: plaintextMediaUrl,
      mediaKind: 'image',
      width: flat.width,
      height: flat.height,
      passwordHint: spec.passwordHint,
      encryptedPayloadB64,
      saltB64,
      ivB64,
      expiresAtEpochMs: spec.expiresAtEpochMs,
      allowDownload: spec.allowDownload,
      commentWebhookUrl: spec.commentWebhookUrl,
    });

    void persistVectorProjectSidecar();

    return {
      shareUrl: shareRes.url,
      mediaUrl: uploadedImage.url,
      fileName: shareRes.fileName,
    };
  }

  function handleBeautifyChange(next: BeautifyConfig): void {
    beautifyConfig = next;
    if (beautifySaveTimer) clearTimeout(beautifySaveTimer);
    beautifySaveTimer = setTimeout(() => {
      beautifySaveTimer = null;
      if (disposed) return;
      void saveAppSettings({ ...settings, beautifyConfig: next }).catch(() => {});
    }, 280);
  }

  onMount(() => {
    let unlistenSession: (() => void) | null = null;
    let unlistenSettings: (() => void) | null = null;
    let unlistenEntitlement: (() => void) | null = null;
    let unlistenProjectOpened: (() => void) | null = null;

    void (async () => {
      const [pendingProj, sess, appSet, ent] = await Promise.all([
        takePendingAnnotatorProject().catch(() => null),
        getActiveCaptureSession().catch(() => null),
        getAppSettings().catch(() => createDefaultAppSettings()),
        getEntitlementStatus().catch(() => createDefaultEntitlementStatus()),
      ]);
      if (disposed) return;
      settings = appSet;
      beautifyConfig = appSet.beautifyConfig ?? createDefaultBeautifyConfig();
      entitlement = ent;
      if (pendingProj && pendingProj.baseFrameId) {
        hydrateFromProjectSidecar(pendingProj);
      } else if (sess) {
        loadSession(sess);
      }

      unlistenProjectOpened = await subscribeEvent<LoadedAnnotationProjectSidecar>(
        'annotation-project-opened',
        async (payload) => {
          if (disposed) return;
          const fresh = await takePendingAnnotatorProject().catch(() => null);
          const proj = fresh ?? payload;
          if (!disposed && proj && proj.baseFrameId) {
            hydrateFromProjectSidecar(proj);
          }
        }
      );
      unlistenSession = await subscribeEvent<CaptureSessionData>(
        'capture-session-updated',
        async (nextSess) => {
          if (disposed || !nextSess) return;
          const freshProj = await takePendingAnnotatorProject().catch(() => null);
          if (disposed) return;
          if (freshProj && freshProj.baseFrameId) {
            hydrateFromProjectSidecar(freshProj);
          } else {
            loadSession(nextSess);
          }
        }
      );
      unlistenSettings = await subscribeEvent<AppSettings>('settings-updated', (nextSet) => {
        if (!disposed && nextSet && typeof nextSet === 'object') {
          settings = nextSet;
        }
      });
      unlistenEntitlement = await subscribeEvent<EntitlementStatus>(
        'entitlement-updated',
        (nextEnt) => {
          if (!disposed && nextEnt) entitlement = nextEnt;
        }
      );
    })();

    return () => {
      if (unlistenProjectOpened) unlistenProjectOpened();
      if (unlistenSession) unlistenSession();
      if (unlistenSettings) unlistenSettings();
      if (unlistenEntitlement) unlistenEntitlement();
    };
  });

  onDestroy(() => {
    disposed = true;
    if (noticeTimer) clearTimeout(noticeTimer);
    if (beautifySaveTimer) clearTimeout(beautifySaveTimer);
    if (workCanvas) {
      workCanvas.width = 0;
      workCanvas.height = 0;
      workCanvas = null;
    }
    if (contentCompositeCanvas) {
      contentCompositeCanvas.width = 0;
      contentCompositeCanvas.height = 0;
      contentCompositeCanvas = null;
    }
  });
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onmousemove={handleWindowMouseMove}
  onmouseup={handleWindowMouseUp}
  onpaste={handlePaste}
/>

<div class="annotator-shell">
  <input
    bind:this={overlayFileInputEl}
    type="file"
    accept="image/*"
    class="sr-file-input"
    onchange={handleOverlayFilePicked}
  />

  <!-- Top Bar -->
  <header class="studio-topbar" aria-label="独立标注工作台顶部工具栏">
    <div class="topbar-group">
      <button
        type="button"
        class="top-btn"
        title="打开本地图片继续标注"
        aria-label="打开本地图片"
        onclick={handleOpenLocalFile}
      >
        <Icon name="folder" size={14} />
        <span>打开</span>
      </button>

      <div class="sep"></div>

      <button
        type="button"
        class="top-btn icon-only"
        disabled={!frameLoaded || zoom <= 0.25}
        title="缩小画布"
        aria-label="缩小画布视图"
        onclick={() => setZoomClamped(zoom - 0.15)}
      >
        −
      </button>
      <span class="zoom-readout mono" aria-label="当前缩放比例">{Math.round(zoom * 100)}%</span>
      <button
        type="button"
        class="top-btn icon-only"
        disabled={!frameLoaded || zoom >= 4}
        title="放大画布"
        aria-label="放大画布视图"
        onclick={() => setZoomClamped(zoom + 0.15)}
      >
        +
      </button>
      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded}
        title="适应窗口 (Ctrl+0)"
        aria-label="画布适应当前窗口"
        onclick={fitCanvasToViewport}
      >
        适应
      </button>
      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded}
        title="原始像素 1:1 (Ctrl+1)"
        aria-label="以 1 比 1 原始像素显示"
        onclick={() => setZoomClamped(1)}
      >
        1:1
      </button>

      <div class="sep"></div>

      <div class="seg-group" role="group" aria-label="画布衬底背景切换">
        <button
          type="button"
          class="seg-btn"
          class:active={backdrop === 'dark'}
          aria-label="切换深色画布背景"
          onclick={() => (backdrop = 'dark')}
        >
          深色
        </button>
        <button
          type="button"
          class="seg-btn"
          class:active={backdrop === 'light'}
          aria-label="切换浅色画布背景"
          onclick={() => (backdrop = 'light')}
        >
          浅色
        </button>
        <button
          type="button"
          class="seg-btn"
          class:active={backdrop === 'checker'}
          aria-label="切换透明棋盘格画布背景"
          onclick={() => (backdrop = 'checker')}
        >
          棋盘格
        </button>
      </div>

      <div class="sep"></div>

      <button
        type="button"
        class="top-btn"
        class:active={cropMode}
        disabled={!frameLoaded}
        title="自由裁剪画布尺寸"
        aria-label="开关裁剪画布模式"
        onclick={handleToggleCropMode}
      >
        <Icon name="scissors" size={14} />
        <span>裁剪画布</span>
      </button>

      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded}
        title="画布四周外扩 48px 留白，方便放置气泡与说明"
        aria-label="画布外扩留白 48 像素"
        onclick={() => handleExtendCanvas(48)}
      >
        <Icon name="plus" size={14} />
        <span>外扩 +48px</span>
      </button>

      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded}
        title="选择图片叠加拼图，也支持直接 Ctrl+V 粘贴剪贴板图片"
        aria-label="叠加本地图片或粘贴拼图"
        onclick={() => overlayFileInputEl?.click()}
      >
        <Icon name="image" size={14} />
        <span>叠加图片</span>
      </button>
    </div>

    <div class="topbar-group">
      <button
        type="button"
        class="top-btn"
        class:active={showMockupPanel || mockupConfig.frameId !== 'none'}
        disabled={!frameLoaded}
        title="为截图套用高清桌面窗口、浏览器、旗舰手机、超薄笔记本、平板或悬浮磨砂玻璃外壳"
        aria-label="开关样机与窗口外壳面板"
        onclick={() => {
          showMockupPanel = !showMockupPanel;
        }}
      >
        <Icon name="monitor" size={14} />
        <span>
          {mockupConfig.frameId === 'none' ? '样机外壳' : `外壳·${activeMockupPreset.name}`}
        </span>
      </button>

      <button
        type="button"
        class="top-btn"
        class:active={showBeautifyPanel}
        disabled={!frameLoaded}
        title="开关圆角阴影与渐变衬底美化面板"
        aria-label="开关美化面板"
        onclick={async () => {
          if (!isPro) {
            await openPaywall('advanced_annotation').catch(() => {});
            return;
          }
          showBeautifyPanel = !showBeautifyPanel;
        }}
      >
        <Icon name="sparkles" size={14} />
        <span>美化</span>
      </button>

      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded || busy}
        title="一键生成 fwpt.cn 免配置云闪传短链与画面空间锚点批注页"
        aria-label="打开云端短链与空间批注分享弹窗"
        onclick={() => {
          showShareModal = true;
        }}
      >
        <Icon name="cloud" size={14} />
        <span>云闪传短链</span>
      </button>

      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded || busy || savingVectorProject}
        title="保存纯净原图与非破坏矢量标注图层工程，后续从历史记录或快速访问可随时二次移箭头、改文字、删打码"
        aria-label="保存非破坏矢量图层工程"
        onclick={() => {
          if (textDraft) commitTextDraft();
          void persistVectorProjectSidecar({ manual: true });
        }}
      >
        <Icon name="layers" size={14} />
        <span>{savingVectorProject ? '保存图层…' : activeProjectKey ? '图层可改 · 已存' : '保存图层'}</span>
      </button>

      <div class="sep"></div>

      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded || busy}
        title="上传图床并自动复制链接"
        aria-label="上传标注图到图床"
        onclick={handleUploadImage}
      >
        <Icon name="upload" size={14} />
        <span>上传</span>
      </button>
      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded || busy}
        title="桌面置顶贴图 (P)"
        aria-label="将当前标注图置顶贴图"
        onclick={() => handleExportAction('pin')}
      >
        <Icon name="pin" size={14} />
        <span>贴图</span>
      </button>
      <button
        type="button"
        class="top-btn"
        disabled={!frameLoaded || busy}
        title="保存文件 (Ctrl+S)"
        aria-label="保存标注图到本地文件"
        onclick={() => handleExportAction('save')}
      >
        <Icon name="save" size={14} />
        <span>保存</span>
      </button>
      <button
        type="button"
        class="top-btn primary"
        disabled={!frameLoaded || busy}
        title="复制到剪贴板 (Ctrl+C)"
        aria-label="复制标注图到剪贴板"
        onclick={() => handleExportAction('copy')}
      >
        <Icon name="copy" size={14} />
        <span>{busy ? '处理中…' : '复制'}</span>
      </button>
    </div>
  </header>

  <!-- Secondary Properties, History & Multi-Select / Alignment Bar -->
  <div class="prop-bar" role="toolbar" aria-label="标注样式与多选对齐属性栏">
    <div class="prop-group">
      <button
        type="button"
        class="prop-btn"
        disabled={!canUndo}
        title="撤销 (Ctrl+Z)"
        aria-label="撤销上一步操作"
        onclick={handleUndo}
      >
        ↶ 撤销
      </button>
      <button
        type="button"
        class="prop-btn"
        disabled={!canRedo}
        title="重做 (Ctrl+Y)"
        aria-label="重做操作"
        onclick={handleRedo}
      >
        ↷ 重做
      </button>
      <button
        type="button"
        class="prop-btn danger"
        disabled={annotations.length === 0}
        title="清空全部标注"
        aria-label="清空全部标注"
        onclick={handleClearAnnotations}
      >
        清空
      </button>
    </div>

    <div class="sep"></div>

    <div class="prop-group swatches" role="group" aria-label="标注颜色">
      {#each ANNOTATION_COLORS as color (color)}
        <button
          type="button"
          class="swatch-dot"
          class:selected={activeColor.toLowerCase() === color.toLowerCase()}
          style:background={color}
          aria-label={`选择标注颜色 ${color}`}
          onclick={() => (activeColor = color)}
        ></button>
      {/each}
    </div>

    <div class="sep"></div>

    <div class="prop-group" role="group" aria-label="线宽与字号">
      {#each STROKE_WIDTH_PRESETS as w (w)}
        <button
          type="button"
          class="stroke-chip"
          class:active={strokeWidth === w}
          aria-label={`选择粗细 ${w} 像素`}
          onclick={() => (strokeWidth = w)}
        >
          <span class="dot" style:width="{Math.min(11, w + 3)}px" style:height="{Math.min(11, w + 3)}px"></span>
        </button>
      {/each}
    </div>

    {#if showShapeFillControl}
      <button
        type="button"
        class="prop-btn"
        class:active={shapeFilled}
        aria-label="切换实心填充"
        onclick={() => (shapeFilled = !shapeFilled)}
      >
        {shapeFilled ? '■ 实心' : '□ 空心'}
      </button>
    {/if}

    <button
      type="button"
      class="prop-btn"
      class:active={annotationShadow}
      aria-label="开关标注柔和投影"
      onclick={() => (annotationShadow = !annotationShadow)}
    >
      {annotationShadow ? '◐ 投影开' : '○ 无投影'}
    </button>

    {#if showTextBgControl}
      <div class="sep"></div>
      <div class="prop-group" role="group" aria-label="文字与气泡背景色">
        {#each TEXT_BG_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="bg-chip"
            class:selected={normalizeTextBackgroundColor(activeTextBg) === preset.value}
            style:background={preset.value === 'transparent' ? 'transparent' : preset.value}
            title={preset.label}
            aria-label={`背景色：${preset.label}`}
            onclick={() => (activeTextBg = preset.value)}
          >
            {preset.value === 'transparent' ? '∅' : ''}
          </button>
        {/each}
      </div>
    {/if}

    {#if showRedactionControl}
      <div class="sep"></div>
      <label class="range-ctl">
        <span>打码强度</span>
        <input
          type="range"
          min="6"
          max="28"
          step="2"
          bind:value={redactionStrength}
          aria-label="调节马赛克或模糊强度"
        />
        <span class="mono">{redactionStrength}</span>
      </label>
    {/if}

    {#if showStepControl}
      <div class="sep"></div>
      <div class="prop-group">
        <span class="prop-hint">下个序号</span>
        <button
          type="button"
          class="prop-btn"
          aria-label="减小步骤序号"
          onclick={() => (customStepNext = Math.max(1, effectiveStepNext - 1))}
        >
          −
        </button>
        <span class="mono">{effectiveStepNext}</span>
        <button
          type="button"
          class="prop-btn"
          aria-label="增大步骤序号"
          onclick={() => (customStepNext = Math.min(99, effectiveStepNext + 1))}
        >
          +
        </button>
      </div>
    {/if}

    {#if showStickerStrip}
      <div class="sep"></div>
      <div class="prop-group" role="group" aria-label="选择印章贴纸样式">
        {#each STICKER_PRESETS as st (st)}
          <button
            type="button"
            class="sticker-chip"
            class:active={activeSticker === st}
            aria-label={`选择贴纸 ${st}`}
            onclick={() => (activeSticker = st)}
          >
            {st}
          </button>
        {/each}
      </div>
    {/if}

    {#if hasSelection}
      <div class="sep"></div>
      <div class="prop-group" role="group" aria-label="选中图层操作">
        <button
          type="button"
          class="prop-btn"
          title="复制选中标注 (Ctrl+D)"
          aria-label="复制选中标注"
          onclick={handleDuplicateSelected}
        >
          复制
        </button>
        <button
          type="button"
          class="prop-btn"
          title="置顶图层"
          aria-label="将选中标注置于顶层"
          onclick={handleBringToFront}
        >
          置顶
        </button>
        <button
          type="button"
          class="prop-btn"
          title="置底图层"
          aria-label="将选中标注置于底层"
          onclick={handleSendToBack}
        >
          置底
        </button>
        <button
          type="button"
          class="prop-btn danger"
          title="删除选中标注 (Delete)"
          aria-label="删除选中标注"
          onclick={handleDeleteSelected}
        >
          删除
        </button>
      </div>
    {/if}

    {#if hasMultiSelection}
      <div class="sep"></div>
      <div class="prop-group" role="group" aria-label="多选标注对齐">
        <button
          type="button"
          class="prop-btn"
          aria-label="多选左对齐"
          onclick={() => handleAlignSelected('left')}
        >
          左对齐
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="多选水平居中对齐"
          onclick={() => handleAlignSelected('centerX')}
        >
          水平居中
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="多选右对齐"
          onclick={() => handleAlignSelected('right')}
        >
          右对齐
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="多选顶对齐"
          onclick={() => handleAlignSelected('top')}
        >
          顶对齐
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="多选垂直居中对齐"
          onclick={() => handleAlignSelected('centerY')}
        >
          垂直居中
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="多选底对齐"
          onclick={() => handleAlignSelected('bottom')}
        >
          底对齐
        </button>
      </div>
    {/if}

    {#if cropMode}
      <div class="sep"></div>
      <div class="prop-group">
        <span class="mono crop-dim">裁剪：{cropRect.width} × {cropRect.height}</span>
        <button
          type="button"
          class="prop-btn primary"
          aria-label="确认应用画布裁剪"
          onclick={handleApplyCrop}
        >
          ✓ 应用裁剪
        </button>
        <button
          type="button"
          class="prop-btn"
          aria-label="取消画布裁剪"
          onclick={() => (cropMode = false)}
        >
          ✕ 取消
        </button>
      </div>
    {/if}
  </div>

  <!-- Main Workspace: Left Tool Rail + Scrollable Zoom Canvas -->
  <div class="workspace-body">
    <nav class="tool-rail" aria-label="20 项专业标注工具栏">
      {#each TOOL_RAIL as tool (tool.id)}
        <button
          type="button"
          class="rail-btn"
          class:active={activeTool === tool.id}
          title={`${tool.label} (${tool.shortcut})${tool.isPro && !isPro ? ' · Pro' : ''}`}
          aria-label={`${tool.label}（快捷键 ${tool.shortcut}）`}
          aria-pressed={activeTool === tool.id}
          onclick={() => selectTool(tool.id)}
        >
          <span class="rail-icon">{tool.icon}</span>
          {#if tool.isPro && !isPro}
            <span class="rail-pro">P</span>
          {/if}
        </button>
      {/each}
    </nav>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <main
      bind:this={stageScrollEl}
      class="stage-scroll"
      class:bg-dark={backdrop === 'dark'}
      class:bg-light={backdrop === 'light'}
      class:bg-checker={backdrop === 'checker'}
      onwheel={handleWheel}
      ondragover={(e) => e.preventDefault()}
      ondrop={handleStageDrop}
    >
      {#if !frameLoaded}
        <div class="empty-stage">
          <Icon name={loadingFrame ? 'loader' : 'image'} size={36} />
          <h3>{loadingFrame ? '正在载入截图画面…' : '独立标注与美化工作台'}</h3>
          <p>支持直接粘贴图片（Ctrl+V）、拖入本地图片，或从截图工具栏一键转入精修。</p>
          {#if !loadingFrame}
            <button
              type="button"
              class="btn btn-primary"
              aria-label="打开本地图片开始标注"
              onclick={handleOpenLocalFile}
            >
              <Icon name="folder" size={15} />
              <span>打开本地图片</span>
            </button>
          {/if}
        </div>
      {:else}
        <div
          class="canvas-frame"
          style:width="{displayWidthPx}px"
          style:height="{displayHeightPx}px"
        >
          <canvas
            bind:this={displayCanvasEl}
            class="stage-canvas"
            class:crosshair={activeTool !== 'select' && !cropMode}
            style:width="{displayWidthPx}px"
            style:height="{displayHeightPx}px"
            onmousedown={handleCanvasMouseDown}
            ondblclick={handleCanvasDoubleClick}
          ></canvas>

          {#if cropMode}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="crop-box"
              style:left="{Math.round((mockupLayout.contentX + cropRect.x) * zoom)}px"
              style:top="{Math.round((mockupLayout.contentY + cropRect.y) * zoom)}px"
              style:width="{Math.round(cropRect.width * zoom)}px"
              style:height="{Math.round(cropRect.height * zoom)}px"
              onmousedown={(e) => handleCropHandleDown('move', e)}
            >
              <button
                type="button"
                class="crop-handle nw"
                aria-label="拖动裁剪框左上角"
                onmousedown={(e) => handleCropHandleDown('nw', e)}
              ></button>
              <button
                type="button"
                class="crop-handle ne"
                aria-label="拖动裁剪框右上角"
                onmousedown={(e) => handleCropHandleDown('ne', e)}
              ></button>
              <button
                type="button"
                class="crop-handle sw"
                aria-label="拖动裁剪框左下角"
                onmousedown={(e) => handleCropHandleDown('sw', e)}
              ></button>
              <button
                type="button"
                class="crop-handle se"
                aria-label="拖动裁剪框右下角"
                onmousedown={(e) => handleCropHandleDown('se', e)}
              ></button>
            </div>
          {/if}

          {#if textDraft}
            <div
              class="inline-text-wrap"
              style:left="{Math.round((mockupLayout.contentX + textDraft.x) * zoom)}px"
              style:top="{Math.round((mockupLayout.contentY + textDraft.y) * zoom)}px"
            >
              <textarea
                bind:this={textAreaEl}
                class="inline-textarea"
                rows="2"
                bind:value={textDraft.value}
                placeholder={textDraft.kind === 'callout' ? '输入气泡注释文字，Enter 确认' : '输入文字标注，Enter 确认'}
                aria-label="输入标注文字内容"
                style:color={textDraft.kind === 'callout' ? (isLightHexColor(activeColor) ? '#0F172A' : '#FFFFFF') : activeColor}
                style:background={textDraft.kind === 'callout' ? activeColor : activeTextBg === 'transparent' ? 'rgba(15, 23, 42, 0.85)' : activeTextBg}
                style:font-size="{Math.max(13, Math.round(computeTextFontSize(strokeWidth) * zoom))}px"
              ></textarea>
            </div>
          {/if}
        </div>
      {/if}
    </main>
  </div>

  <!-- Bottom Status Strip -->
  <footer class="status-bar">
    <span class="mono">
      {frameLoaded
        ? `${mockupLayout.totalWidth} × ${mockupLayout.totalHeight} px${mockupConfig.frameId !== 'none' ? `（含${activeMockupPreset.name}）` : ''} · ${annotations.length} 项标注${activeProjectKey ? ` · 图层可改（已关联非破坏矢量工程${restoredLayerCount > 0 ? ` ${restoredLayerCount} 层` : ''}）` : ''}`
        : '等待载入画面'}
    </span>
    <span class="status-tip">
      {statusNotice || '提示：Shift+点击可多选对齐 · 双击文字或气泡可编辑 · 可一键套用设备样机外壳或生成云闪传批注短链'}
    </span>
  </footer>

  {#if showMockupPanel}
    <aside class="mockup-floating-panel" aria-label="设备样机与窗口外壳设置面板">
      <div class="mockup-head">
        <strong>设备与窗口样机外壳</strong>
        <button
          type="button"
          class="prop-btn"
          aria-label="关闭样机外壳面板"
          onclick={() => (showMockupPanel = false)}
        >
          ✕
        </button>
      </div>

      <div class="mockup-grid" role="group" aria-label="选择样机外壳预设">
        {#each MOCKUP_FRAME_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="mockup-card"
            class:active={mockupConfig.frameId === preset.id}
            aria-pressed={mockupConfig.frameId === preset.id}
            aria-label={`应用样机外壳 ${preset.name}`}
            onclick={() => selectMockupPreset(preset.id)}
          >
            <span class="mockup-badge">{preset.badge}</span>
            <span class="mockup-name">{preset.name}</span>
          </button>
        {/each}
      </div>

      {#if mockupConfig.frameId !== 'none'}
        <label class="mockup-field">
          <span>{activeMockupPreset.isUrlTitle ? '浏览器地址栏文本' : '窗口标题 / 顶部说明'}</span>
          <input
            type="text"
            class="mockup-input"
            maxlength="80"
            value={mockupConfig.titleText}
            placeholder={activeMockupPreset.isUrlTitle ? 'https://fwpt.cn' : '输入窗口标题（留空可隐藏）'}
            aria-label="编辑样机外壳标题或网址文字"
            oninput={(e) => {
              mockupConfig = { ...mockupConfig, titleText: e.currentTarget.value };
            }}
          />
        </label>

        <div class="mockup-field">
          <span>衬底背景风格</span>
          <div class="backdrop-swatches" role="group" aria-label="选择样机外围衬底背景">
            {#each MOCKUP_BACKDROP_OPTIONS as opt (opt.id)}
              <button
                type="button"
                class="bd-swatch"
                class:active={mockupConfig.backdropStyle === opt.id}
                style:background={opt.previewCss}
                title={opt.label}
                aria-label={`衬底背景设为${opt.label}`}
                onclick={() => {
                  mockupConfig = { ...mockupConfig, backdropStyle: opt.id as MockupBackdropStyle };
                }}
              >
                <span>{opt.label}</span>
              </button>
            {/each}
          </div>
        </div>

        <label class="mockup-field">
          <div class="mockup-row">
            <span>外边距留白</span>
            <span class="mono">{mockupConfig.paddingPx} px</span>
          </div>
          <input
            type="range"
            min="0"
            max="140"
            step="4"
            value={mockupConfig.paddingPx}
            aria-label="调节样机外边距留白像素"
            oninput={(e) => {
              mockupConfig = { ...mockupConfig, paddingPx: Number(e.currentTarget.value) };
            }}
          />
        </label>

        <label class="mockup-field">
          <div class="mockup-row">
            <span>立体投影强度</span>
            <span class="mono">{Math.round(mockupConfig.shadowStrength * 100)}%</span>
          </div>
          <input
            type="range"
            min="0"
            max="1"
            step="0.05"
            value={mockupConfig.shadowStrength}
            aria-label="调节样机外壳立体投影强度"
            oninput={(e) => {
              mockupConfig = { ...mockupConfig, shadowStrength: Number(e.currentTarget.value) };
            }}
          />
        </label>
      {/if}
    </aside>
  {/if}

  {#if showBeautifyPanel}
    <BeautifyPanel
      config={beautifyConfig}
      onChange={handleBeautifyChange}
      onClose={() => (showBeautifyPanel = false)}
    />
  {/if}

  <ShareLinkModal
    open={showShareModal}
    defaultTitle="瞬贴精修标注图"
    defaultBrandName="瞬贴 PinShot"
    mediaKind="image"
    width={mockupLayout.totalWidth}
    height={mockupLayout.totalHeight}
    getOfficialMediaPayload={buildOfficialSharePayload}
    onPublish={isPro ? handlePublishSharePage : undefined}
    onClose={() => (showShareModal = false)}
  />
</div>

<style>
  .annotator-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg-canvas);
    color: var(--text-primary);
    overflow: hidden;
  }

  .sr-file-input {
    display: none;
  }

  .studio-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 12px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .topbar-group,
  .prop-group {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .sep {
    width: 1px;
    height: 18px;
    background: var(--border-subtle);
    margin: 0 2px;
  }

  .top-btn {
    height: 30px;
    padding: 0 10px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .top-btn.icon-only {
    width: 28px;
    padding: 0;
    justify-content: center;
    font-size: 14px;
  }

  .top-btn:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .top-btn.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .top-btn.primary {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .top-btn.primary:hover:not(:disabled) {
    background: var(--brand-hover);
  }

  .zoom-readout {
    min-width: 46px;
    text-align: center;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .seg-group {
    display: inline-flex;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    overflow: hidden;
  }

  .seg-btn {
    height: 28px;
    padding: 0 8px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-surface-subtle);
  }

  .seg-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .prop-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 6px 12px;
    background: var(--bg-sidebar);
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .prop-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }

  .prop-btn:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .prop-btn.active,
  .prop-btn.primary {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .prop-btn.danger {
    color: var(--status-danger);
  }

  .prop-hint,
  .crop-dim {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .swatches {
    gap: 4px;
  }

  .swatch-dot {
    width: 17px;
    height: 17px;
    border-radius: 999px;
    border: 1.5px solid var(--border-strong);
    padding: 0;
  }

  .swatch-dot.selected {
    transform: scale(1.18);
    border: 2px solid var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-ring);
  }

  .stroke-chip {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .stroke-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .stroke-chip .dot {
    border-radius: 999px;
    background: var(--text-primary);
    display: block;
  }

  .bg-chip {
    width: 20px;
    height: 20px;
    border-radius: 5px;
    border: 1.5px solid var(--border-strong);
    font-size: 10px;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .bg-chip.selected {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-ring);
  }

  .range-ctl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .range-ctl input[type='range'] {
    width: 72px;
  }

  .sticker-chip {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    font-size: 13px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .sticker-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .workspace-body {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .tool-rail {
    width: 48px;
    flex-shrink: 0;
    background: var(--bg-card);
    border-right: 1px solid var(--border-subtle);
    padding: 8px 6px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    overflow-y: auto;
  }

  .rail-btn {
    position: relative;
    width: 34px;
    height: 32px;
    border-radius: 8px;
    color: var(--text-secondary);
    font-size: 15px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .rail-btn:hover {
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
  }

  .rail-btn.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .rail-pro {
    position: absolute;
    top: 1px;
    right: 2px;
    font-size: 8px;
    font-weight: 800;
    color: var(--status-warning);
  }

  .stage-scroll {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 28px;
  }

  .stage-scroll.bg-dark {
    background: #0f172a;
  }

  .stage-scroll.bg-light {
    background: #e2e8f0;
  }

  .stage-scroll.bg-checker {
    background-color: #ffffff;
    background-image:
      linear-gradient(45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(-45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #cbd5e1 75%),
      linear-gradient(-45deg, transparent 75%, #cbd5e1 75%);
    background-size: 18px 18px;
    background-position:
      0 0,
      0 9px,
      9px -9px,
      -9px 0;
  }

  .empty-stage {
    max-width: 360px;
    padding: 28px;
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--text-secondary);
  }

  .empty-stage h3 {
    margin: 0;
    font-size: 15px;
    color: var(--text-primary);
  }

  .empty-stage p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .canvas-frame {
    position: relative;
    flex-shrink: 0;
    box-shadow: var(--shadow-lg);
    border-radius: 4px;
  }

  .stage-canvas {
    display: block;
    border-radius: 4px;
  }

  .stage-canvas.crosshair {
    cursor: crosshair;
  }

  .crop-box {
    position: absolute;
    border: 2px solid #38bdf8;
    box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.45);
    cursor: move;
  }

  .crop-handle {
    position: absolute;
    width: 12px;
    height: 12px;
    border-radius: 999px;
    background: #ffffff;
    border: 2px solid #0284c7;
    padding: 0;
  }

  .crop-handle.nw {
    top: -6px;
    left: -6px;
    cursor: nwse-resize;
  }

  .crop-handle.ne {
    top: -6px;
    right: -6px;
    cursor: nesw-resize;
  }

  .crop-handle.sw {
    bottom: -6px;
    left: -6px;
    cursor: nesw-resize;
  }

  .crop-handle.se {
    bottom: -6px;
    right: -6px;
    cursor: nwse-resize;
  }

  .inline-text-wrap {
    position: absolute;
    z-index: 20;
  }

  .inline-textarea {
    min-width: 170px;
    min-height: 44px;
    padding: 6px 9px;
    border-radius: 8px;
    border: 1.5px solid #38bdf8;
    font-weight: 600;
    line-height: 1.32;
    resize: both;
    outline: none;
    box-shadow: var(--shadow-md);
  }

  .status-bar {
    height: 28px;
    padding: 0 12px;
    background: var(--bg-card);
    border-top: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 11.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .status-tip {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mockup-floating-panel {
    position: fixed;
    top: 86px;
    right: 16px;
    width: 312px;
    max-height: calc(100vh - 124px);
    overflow-y: auto;
    z-index: 45;
    padding: 13px 14px;
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    gap: 11px;
  }

  .mockup-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
  }

  .mockup-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .mockup-card {
    padding: 7px 6px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    text-align: left;
  }

  .mockup-card:hover {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .mockup-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .mockup-badge {
    font-size: 9.5px;
    font-weight: 700;
    opacity: 0.72;
  }

  .mockup-name {
    font-size: 11px;
    font-weight: 700;
    line-height: 1.2;
  }

  .mockup-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .mockup-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .mockup-input {
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .backdrop-swatches {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .bd-swatch {
    height: 28px;
    border-radius: 7px;
    border: 1.5px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 4px;
  }

  .bd-swatch span {
    font-size: 10px;
    font-weight: 700;
    color: #ffffff;
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.78);
  }

  .bd-swatch.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-ring);
  }
</style>
