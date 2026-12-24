<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon, { type IconName } from '../components/Icon.svelte';
  import {
    closePhotoEditor,
    copyEditedPhotoBinary,
    copyTextToClipboard,
    frameUrl,
    getActivePhotoEditorSession,
    isTauriRuntime,
    openLocalImageForAnnotation,
    openPhotoInEditor,
    openSplitCompare,
    pickLocalImagePath,
    pickSaveFilePath,
    pinEditedPhotoBinary,
    runOcrOnBinary,
    runSmartAutoRedactBinary,
    saveEditedPhotoBinary,
    scanQrOnBinary,
    subscribeEvent,
    uploadEditedPhotoBinary,
  } from '../lib/api';
  import {
    ANNOTATION_COLORS,
    STROKE_WIDTH_PRESETS,
    TEXT_BG_PRESETS,
    computeTextFontSize,
    constrainPointWithShift,
    getNextStepNumber,
    hitTestAnnotation,
    moveAnnotation,
    resizeAnnotationHandle,
    type AnnotationItem,
    type AnnotationToolId,
    type HandleKind,
  } from '../lib/annotationEngine';
  import {
    CROP_ASPECT_OPTIONS,
    PHOTO_FILTER_PRESETS,
    PHOTO_FRAME_PRESETS,
    PhotoHistoryStack,
    clampCropRect,
    computeCroppedOutputDims,
    computeTransformedBaseDims,
    createDefaultAdjustments,
    createDefaultPhotoEditState,
    disposePhotoWorkCanvas,
    fitCropRectToAspect,
    renderPhotoToCanvas,
    type CropAspectPresetId,
    type NormalizedCropRect,
    type PhotoAdjustments,
    type PhotoEditState,
    type PhotoRenderMetrics,
  } from '../lib/photoEditor';
  import {
    formatFileSize,
    type PhotoEditorSession,
    type PhotoExportFormat,
  } from '../lib/types';

  type InspectorTab = 'adjust' | 'crop' | 'annotate' | 'frame' | 'export';
  type CropDragKind = 'move' | 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';

  const MODE_TABS: Array<{ id: InspectorTab; icon: IconName; label: string }> = [
    { id: 'adjust', icon: 'sliders', label: '调色滤镜' },
    { id: 'crop', icon: 'scissors', label: '裁剪变换' },
    { id: 'annotate', icon: 'edit', label: '标注打码' },
    { id: 'frame', icon: 'sparkles', label: '画框水印' },
    { id: 'export', icon: 'save', label: '保存导出' },
  ];

  const ADJUST_SLIDERS: Array<{
    key: keyof PhotoAdjustments;
    label: string;
    min: number;
    max: number;
    step: number;
    unit?: string;
  }> = [
    { key: 'exposure', label: '曝光', min: -100, max: 100, step: 1 },
    { key: 'brightness', label: '亮度', min: -100, max: 100, step: 1 },
    { key: 'contrast', label: '对比度', min: -100, max: 100, step: 1 },
    { key: 'saturation', label: '饱和度', min: -100, max: 100, step: 1 },
    { key: 'temperature', label: '色温', min: -100, max: 100, step: 1 },
    { key: 'tint', label: '色调', min: -100, max: 100, step: 1 },
    { key: 'highlights', label: '高光', min: -100, max: 100, step: 1 },
    { key: 'shadows', label: '阴影', min: -100, max: 100, step: 1 },
    { key: 'sharpen', label: '锐化', min: 0, max: 100, step: 1 },
    { key: 'vignette', label: '暗角', min: 0, max: 100, step: 1 },
    { key: 'blur', label: '全局柔焦', min: 0, max: 20, step: 0.5, unit: 'px' },
  ];

  const ANNOTATE_TOOLS: Array<{ id: AnnotationToolId; label: string; short: string }> = [
    { id: 'select', label: '选择与移动标注', short: '选择' },
    { id: 'rect', label: '矩形框选', short: '矩形' },
    { id: 'ellipse', label: '圆形椭圆', short: '椭圆' },
    { id: 'arrow', label: '指示箭头', short: '箭头' },
    { id: 'line', label: '直线段', short: '直线' },
    { id: 'pen', label: '自由画笔', short: '画笔' },
    { id: 'highlight', label: '荧光笔高亮', short: '荧光' },
    { id: 'stepNumber', label: '自增步骤序号', short: '序号' },
    { id: 'text', label: '文字标注', short: '文字' },
    { id: 'mosaic', label: '像素马赛克（免费）', short: '马赛克' },
    { id: 'blur', label: '高斯模糊打码（免费）', short: '模糊' },
    { id: 'spotlight', label: '聚光灯聚焦', short: '聚光' },
    { id: 'ruler', label: '像素测距标尺', short: '标尺' },
    { id: 'loupe', label: '局部放大镜', short: '放大镜' },
    { id: 'eraser', label: '智能背景擦除', short: '擦除' },
  ];

  const EXPORT_FORMATS: Array<{
    id: PhotoExportFormat;
    label: string;
    ext: string;
    desc: string;
    hasQuality: boolean;
  }> = [
    { id: 'png', label: 'PNG', ext: 'png', desc: '无损透明 · 通用推荐', hasQuality: false },
    { id: 'jpeg', label: 'JPEG', ext: 'jpg', desc: '照片压缩 · 体积小巧', hasQuality: true },
    { id: 'webp', label: 'WebP', ext: 'webp', desc: '网页动静通用 · 高画质', hasQuality: false },
    { id: 'bmp', label: 'BMP', ext: 'bmp', desc: '未压缩位图 · 兼容老系统', hasQuality: false },
    { id: 'tiff', label: 'TIFF', ext: 'tiff', desc: '印刷归档 · 高保真', hasQuality: false },
    { id: 'ico', label: 'ICO', ext: 'ico', desc: '桌面图标 · 自动 256px', hasQuality: false },
    { id: 'pdf', label: 'PDF', ext: 'pdf', desc: '单页文档 · 方便打印发送', hasQuality: true },
  ];

  const WATERMARK_POSITIONS: Array<{ id: string; label: string }> = [
    { id: 'bottom_right', label: '右下角' },
    { id: 'bottom_left', label: '左下角' },
    { id: 'top_right', label: '右上角' },
    { id: 'top_left', label: '左上角' },
    { id: 'center_tile', label: '全图平铺防伪' },
  ];

  let session = $state<PhotoEditorSession | null>(null);
  let editState = $state<PhotoEditState>(createDefaultPhotoEditState(1920, 1080));
  let activeTab = $state<InspectorTab>('adjust');
  let loadingPhoto = $state(false);
  let loadError = $state('');
  let dropActive = $state(false);
  let busyLabel = $state('');
  let statusToast = $state('');
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  // Source decoded HTMLImageElement & natural dimensions
  let sourceImage = $state<HTMLImageElement | null>(null);
  let srcWidth = $state(0);
  let srcHeight = $state(0);

  // History undo/redo state
  const historyStack = new PhotoHistoryStack(50);
  let canUndo = $state(false);
  let canRedo = $state(false);
  let dirty = $state(false);
  let sliderSnapshotTaken = false;

  // Viewport, zoom & compare
  let stageEl = $state<HTMLDivElement | null>(null);
  let previewCanvasEl = $state<HTMLCanvasElement | null>(null);
  let stageWidth = $state(900);
  let stageHeight = $state(640);
  let fitMode = $state(true);
  let manualZoom = $state(1.0);
  let showOriginal = $state(false);
  let lastRenderMetrics = $state<PhotoRenderMetrics>({
    outputWidth: 1,
    outputHeight: 1,
    photoX: 0,
    photoY: 0,
    photoW: 1,
    photoH: 1,
  });

  // Annotation interactive state
  let activeAnnotTool = $state<AnnotationToolId>('rect');
  let annotColor = $state('#EF4444');
  let annotStrokeWidth = $state(4);
  let annotTextBg = $state('transparent');
  let annotFilled = $state(false);
  let annotMosaicBlock = $state(14);
  let annotBlurRadius = $state(10);
  let selectedAnnotId = $state<string | null>(null);
  let drawingAnnot = $state<AnnotationItem | null>(null);
  let dragAnnotMode = $state<'draw' | 'move' | 'resize' | null>(null);
  let dragAnnotHandle = $state<HandleKind | null>(null);
  let dragAnnotLastPt = { x: 0, y: 0 };
  let dragAnnotMutated = false;

  // Floating inline text input state
  let textDraftOpen = $state(false);
  let textDraftValue = $state('');
  let textDraftPhotoX = $state(0);
  let textDraftPhotoY = $state(0);
  let textDraftScreenX = $state(80);
  let textDraftScreenY = $state(80);
  let textInputEl = $state<HTMLTextAreaElement | null>(null);

  // Interactive crop drag state
  let cropDragKind = $state<CropDragKind | null>(null);
  let cropDragStartClient = { x: 0, y: 0 };
  let cropDragStartRect: NormalizedCropRect = { x: 0, y: 0, w: 1, h: 1 };

  // Export panel state
  let exportFormat = $state<PhotoExportFormat>('png');
  let exportQuality = $state(92);
  let saveToHistory = $state(true);
  let overwriteArmed = $state(false);
  let overwriteArmTimer: ReturnType<typeof setTimeout> | null = null;

  // Derived geometry & view metrics
  const baseDims = $derived(
    computeTransformedBaseDims(srcWidth || 1, srcHeight || 1, editState.transform.rotate90)
  );
  const outputDims = $derived(
    computeCroppedOutputDims(srcWidth || 1, srcHeight || 1, editState.transform)
  );
  const totalOutputW = $derived(
    outputDims.width + (editState.frame.enabled ? editState.frame.paddingPx * 2 : 0)
  );
  const totalOutputH = $derived(
    outputDims.height + (editState.frame.enabled ? editState.frame.paddingPx * 2 : 0)
  );
  const displayCanvasNaturalW = $derived(activeTab === 'crop' ? baseDims.width : totalOutputW);
  const displayCanvasNaturalH = $derived(activeTab === 'crop' ? baseDims.height : totalOutputH);

  const effectiveZoom = $derived.by(() => {
    if (!fitMode) return manualZoom;
    const availW = Math.max(120, stageWidth - 56);
    const availH = Math.max(120, stageHeight - 56);
    const ratio = Math.min(availW / Math.max(1, displayCanvasNaturalW), availH / Math.max(1, displayCanvasNaturalH));
    return Math.min(2.5, Math.max(0.05, ratio));
  });

  const displayCssW = $derived(Math.max(1, Math.round(displayCanvasNaturalW * effectiveZoom)));
  const displayCssH = $derived(Math.max(1, Math.round(displayCanvasNaturalH * effectiveZoom)));

  const siblingCount = $derived(session?.siblings?.length ?? 0);
  const siblingIndex = $derived(session?.currentSiblingIndex ?? -1);
  const canStepPrev = $derived(siblingCount > 1 && siblingIndex > 0);
  const canStepNext = $derived(siblingCount > 1 && siblingIndex >= 0 && siblingIndex < siblingCount - 1);

  const selectedExportSpec = $derived(
    EXPORT_FORMATS.find((f) => f.id === exportFormat) ?? EXPORT_FORMATS[0]
  );

  function flashToast(msg: string): void {
    statusToast = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      statusToast = '';
    }, 3000);
  }

  function errMsg(err: unknown): string {
    if (typeof err === 'string') return err;
    if (err && typeof err === 'object' && 'message' in err) {
      return String((err as { message: unknown }).message);
    }
    return String(err);
  }

  function syncHistoryFlags(): void {
    canUndo = historyStack.canUndo();
    canRedo = historyStack.canRedo();
  }

  function pushUndoSnapshot(): void {
    historyStack.push(editState);
    dirty = true;
    syncHistoryFlags();
  }

  function handleUndo(): void {
    const prev = historyStack.undo(editState);
    if (!prev) return;
    editState = prev;
    selectedAnnotId = null;
    syncHistoryFlags();
    flashToast('已撤销上一步编辑');
  }

  function handleRedo(): void {
    const next = historyStack.redo(editState);
    if (!next) return;
    editState = next;
    selectedAnnotId = null;
    syncHistoryFlags();
    flashToast('已重做编辑');
  }

  function beginSliderGesture(): void {
    if (!sliderSnapshotTaken) {
      pushUndoSnapshot();
      sliderSnapshotTaken = true;
    }
  }

  function endSliderGesture(): void {
    sliderSnapshotTaken = false;
    schedulePreviewRender(false);
  }

  function inferDefaultExportFormat(s: PhotoEditorSession): PhotoExportFormat {
    const fmt = (s.formatLabel || '').toUpperCase();
    if (fmt === 'JPEG' || fmt === 'JPG') return 'jpeg';
    if (fmt === 'WEBP') return 'webp';
    if (fmt === 'BMP') return 'bmp';
    if (fmt === 'TIFF' || fmt === 'TIF') return 'tiff';
    if (fmt === 'ICO') return 'ico';
    return 'png';
  }

  let hydrateSeq = 0;

  async function hydrateSession(next: PhotoEditorSession | null): Promise<void> {
    const seq = ++hydrateSeq;
    session = next;
    loadError = '';
    overwriteArmed = false;
    textDraftOpen = false;
    selectedAnnotId = null;
    drawingAnnot = null;
    historyStack.clear();
    syncHistoryFlags();
    dirty = false;
    fitMode = true;
    showOriginal = false;

    if (!next) {
      sourceImage = null;
      srcWidth = 0;
      srcHeight = 0;
      return;
    }

    exportFormat = inferDefaultExportFormat(next);
    loadingPhoto = true;

    const imgUrl = next.svgDataUrl ? next.svgDataUrl : frameUrl(next.frameId);
    try {
      const img = await loadImageElement(imgUrl);
      if (seq !== hydrateSeq) return;
      const nw = img.naturalWidth || next.width || 1024;
      const nh = img.naturalHeight || next.height || 1024;
      sourceImage = img;
      srcWidth = nw;
      srcHeight = nh;
      editState = createDefaultPhotoEditState(nw, nh);
      if (isTauriRuntime()) {
        void getCurrentWindow().setTitle(`${next.fileName} — 照片编辑 · 瞬贴 PinShot`);
      }
      await tick();
      if (seq !== hydrateSeq) return;
      schedulePreviewRender(false);
    } catch (err) {
      if (seq !== hydrateSeq) return;
      sourceImage = null;
      loadError = `照片加载渲染失败：${errMsg(err)}`;
    } finally {
      if (seq === hydrateSeq) {
        loadingPhoto = false;
      }
    }
  }

  function loadImageElement(src: string): Promise<HTMLImageElement> {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => resolve(img);
      img.onerror = () => reject(new Error('无法解码图片流'));
      img.src = src;
    });
  }

  let renderRafId: number | null = null;
  let refinePreviewTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingInteractivePreview = false;

  function schedulePreviewRender(interactive = sliderSnapshotTaken || cropDragKind !== null): void {
    pendingInteractivePreview = interactive;
    if (refinePreviewTimer) {
      clearTimeout(refinePreviewTimer);
      refinePreviewTimer = null;
    }
    if (renderRafId !== null) return;
    renderRafId = requestAnimationFrame(() => {
      renderRafId = null;
      const isInteractive = pendingInteractivePreview;
      renderPreviewNow(isInteractive ? 960 : 2048);
      if (isInteractive) {
        refinePreviewTimer = setTimeout(() => {
          refinePreviewTimer = null;
          if (!sliderSnapshotTaken && cropDragKind === null) {
            renderPreviewNow(2048);
          }
        }, 120);
      }
    });
  }

  function renderPreviewNow(previewMaxEdge = 2048): void {
    if (!previewCanvasEl || !sourceImage || srcWidth <= 0 || srcHeight <= 0) return;
    const renderState: PhotoEditState = drawingAnnot
      ? { ...editState, annotations: [...editState.annotations, drawingAnnot] }
      : editState;
    lastRenderMetrics = renderPhotoToCanvas(
      previewCanvasEl,
      sourceImage,
      srcWidth,
      srcHeight,
      renderState,
      {
        previewMaxEdge,
        showOriginal,
        skipCrop: activeTab === 'crop',
        selectedAnnotationId: activeTab === 'annotate' ? selectedAnnotId : null,
        showSelectionChrome: activeTab === 'annotate' && !showOriginal,
      }
    );
  }

  $effect(() => {
    // Track all reactive render dependencies cleanly
    void sourceImage;
    void srcWidth;
    void srcHeight;
    void activeTab;
    void showOriginal;
    void selectedAnnotId;
    void drawingAnnot;
    void editState.filterId;
    void editState.filterStrength;
    void editState.adjustments.exposure;
    void editState.adjustments.brightness;
    void editState.adjustments.contrast;
    void editState.adjustments.saturation;
    void editState.adjustments.temperature;
    void editState.adjustments.tint;
    void editState.adjustments.highlights;
    void editState.adjustments.shadows;
    void editState.adjustments.sharpen;
    void editState.adjustments.vignette;
    void editState.adjustments.blur;
    void editState.transform.rotate90;
    void editState.transform.straightenDeg;
    void editState.transform.flipH;
    void editState.transform.flipV;
    void editState.transform.crop.x;
    void editState.transform.crop.y;
    void editState.transform.crop.w;
    void editState.transform.crop.h;
    void editState.transform.resizeEnabled;
    void editState.transform.resizeWidth;
    void editState.transform.resizeHeight;
    void editState.frame.enabled;
    void editState.frame.presetId;
    void editState.frame.paddingPx;
    void editState.frame.borderRadiusPx;
    void editState.frame.shadowStrength;
    void editState.frame.watermark.enabled;
    void editState.frame.watermark.text;
    void editState.frame.watermark.opacity;
    void editState.frame.watermark.position;
    void editState.frame.watermark.fontSizePx;
    void editState.annotations.length;
    for (const a of editState.annotations) {
      void a.startX;
      void a.startY;
      void a.endX;
      void a.endY;
      void a.text;
      void a.color;
      void a.strokeWidth;
      void a.points.length;
    }
    schedulePreviewRender();
  });

  // ---------- Photo Navigation & File Opening ----------

  async function handlePickPhoto(): Promise<void> {
    try {
      const picked = await pickLocalImagePath('选择要打开编辑的照片');
      if (!picked) return;
      loadingPhoto = true;
      const next = await openPhotoInEditor(picked);
      await hydrateSession(next);
    } catch (err) {
      loadingPhoto = false;
      flashToast(`打开照片失败：${errMsg(err)}`);
    }
  }

  async function handleOpenPath(path: string): Promise<void> {
    try {
      loadingPhoto = true;
      const next = await openPhotoInEditor(path);
      await hydrateSession(next);
    } catch (err) {
      loadingPhoto = false;
      flashToast(`切换照片失败：${errMsg(err)}`);
    }
  }

  async function handleStepSibling(delta: -1 | 1): Promise<void> {
    if (!session || session.siblings.length <= 1) return;
    const nextIdx = session.currentSiblingIndex + delta;
    if (nextIdx < 0 || nextIdx >= session.siblings.length) return;
    await handleOpenPath(session.siblings[nextIdx].path);
  }

  // ---------- Lighting, Filters & Auto Enhance ----------

  function handleAutoEnhance(): void {
    pushUndoSnapshot();
    editState = {
      ...editState,
      adjustments: {
        ...editState.adjustments,
        exposure: 6,
        contrast: 12,
        saturation: 14,
        highlights: -8,
        shadows: 14,
        sharpen: 16,
      },
    };
    flashToast('已应用智能光影自动增强');
  }

  function handleResetAdjustments(): void {
    pushUndoSnapshot();
    editState = {
      ...editState,
      adjustments: createDefaultAdjustments(),
      filterId: 'none',
      filterStrength: 100,
    };
    flashToast('已重置全部调色与滤镜');
  }

  function handleSelectFilter(filterId: string): void {
    pushUndoSnapshot();
    editState = { ...editState, filterId };
  }

  function resetSingleAdjustment(key: keyof PhotoAdjustments): void {
    if (editState.adjustments[key] === 0) return;
    pushUndoSnapshot();
    editState = {
      ...editState,
      adjustments: { ...editState.adjustments, [key]: 0 },
    };
  }

  // ---------- Rotate, Flip, Straighten, Crop & Resize ----------

  function handleRotate90(delta: -90 | 90): void {
    pushUndoSnapshot();
    const nextRot = (((editState.transform.rotate90 + delta) % 360) + 360) % 360 as 0 | 90 | 180 | 270;
    const nextBase = computeTransformedBaseDims(srcWidth || 1, srcHeight || 1, nextRot);
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        rotate90: nextRot,
        crop: { x: 0, y: 0, w: 1, h: 1 },
        resizeWidth: nextBase.width,
        resizeHeight: nextBase.height,
      },
    };
  }

  function handleFlip(axis: 'h' | 'v'): void {
    pushUndoSnapshot();
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        flipH: axis === 'h' ? !editState.transform.flipH : editState.transform.flipH,
        flipV: axis === 'v' ? !editState.transform.flipV : editState.transform.flipV,
      },
    };
  }

  function handleApplyAspectPreset(preset: CropAspectPresetId): void {
    pushUndoSnapshot();
    const nextCrop = fitCropRectToAspect(baseDims.width, baseDims.height, preset);
    const cropW = Math.max(1, Math.round(baseDims.width * nextCrop.w));
    const cropH = Math.max(1, Math.round(baseDims.height * nextCrop.h));
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        aspectPreset: preset,
        crop: nextCrop,
        resizeWidth: editState.transform.resizeEnabled ? editState.transform.resizeWidth : cropW,
        resizeHeight: editState.transform.resizeEnabled ? editState.transform.resizeHeight : cropH,
      },
    };
  }

  function handleResetTransform(): void {
    pushUndoSnapshot();
    editState = {
      ...editState,
      transform: {
        rotate90: 0,
        straightenDeg: 0,
        flipH: false,
        flipV: false,
        crop: { x: 0, y: 0, w: 1, h: 1 },
        aspectPreset: 'free',
        resizeEnabled: false,
        resizeWidth: srcWidth || 1920,
        resizeHeight: srcHeight || 1080,
        lockAspect: true,
      },
    };
    flashToast('已重置旋转、裁剪与尺寸');
  }

  function handleResizeWidthInput(raw: number): void {
    pushUndoSnapshot();
    const val = Math.min(8192, Math.max(1, Math.round(raw || 1)));
    const ratio = outputDims.cropW / Math.max(1, outputDims.cropH);
    const nextH = editState.transform.lockAspect
      ? Math.min(8192, Math.max(1, Math.round(val / ratio)))
      : editState.transform.resizeHeight;
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        resizeEnabled: true,
        resizeWidth: val,
        resizeHeight: nextH,
      },
    };
  }

  function handleResizeHeightInput(raw: number): void {
    pushUndoSnapshot();
    const val = Math.min(8192, Math.max(1, Math.round(raw || 1)));
    const ratio = outputDims.cropW / Math.max(1, outputDims.cropH);
    const nextW = editState.transform.lockAspect
      ? Math.min(8192, Math.max(1, Math.round(val * ratio)))
      : editState.transform.resizeWidth;
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        resizeEnabled: true,
        resizeWidth: nextW,
        resizeHeight: val,
      },
    };
  }

  function applyResizePreset(kind: '50%' | '75%' | '1080p' | '2k' | '4k'): void {
    pushUndoSnapshot();
    const cw = outputDims.cropW;
    const ch = outputDims.cropH;
    let targetW = cw;
    let targetH = ch;
    if (kind === '50%') {
      targetW = Math.max(1, Math.round(cw * 0.5));
      targetH = Math.max(1, Math.round(ch * 0.5));
    } else if (kind === '75%') {
      targetW = Math.max(1, Math.round(cw * 0.75));
      targetH = Math.max(1, Math.round(ch * 0.75));
    } else {
      const longTarget = kind === '1080p' ? 1920 : kind === '2k' ? 2560 : 3840;
      const scale = longTarget / Math.max(cw, ch);
      targetW = Math.max(1, Math.round(cw * scale));
      targetH = Math.max(1, Math.round(ch * scale));
    }
    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        resizeEnabled: true,
        resizeWidth: targetW,
        resizeHeight: targetH,
      },
    };
  }

  // ---------- Interactive Crop Box Pointer Handlers ----------

  function getLockedCropAspectRatio(): number | null {
    const p = editState.transform.aspectPreset;
    if (p === 'free') return null;
    if (p === 'original') return baseDims.width / Math.max(1, baseDims.height);
    const opt = CROP_ASPECT_OPTIONS.find((o) => o.id === p);
    return opt?.ratio ?? null;
  }

  function onCropPointerDown(kind: CropDragKind, e: PointerEvent): void {
    e.preventDefault();
    e.stopPropagation();
    pushUndoSnapshot();
    cropDragKind = kind;
    cropDragStartClient = { x: e.clientX, y: e.clientY };
    cropDragStartRect = { ...editState.transform.crop };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onCropPointerMove(e: PointerEvent): void {
    if (!cropDragKind || displayCssW <= 0 || displayCssH <= 0) return;
    const dx = (e.clientX - cropDragStartClient.x) / displayCssW;
    const dy = (e.clientY - cropDragStartClient.y) / displayCssH;
    const s = cropDragStartRect;
    const minSpan = 0.04;
    let next: NormalizedCropRect = { ...s };

    if (cropDragKind === 'move') {
      next.x = Math.min(1 - s.w, Math.max(0, s.x + dx));
      next.y = Math.min(1 - s.h, Math.max(0, s.y + dy));
    } else {
      let left = s.x;
      let top = s.y;
      let right = s.x + s.w;
      let bottom = s.y + s.h;

      if (cropDragKind.includes('w')) left = Math.max(0, Math.min(right - minSpan, s.x + dx));
      if (cropDragKind.includes('e')) right = Math.min(1, Math.max(left + minSpan, s.x + s.w + dx));
      if (cropDragKind.includes('n')) top = Math.max(0, Math.min(bottom - minSpan, s.y + dy));
      if (cropDragKind.includes('s')) bottom = Math.min(1, Math.max(top + minSpan, s.y + s.h + dy));

      const lockedRatio = getLockedCropAspectRatio();
      if (lockedRatio && baseDims.width > 0 && baseDims.height > 0) {
        const imgAspect = baseDims.width / baseDims.height;
        const normRatio = lockedRatio / imgAspect;
        let w = right - left;
        let h = bottom - top;
        if (cropDragKind === 'n' || cropDragKind === 's') {
          w = h * normRatio;
          if (left + w > 1) {
            w = 1 - left;
            h = w / normRatio;
          }
          right = left + w;
          bottom = cropDragKind === 'n' ? bottom : top + h;
          top = cropDragKind === 'n' ? bottom - h : top;
        } else {
          h = w / normRatio;
          if (cropDragKind.includes('n')) {
            if (bottom - h < 0) {
              h = bottom;
              w = h * normRatio;
            }
            top = bottom - h;
            if (cropDragKind.includes('w')) left = right - w;
            else right = left + w;
          } else {
            if (top + h > 1) {
              h = 1 - top;
              w = h * normRatio;
            }
            bottom = top + h;
            if (cropDragKind.includes('w')) left = right - w;
            else right = left + w;
          }
        }
      }

      next = clampCropRect({
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
      });
    }

    editState = {
      ...editState,
      transform: {
        ...editState.transform,
        crop: next,
      },
    };
  }

  function onCropPointerUp(): void {
    cropDragKind = null;
    schedulePreviewRender(false);
  }

  // ---------- Interactive Canvas Annotation Handlers ----------

  function clientToPhotoCoords(clientX: number, clientY: number): { x: number; y: number } | null {
    if (!previewCanvasEl) return null;
    const rect = previewCanvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const canvasX = ((clientX - rect.left) / rect.width) * lastRenderMetrics.outputWidth;
    const canvasY = ((clientY - rect.top) / rect.height) * lastRenderMetrics.outputHeight;
    const relX = (canvasX - lastRenderMetrics.photoX) / Math.max(1, lastRenderMetrics.photoW);
    const relY = (canvasY - lastRenderMetrics.photoY) / Math.max(1, lastRenderMetrics.photoH);
    return {
      x: Math.max(0, Math.min(outputDims.width, relX * outputDims.width)),
      y: Math.max(0, Math.min(outputDims.height, relY * outputDims.height)),
    };
  }

  function onCanvasPointerDown(e: PointerEvent): void {
    if (e.button !== 0 || activeTab !== 'annotate' || showOriginal || !sourceImage) return;
    if (textDraftOpen) {
      commitTextDraft();
    }
    const pt = clientToPhotoCoords(e.clientX, e.clientY);
    if (!pt) return;

    const hitTol = Math.max(10, Math.round(12 / Math.max(0.2, effectiveZoom)));

    if (activeAnnotTool === 'select') {
      const hit = hitTestAnnotation(editState.annotations, pt.x, pt.y, selectedAnnotId, hitTol);
      if (!hit) {
        selectedAnnotId = null;
        return;
      }
      selectedAnnotId = hit.itemId;
      dragAnnotLastPt = pt;
      dragAnnotMutated = false;
      if (hit.handle) {
        dragAnnotMode = 'resize';
        dragAnnotHandle = hit.handle;
      } else {
        dragAnnotMode = 'move';
        dragAnnotHandle = null;
      }
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      return;
    }

    if (activeAnnotTool === 'stepNumber') {
      pushUndoSnapshot();
      const stepNum = getNextStepNumber(editState.annotations);
      const item: AnnotationItem = {
        id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        tool: 'stepNumber',
        color: annotColor,
        strokeWidth: annotStrokeWidth,
        startX: pt.x,
        startY: pt.y,
        endX: pt.x,
        endY: pt.y,
        points: [],
        stepNumber: stepNum,
      };
      editState = { ...editState, annotations: [...editState.annotations, item] };
      selectedAnnotId = item.id;
      return;
    }

    if (activeAnnotTool === 'text') {
      const stageRect = stageEl?.getBoundingClientRect();
      textDraftPhotoX = pt.x;
      textDraftPhotoY = pt.y;
      textDraftScreenX = stageRect
        ? Math.max(16, Math.min(stageRect.width - 260, e.clientX - stageRect.left))
        : 60;
      textDraftScreenY = stageRect
        ? Math.max(16, Math.min(stageRect.height - 110, e.clientY - stageRect.top))
        : 60;
      textDraftValue = '';
      textDraftOpen = true;
      void tick().then(() => textInputEl?.focus());
      return;
    }

    // Begin drag creation for shape / brush / redaction tools
    selectedAnnotId = null;
    dragAnnotMode = 'draw';
    drawingAnnot = {
      id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      tool: activeAnnotTool,
      color: annotColor,
      strokeWidth: annotStrokeWidth,
      startX: pt.x,
      startY: pt.y,
      endX: pt.x,
      endY: pt.y,
      points: activeAnnotTool === 'pen' || activeAnnotTool === 'highlight' ? [pt] : [],
      filled: annotFilled,
      mosaicBlockSize: annotMosaicBlock,
      blurRadius: annotBlurRadius,
    };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onCanvasPointerMove(e: PointerEvent): void {
    if (!dragAnnotMode) return;
    const pt = clientToPhotoCoords(e.clientX, e.clientY);
    if (!pt) return;

    if (dragAnnotMode === 'draw' && drawingAnnot) {
      if (drawingAnnot.tool === 'pen' || drawingAnnot.tool === 'highlight') {
        drawingAnnot = {
          ...drawingAnnot,
          endX: pt.x,
          endY: pt.y,
          points: [...drawingAnnot.points, pt],
        };
      } else {
        const constrained = constrainPointWithShift(
          drawingAnnot.tool,
          { x: drawingAnnot.startX, y: drawingAnnot.startY },
          pt,
          e.shiftKey
        );
        drawingAnnot = {
          ...drawingAnnot,
          endX: constrained.x,
          endY: constrained.y,
        };
      }
      return;
    }

    if ((dragAnnotMode === 'move' || dragAnnotMode === 'resize') && selectedAnnotId) {
      if (!dragAnnotMutated) {
        pushUndoSnapshot();
        dragAnnotMutated = true;
      }
      const dx = pt.x - dragAnnotLastPt.x;
      const dy = pt.y - dragAnnotLastPt.y;
      dragAnnotLastPt = pt;
      editState = {
        ...editState,
        annotations: editState.annotations.map((it) => {
          if (it.id !== selectedAnnotId) return it;
          if (dragAnnotMode === 'resize' && dragAnnotHandle) {
            return resizeAnnotationHandle(it, dragAnnotHandle, pt.x, pt.y);
          }
          return moveAnnotation(it, dx, dy);
        }),
      };
    }
  }

  function onCanvasPointerUp(): void {
    if (dragAnnotMode === 'draw' && drawingAnnot) {
      const dist = Math.hypot(
        drawingAnnot.endX - drawingAnnot.startX,
        drawingAnnot.endY - drawingAnnot.startY
      );
      const isValid =
        drawingAnnot.tool === 'pen' || drawingAnnot.tool === 'highlight'
          ? drawingAnnot.points.length >= 2
          : dist >= 4;
      if (isValid) {
        pushUndoSnapshot();
        editState = {
          ...editState,
          annotations: [...editState.annotations, drawingAnnot],
        };
        selectedAnnotId = drawingAnnot.id;
      }
      drawingAnnot = null;
    }
    dragAnnotMode = null;
    dragAnnotHandle = null;
    dragAnnotMutated = false;
  }

  function commitTextDraft(): void {
    const content = textDraftValue.trim();
    textDraftOpen = false;
    textDraftValue = '';
    if (!content) return;
    pushUndoSnapshot();
    const item: AnnotationItem = {
      id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      tool: 'text',
      color: annotColor,
      strokeWidth: annotStrokeWidth,
      startX: textDraftPhotoX,
      startY: textDraftPhotoY,
      endX: textDraftPhotoX,
      endY: textDraftPhotoY,
      points: [],
      text: content,
      fontSize: computeTextFontSize(annotStrokeWidth),
      backgroundColor: annotTextBg,
    };
    editState = { ...editState, annotations: [...editState.annotations, item] };
    selectedAnnotId = item.id;
  }

  function deleteSelectedAnnotation(): void {
    if (!selectedAnnotId) return;
    pushUndoSnapshot();
    editState = {
      ...editState,
      annotations: editState.annotations.filter((a) => a.id !== selectedAnnotId),
    };
    selectedAnnotId = null;
  }

  function clearAllAnnotations(): void {
    if (editState.annotations.length === 0) return;
    pushUndoSnapshot();
    editState = { ...editState, annotations: [] };
    selectedAnnotId = null;
    flashToast('已清空全部标注');
  }

  // ---------- Full-Resolution Offscreen Export & Vision Helpers ----------

  function renderFullResRgba(includeFrameAndWatermark = true): {
    rgba: Uint8Array;
    width: number;
    height: number;
  } {
    if (!sourceImage || srcWidth <= 0 || srcHeight <= 0) {
      throw new Error('当前没有可导出的照片');
    }
    const offscreen = document.createElement('canvas');
    const stateToRender: PhotoEditState = includeFrameAndWatermark
      ? editState
      : {
          ...editState,
          frame: {
            ...editState.frame,
            enabled: false,
            watermark: { ...editState.frame.watermark, enabled: false },
          },
        };
    const metrics = renderPhotoToCanvas(
      offscreen,
      sourceImage,
      srcWidth,
      srcHeight,
      stateToRender,
      {
        showOriginal: false,
        skipCrop: false,
        selectedAnnotationId: null,
        showSelectionChrome: false,
        isolatedExport: true,
      }
    );
    const ctx = offscreen.getContext('2d', { willReadFrequently: true });
    if (!ctx) {
      offscreen.width = 0;
      offscreen.height = 0;
      throw new Error('无法初始化离屏渲染上下文');
    }
    const imgData = ctx.getImageData(0, 0, metrics.outputWidth, metrics.outputHeight);
    offscreen.width = 0;
    offscreen.height = 0;
    return {
      rgba: new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength),
      width: metrics.outputWidth,
      height: metrics.outputHeight,
    };
  }

  function baseStemFromSession(): string {
    const raw = session?.fileName || 'PinShot_Photo';
    const dot = raw.lastIndexOf('.');
    const stem = dot > 0 ? raw.slice(0, dot) : raw;
    return `${stem}_edited`;
  }

  async function handleSaveAs(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    const spec = selectedExportSpec;
    const picked = await pickSaveFilePath(
      `${baseStemFromSession()}.${spec.ext}`,
      `${spec.label} 文件`,
      [spec.ext]
    );
    if (!picked) return;
    busyLabel = '正在导出保存…';
    try {
      const rendered = renderFullResRgba(true);
      const saved = await saveEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
        format: exportFormat,
        quality: exportQuality,
        targetPath: picked,
        overwriteOriginal: false,
        sourcePath: session?.sourcePath ?? null,
        title: session?.fileName ?? 'Photo',
        saveToHistory,
      });
      dirty = false;
      flashToast(`已保存至 ${saved}`);
    } catch (err) {
      flashToast(`导出失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleQuickSaveToDefault(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在保存到图片目录…';
    try {
      const rendered = renderFullResRgba(true);
      const saved = await saveEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
        format: exportFormat,
        quality: exportQuality,
        targetPath: null,
        overwriteOriginal: false,
        sourcePath: session?.sourcePath ?? null,
        title: session?.fileName ?? 'Photo',
        saveToHistory,
      });
      dirty = false;
      flashToast(`已保存到默认目录：${saved}`);
    } catch (err) {
      flashToast(`保存失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleOverwriteOriginal(): Promise<void> {
    if (!sourceImage || !session?.canOverwriteOriginal || !session.sourcePath || busyLabel) return;
    if (!overwriteArmed) {
      overwriteArmed = true;
      if (overwriteArmTimer) clearTimeout(overwriteArmTimer);
      overwriteArmTimer = setTimeout(() => {
        overwriteArmed = false;
      }, 4500);
      flashToast('再次点击「确认覆盖原图」将直接更新源文件');
      return;
    }
    overwriteArmed = false;
    busyLabel = '正在安全写入原图…';
    try {
      const rendered = renderFullResRgba(true);
      const saved = await saveEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
        format: inferDefaultExportFormat(session),
        quality: exportQuality,
        targetPath: null,
        overwriteOriginal: true,
        sourcePath: session.sourcePath,
        title: session.fileName,
        saveToHistory,
      });
      dirty = false;
      flashToast(`已安全更新原文件：${saved}`);
    } catch (err) {
      flashToast(`覆盖保存失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleCopyPhoto(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在复制到剪贴板…';
    try {
      const rendered = renderFullResRgba(true);
      await copyEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
      });
      flashToast(`已复制 ${rendered.width}×${rendered.height} 高清图片到剪贴板`);
    } catch (err) {
      flashToast(`复制失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handlePinPhoto(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在创建置顶贴图…';
    try {
      const rendered = renderFullResRgba(true);
      await pinEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
      });
      flashToast('已将编辑结果置顶贴图到桌面');
    } catch (err) {
      flashToast(`置顶贴图失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleUploadPhoto(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在上传云盘 / 图床…';
    try {
      const rendered = renderFullResRgba(true);
      const res = await uploadEditedPhotoBinary({
        rgbaBytes: rendered.rgba,
        width: rendered.width,
        height: rendered.height,
        title: session?.fileName ?? 'Photo',
      });
      flashToast(`已上传并复制外链：${res.url}`);
    } catch (err) {
      flashToast(`上传失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleRunOcr(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在离线识字…';
    try {
      const rendered = renderFullResRgba(false);
      await runOcrOnBinary(rendered.rgba, 'rgba', rendered.width, rendered.height);
      flashToast('离线 OCR 识字完成，已打开结果窗口');
    } catch (err) {
      flashToast(`离线识字失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleScanQr(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在离线扫码…';
    try {
      const rendered = renderFullResRgba(false);
      const qr = await scanQrOnBinary(rendered.rgba, 'rgba', rendered.width, rendered.height);
      const firstQr = qr.items?.[0]?.rawValue?.trim();
      if (firstQr) {
        await copyTextToClipboard(firstQr);
        flashToast(`已识别二维码并复制：${firstQr.slice(0, 64)}`);
      } else {
        flashToast('当前照片中未检测到二维码');
      }
    } catch (err) {
      flashToast(`离线扫码失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleSmartAutoRedact(): Promise<void> {
    if (!sourceImage || busyLabel) return;
    busyLabel = '正在智能检测敏感信息…';
    try {
      const rendered = renderFullResRgba(false);
      const matches = await runSmartAutoRedactBinary(
        rendered.rgba,
        'rgba',
        rendered.width,
        rendered.height
      );
      if (!matches || matches.length === 0) {
        flashToast('未检测到手机号、身份证、邮箱或密钥等敏感字段');
        return;
      }
      pushUndoSnapshot();
      const added: AnnotationItem[] = matches.map((m, idx) => ({
        id: `redact_${Date.now()}_${idx}`,
        tool: 'mosaic',
        color: '#EF4444',
        strokeWidth: 4,
        startX: m.rect.x,
        startY: m.rect.y,
        endX: m.rect.x + m.rect.width,
        endY: m.rect.y + m.rect.height,
        points: [],
        mosaicBlockSize: annotMosaicBlock,
      }));
      editState = {
        ...editState,
        annotations: [...editState.annotations, ...added],
      };
      activeTab = 'annotate';
      flashToast(`已自动打码 ${added.length} 处敏感信息（可随时撤销或微调）`);
    } catch (err) {
      flashToast(`智能打码失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleOpenSplitCompare(): Promise<void> {
    if (!session) return;
    try {
      await openSplitCompare({
        leftSourceKind: session.sourcePath ? 'file' : 'frame',
        leftSourceId: session.sourcePath ?? session.frameId,
        mode: 'curtain',
      });
    } catch (err) {
      flashToast(`打开分屏对比失败：${errMsg(err)}`);
    }
  }

  async function handleOpenOverlayAnnotator(): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      await openLocalImageForAnnotation(session.sourcePath);
    } catch (err) {
      flashToast(`打开截图标注画布失败：${errMsg(err)}`);
    }
  }

  // ---------- Zoom & Keyboard Shortcuts ----------

  function stepZoom(factor: number): void {
    const base = effectiveZoom;
    fitMode = false;
    manualZoom = Math.min(4.0, Math.max(0.1, Number((base * factor).toFixed(2))));
  }

  function onStageWheel(e: WheelEvent): void {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    stepZoom(e.deltaY < 0 ? 1.14 : 0.88);
  }

  function onWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      if (textDraftOpen) {
        e.preventDefault();
        textDraftOpen = false;
        return;
      }
      if (selectedAnnotId) {
        e.preventDefault();
        selectedAnnotId = null;
        return;
      }
      if (showOriginal) {
        e.preventDefault();
        showOriginal = false;
        return;
      }
    }
    const tag = (e.target as HTMLElement | null)?.tagName;
    const isInput = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
    if (isInput) return;

    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) handleRedo();
      else handleUndo();
      return;
    }
    if (mod && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      handleRedo();
      return;
    }
    if (mod && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void handleSaveAs();
      return;
    }
    if (mod && e.key.toLowerCase() === 'c') {
      e.preventDefault();
      void handleCopyPhoto();
      return;
    }
    if (mod && e.key.toLowerCase() === 'o') {
      e.preventDefault();
      void handlePickPhoto();
      return;
    }
    if (e.key === '\\') {
      e.preventDefault();
      showOriginal = !showOriginal;
      return;
    }
    if ((e.key === 'Delete' || e.key === 'Backspace') && activeTab === 'annotate' && selectedAnnotId) {
      e.preventDefault();
      deleteSelectedAnnotation();
      return;
    }
    if (e.key === 'ArrowLeft' && canStepPrev) {
      e.preventDefault();
      void handleStepSibling(-1);
      return;
    }
    if (e.key === 'ArrowRight' && canStepNext) {
      e.preventDefault();
      void handleStepSibling(1);
      return;
    }
    if (e.key === '0' && mod) {
      e.preventDefault();
      fitMode = true;
      return;
    }
    if (e.key === '1' && mod) {
      e.preventDefault();
      fitMode = false;
      manualZoom = 1.0;
    }
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    let ro: ResizeObserver | null = null;

    if (stageEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          stageWidth = Math.max(240, Math.round(entry.contentRect.width));
          stageHeight = Math.max(200, Math.round(entry.contentRect.height));
        }
      });
      ro.observe(stageEl);
    }

    void (async () => {
      const initial = await getActivePhotoEditorSession().catch(() => null);
      if (!disposed && initial) {
        await hydrateSession(initial);
      }
      const unUpdate = await subscribeEvent<PhotoEditorSession>('photo-editor-updated', (next) => {
        if (!disposed && next) {
          void hydrateSession(next);
        }
      });
      if (disposed) unUpdate();
      else unlisteners.push(unUpdate);

      if (isTauriRuntime() && !disposed) {
        try {
          const unDrop = await getCurrentWindow().onDragDropEvent((event) => {
            if (disposed) return;
            if (event.payload.type === 'enter' || event.payload.type === 'over') {
              dropActive = true;
            } else if (event.payload.type === 'leave') {
              dropActive = false;
            } else if (event.payload.type === 'drop') {
              dropActive = false;
              const paths = event.payload.paths;
              if (paths && paths.length > 0) {
                void handleOpenPath(paths[0]);
              }
            }
          });
          if (disposed) unDrop();
          else unlisteners.push(unDrop);
        } catch {
          // Non-fatal outside Tauri runtime
        }
      }
    })();

    return () => {
      disposed = true;
      hydrateSeq += 1;
      if (renderRafId !== null) {
        cancelAnimationFrame(renderRafId);
        renderRafId = null;
      }
      if (refinePreviewTimer) {
        clearTimeout(refinePreviewTimer);
        refinePreviewTimer = null;
      }
      disposePhotoWorkCanvas();
      if (ro) ro.disconnect();
      for (const fn of unlisteners) fn();
    };
  });

  onDestroy(() => {
    if (renderRafId !== null) cancelAnimationFrame(renderRafId);
    if (toastTimer) clearTimeout(toastTimer);
    if (overwriteArmTimer) clearTimeout(overwriteArmTimer);
  });
</script>

<svelte:window onkeydown={onWindowKeyDown} />

<div class="pe-shell">
  <!-- Top Studio Toolbar -->
  <header class="pe-topbar">
    <div class="pe-top-left">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="打开本地任意常见格式照片"
        onclick={handlePickPhoto}
      >
        <Icon name="folder" size={14} />
        打开照片
      </button>

      {#if siblingCount > 1}
        <div class="pe-nav-pair">
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={!canStepPrev || loadingPhoto}
            aria-label="上一张照片"
            onclick={() => handleStepSibling(-1)}
          >
            ←
          </button>
          <span class="pe-nav-counter mono">{siblingIndex + 1} / {siblingCount}</span>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={!canStepNext || loadingPhoto}
            aria-label="下一张照片"
            onclick={() => handleStepSibling(1)}
          >
            →
          </button>
        </div>
      {/if}

      {#if session}
        <div class="pe-file-meta">
          <strong class="pe-file-name" title={session.sourcePath ?? session.fileName}>
            {session.fileName}
          </strong>
          <span class="pe-pill mono">{session.formatLabel}</span>
          <span class="pe-pill mono">{outputDims.width}×{outputDims.height}</span>
          {#if session.fileSizeBytes > 0}
            <span class="pe-pill mono">{formatFileSize(session.fileSizeBytes)}</span>
          {/if}
          {#if session.exifOrientation > 1}
            <span class="pe-pill pe-pill-ok mono" title="已根据 EXIF 方向信息自动摆正">EXIF 已矫正</span>
          {/if}
          {#if dirty}
            <span class="pe-pill pe-pill-dirty">未保存修改</span>
          {/if}
        </div>
      {/if}
    </div>

    <div class="pe-top-center">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!sourceImage}
        aria-label="缩小画布视图"
        onclick={() => stepZoom(0.85)}
      >
        −
      </button>
      <button
        type="button"
        class="btn btn-sm"
        class:btn-soft={fitMode}
        class:btn-secondary={!fitMode}
        disabled={!sourceImage}
        aria-label="自适应窗口缩放或切换到 100%"
        onclick={() => {
          if (fitMode) {
            fitMode = false;
            manualZoom = 1.0;
          } else {
            fitMode = true;
          }
        }}
      >
        <span class="mono">{Math.round(effectiveZoom * 100)}%</span>
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!sourceImage}
        aria-label="放大画布视图"
        onclick={() => stepZoom(1.18)}
      >
        +
      </button>

      <span class="pe-sep"></span>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!canUndo}
        title="撤销 (Ctrl+Z)"
        aria-label="撤销上一步照片编辑"
        onclick={handleUndo}
      >
        撤销
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!canRedo}
        title="重做 (Ctrl+Shift+Z)"
        aria-label="重做照片编辑"
        onclick={handleRedo}
      >
        重做
      </button>
      <button
        type="button"
        class="btn btn-sm"
        class:btn-primary={showOriginal}
        class:btn-secondary={!showOriginal}
        disabled={!sourceImage}
        title="对比原图与当前效果 (快捷键 \)"
        aria-label="切换原图对比预览"
        onclick={() => (showOriginal = !showOriginal)}
      >
        <Icon name="compare" size={13} />
        原图对比
      </button>
    </div>

    <div class="pe-top-right">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!sourceImage || Boolean(busyLabel)}
        title="复制编辑后图片到剪贴板 (Ctrl+C)"
        aria-label="复制当前照片到剪贴板"
        onclick={handleCopyPhoto}
      >
        <Icon name="copy" size={13} />
        复制
      </button>
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!sourceImage || Boolean(busyLabel)}
        aria-label="将当前照片置顶贴图到桌面"
        onclick={handlePinPhoto}
      >
        <Icon name="pin" size={13} />
        贴图
      </button>
      <button
        type="button"
        class="btn btn-sm btn-primary"
        disabled={!sourceImage || Boolean(busyLabel)}
        title="另存为新文件 (Ctrl+S)"
        aria-label="保存或导出当前编辑后的照片"
        onclick={handleSaveAs}
      >
        <Icon name="save" size={13} />
        导出保存
      </button>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭照片编辑工作台"
        onclick={() => void closePhotoEditor()}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  </header>

  <!-- Main Workspace Body -->
  <div class="pe-body">
    <!-- Left Compact Mode Rail -->
    <nav class="pe-rail" aria-label="照片编辑模块切换">
      {#each MODE_TABS as tab (tab.id)}
        <button
          type="button"
          class="pe-rail-btn"
          class:active={activeTab === tab.id}
          aria-label={`切换到${tab.label}面板`}
          onclick={() => {
            activeTab = tab.id;
            if (tab.id !== 'annotate') textDraftOpen = false;
          }}
        >
          <Icon name={tab.icon} size={18} />
          <span>{tab.label}</span>
        </button>
      {/each}
    </nav>

    <!-- Center Interactive Canvas Stage -->
    <div
      class="pe-stage"
      class:drop-active={dropActive}
      bind:this={stageEl}
      onwheel={onStageWheel}
    >
      {#if loadingPhoto}
        <div class="pe-empty-card card">
          <Icon name="loader" size={26} />
          <strong>正在解码照片并自动校正方向…</strong>
          <span class="subtitle">支持 JPG / PNG / HEIC / WebP / AVIF / BMP / GIF / TIFF / RAW / PSD / SVG</span>
        </div>
      {:else if loadError}
        <div class="pe-empty-card card">
          <Icon name="alert-triangle" size={24} />
          <strong>{loadError}</strong>
          <button
            type="button"
            class="btn btn-primary"
            aria-label="重新选择照片文件"
            onclick={handlePickPhoto}
          >
            重新选择照片
          </button>
        </div>
      {:else if !sourceImage}
        <div class="pe-empty-card card">
          <Icon name="image" size={32} />
          <strong>全格式照片编辑工作台</strong>
          <p class="subtitle">
            拖入任意常见照片，或点击下方按钮打开：支持 JPG / PNG / HEIC / HEIF / WebP / AVIF / BMP / GIF / TIFF / ICO / SVG / PSD 及常见相机 RAW。
          </p>
          <button
            type="button"
            class="btn btn-primary"
            aria-label="选择本地照片进入照片编辑器"
            onclick={handlePickPhoto}
          >
            <Icon name="folder" size={14} />
            选择本地照片
          </button>
        </div>
      {:else}
        <div
          class="pe-canvas-wrap"
          style:width={`${displayCssW}px`}
          style:height={`${displayCssH}px`}
        >
          <canvas
            bind:this={previewCanvasEl}
            class="pe-canvas"
            class:annot-cursor={activeTab === 'annotate' && !showOriginal}
            width={1}
            height={1}
            style:width={`${displayCssW}px`}
            style:height={`${displayCssH}px`}
            aria-label="照片编辑实时预览画布"
            onpointerdown={onCanvasPointerDown}
            onpointermove={onCanvasPointerMove}
            onpointerup={onCanvasPointerUp}
            onpointercancel={onCanvasPointerUp}
          ></canvas>

          <!-- Interactive 8-Handle Crop Box Overlay (shown in Crop tab) -->
          {#if activeTab === 'crop' && !showOriginal}
            {@const c = editState.transform.crop}
            <div class="pe-crop-layer">
              <div class="pe-crop-scrim" style:top="0" style:left="0" style:right="0" style:height={`${c.y * 100}%`}></div>
              <div class="pe-crop-scrim" style:bottom="0" style:left="0" style:right="0" style:height={`${(1 - c.y - c.h) * 100}%`}></div>
              <div class="pe-crop-scrim" style:top={`${c.y * 100}%`} style:left="0" style:width={`${c.x * 100}%`} style:height={`${c.h * 100}%`}></div>
              <div class="pe-crop-scrim" style:top={`${c.y * 100}%`} style:right="0" style:width={`${(1 - c.x - c.w) * 100}%`} style:height={`${c.h * 100}%`}></div>

              <div
                class="pe-crop-box"
                role="presentation"
                style:left={`${c.x * 100}%`}
                style:top={`${c.y * 100}%`}
                style:width={`${c.w * 100}%`}
                style:height={`${c.h * 100}%`}
                onpointerdown={(e) => onCropPointerDown('move', e)}
                onpointermove={onCropPointerMove}
                onpointerup={onCropPointerUp}
                onpointercancel={onCropPointerUp}
              >
                <span class="pe-grid-line v1"></span>
                <span class="pe-grid-line v2"></span>
                <span class="pe-grid-line h1"></span>
                <span class="pe-grid-line h2"></span>
                <span class="pe-crop-dim mono">{outputDims.cropW} × {outputDims.cropH} px</span>

                {#each ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as h (h)}
                  <button
                    type="button"
                    class={`pe-crop-handle h-${h}`}
                    aria-label={`拖动调整裁剪框 ${h} 边角`}
                    onpointerdown={(e) => onCropPointerDown(h as CropDragKind, e)}
                    onpointermove={onCropPointerMove}
                    onpointerup={onCropPointerUp}
                    onpointercancel={onCropPointerUp}
                  ></button>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if showOriginal}
          <div class="pe-stage-badge">原图预览（按 \ 返回编辑效果）</div>
        {/if}

        <!-- Floating Inline Text Annotation Input -->
        {#if textDraftOpen}
          <div
            class="pe-text-popover card"
            style:left={`${textDraftScreenX}px`}
            style:top={`${textDraftScreenY}px`}
          >
            <textarea
              bind:this={textInputEl}
              bind:value={textDraftValue}
              rows="2"
              placeholder="输入标注文字（Ctrl+Enter 确认，Esc 取消）"
              aria-label="输入照片文字标注内容"
              onkeydown={(e) => {
                if (e.isComposing || e.keyCode === 229) return;
                if (e.key === 'Escape') {
                  textDraftOpen = false;
                  textDraftValue = '';
                } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey || !e.shiftKey)) {
                  e.preventDefault();
                  commitTextDraft();
                }
              }}
            ></textarea>
            <div class="pe-text-actions">
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="取消文字标注"
                onclick={() => {
                  textDraftOpen = false;
                  textDraftValue = '';
                }}
              >
                取消
              </button>
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label="确认添加文字标注"
                onclick={commitTextDraft}
              >
                确认添加
              </button>
            </div>
          </div>
        {/if}
      {/if}

      {#if dropActive}
        <div class="pe-drop-overlay">
          <strong>松开鼠标立即打开编辑该照片</strong>
        </div>
      {/if}

      {#if busyLabel}
        <div class="pe-busy-pill">
          <Icon name="loader" size={14} />
          <span>{busyLabel}</span>
        </div>
      {/if}

      {#if statusToast}
        <div class="pe-toast" role="status">{statusToast}</div>
      {/if}
    </div>

    <!-- Right Inspector Sidebar -->
    <aside class="pe-inspector" aria-label="照片编辑属性面板">
      {#if activeTab === 'adjust'}
        <div class="pe-panel">
          <div class="pe-panel-head">
            <h3>光影调色与滤镜</h3>
            <div class="pe-head-actions">
              <button
                type="button"
                class="btn btn-sm btn-soft"
                disabled={!sourceImage}
                aria-label="一键智能自动增强照片光影"
                onclick={handleAutoEnhance}
              >
                <Icon name="sparkles" size={12} />
                自动增强
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={!sourceImage}
                aria-label="重置全部光影参数与滤镜"
                onclick={handleResetAdjustments}
              >
                重置
              </button>
            </div>
          </div>

          <section class="pe-section">
            <div class="pe-sec-label">风格滤镜预设</div>
            <div class="pe-filter-grid">
              {#each PHOTO_FILTER_PRESETS as preset (preset.id)}
                <button
                  type="button"
                  class="pe-filter-chip"
                  class:active={editState.filterId === preset.id}
                  disabled={!sourceImage}
                  aria-label={`应用 ${preset.name} 滤镜`}
                  onclick={() => handleSelectFilter(preset.id)}
                >
                  <span class="pe-filter-swatch" style:background={preset.swatch}></span>
                  <span>{preset.name}</span>
                </button>
              {/each}
            </div>

            {#if editState.filterId !== 'none'}
              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>滤镜强度</span>
                  <span class="mono">{editState.filterStrength}%</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="100"
                  step="1"
                  bind:value={editState.filterStrength}
                  aria-label="调整滤镜混合强度"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>
            {/if}
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">精细光影参数（点击数值单项归零）</div>
            <div class="pe-sliders-list">
              {#each ADJUST_SLIDERS as sl (sl.key)}
                <div class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>{sl.label}</span>
                    <button
                      type="button"
                      class="pe-val-btn mono"
                      title="点击归零"
                      aria-label={`重置 ${sl.label} 数值`}
                      onclick={() => resetSingleAdjustment(sl.key)}
                    >
                      {editState.adjustments[sl.key] > 0 ? `+${editState.adjustments[sl.key]}` : editState.adjustments[sl.key]}{sl.unit ?? ''}
                    </button>
                  </div>
                  <input
                    type="range"
                    min={sl.min}
                    max={sl.max}
                    step={sl.step}
                    disabled={!sourceImage}
                    bind:value={editState.adjustments[sl.key]}
                    aria-label={`调整照片${sl.label}`}
                    onpointerdown={beginSliderGesture}
                    onpointerup={endSliderGesture}
                  />
                </div>
              {/each}
            </div>
          </section>
        </div>
      {:else if activeTab === 'crop'}
        <div class="pe-panel">
          <div class="pe-panel-head">
            <h3>裁剪、旋转与尺寸</h3>
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              disabled={!sourceImage}
              aria-label="重置全部裁剪旋转与尺寸设置"
              onclick={handleResetTransform}
            >
              重置变换
            </button>
          </div>

          <section class="pe-section">
            <div class="pe-sec-label">方向旋转与镜像</div>
            <div class="pe-btn-grid-2">
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={!sourceImage}
                aria-label="向左逆时针旋转 90 度"
                onclick={() => handleRotate90(-90)}
              >
                ↺ 左旋 90°
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                disabled={!sourceImage}
                aria-label="向右顺时针旋转 90 度"
                onclick={() => handleRotate90(90)}
              >
                ↻ 右旋 90°
              </button>
              <button
                type="button"
                class="btn btn-sm"
                class:btn-soft={editState.transform.flipH}
                class:btn-secondary={!editState.transform.flipH}
                disabled={!sourceImage}
                aria-label="水平镜像翻转照片"
                onclick={() => handleFlip('h')}
              >
                ⇄ 水平翻转
              </button>
              <button
                type="button"
                class="btn btn-sm"
                class:btn-soft={editState.transform.flipV}
                class:btn-secondary={!editState.transform.flipV}
                disabled={!sourceImage}
                aria-label="垂直镜像翻转照片"
                onclick={() => handleFlip('v')}
              >
                ⇅ 垂直翻转
              </button>
            </div>

            <div class="pe-slider-row">
              <div class="pe-slider-meta">
                <span>水平微调拉直</span>
                <button
                  type="button"
                  class="pe-val-btn mono"
                  aria-label="归零水平拉直角度"
                  onclick={() => {
                    pushUndoSnapshot();
                    editState = {
                      ...editState,
                      transform: { ...editState.transform, straightenDeg: 0 },
                    };
                  }}
                >
                  {editState.transform.straightenDeg.toFixed(1)}°
                </button>
              </div>
              <input
                type="range"
                min="-45"
                max="45"
                step="0.5"
                disabled={!sourceImage}
                bind:value={editState.transform.straightenDeg}
                aria-label="微调照片旋转水平角度"
                onpointerdown={beginSliderGesture}
                onpointerup={endSliderGesture}
                onpointercancel={endSliderGesture}
                onchange={endSliderGesture}
              />
            </div>
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">裁剪比例（在左侧画布拖动 8 个控制点）</div>
            <div class="pe-aspect-grid">
              {#each CROP_ASPECT_OPTIONS as opt (opt.id)}
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={editState.transform.aspectPreset === opt.id}
                  disabled={!sourceImage}
                  aria-label={`选择裁剪比例 ${opt.label}`}
                  onclick={() => handleApplyAspectPreset(opt.id)}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
            <div class="pe-dim-note mono">
              裁剪区域：{outputDims.cropW} × {outputDims.cropH} px
            </div>
          </section>

          <section class="pe-section">
            <label class="pe-check-row">
              <input
                type="checkbox"
                bind:checked={editState.transform.resizeEnabled}
                aria-label="启用自定义输出像素尺寸"
                onchange={() => {
                  pushUndoSnapshot();
                  if (editState.transform.resizeEnabled) {
                    editState = {
                      ...editState,
                      transform: {
                        ...editState.transform,
                        resizeWidth: outputDims.cropW,
                        resizeHeight: outputDims.cropH,
                      },
                    };
                  }
                }}
              />
              <span>自定义输出尺寸（缩放分辨率）</span>
            </label>

            {#if editState.transform.resizeEnabled}
              <div class="pe-resize-row">
                <label class="pe-num-field">
                  <span>宽度 px</span>
                  <input
                    type="number"
                    min="1"
                    max="8192"
                    value={editState.transform.resizeWidth}
                    aria-label="设置输出照片宽度像素"
                    oninput={(e) => handleResizeWidthInput(Number((e.currentTarget as HTMLInputElement).value))}
                  />
                </label>
                <button
                  type="button"
                  class="btn btn-sm"
                  class:btn-soft={editState.transform.lockAspect}
                  class:btn-secondary={!editState.transform.lockAspect}
                  title={editState.transform.lockAspect ? '已锁定宽高比' : '自由宽高比'}
                  aria-label="切换缩放宽高比锁定"
                  onclick={() =>
                    (editState = {
                      ...editState,
                      transform: {
                        ...editState.transform,
                        lockAspect: !editState.transform.lockAspect,
                      },
                    })}
                >
                  <Icon name={editState.transform.lockAspect ? 'lock' : 'unlock'} size={13} />
                </button>
                <label class="pe-num-field">
                  <span>高度 px</span>
                  <input
                    type="number"
                    min="1"
                    max="8192"
                    value={editState.transform.resizeHeight}
                    aria-label="设置输出照片高度像素"
                    oninput={(e) => handleResizeHeightInput(Number((e.currentTarget as HTMLInputElement).value))}
                  />
                </label>
              </div>
              <div class="pe-preset-row">
                {#each ['50%', '75%', '1080p', '2k', '4k'] as pk (pk)}
                  <button
                    type="button"
                    class="pe-chip-btn mono"
                    aria-label={`快速缩放至 ${pk}`}
                    onclick={() => applyResizePreset(pk as '50%' | '75%' | '1080p' | '2k' | '4k')}
                  >
                    {pk.toUpperCase()}
                  </button>
                {/each}
              </div>
            {/if}
          </section>
        </div>
      {:else if activeTab === 'annotate'}
        <div class="pe-panel">
          <div class="pe-panel-head">
            <h3>标注、打码与智能识字</h3>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              disabled={editState.annotations.length === 0}
              aria-label="清空当前照片全部标注"
              onclick={clearAllAnnotations}
            >
              清空 ({editState.annotations.length})
            </button>
          </div>

          <section class="pe-section">
            <div class="pe-sec-label">15 种高分标注与免费打码工具（按住 Shift 约束正圆/水平）</div>
            <div class="pe-tool-grid">
              {#each ANNOTATE_TOOLS as tool (tool.id)}
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={activeAnnotTool === tool.id}
                  title={tool.label}
                  aria-label={`选择标注工具：${tool.label}`}
                  onclick={() => (activeAnnotTool = tool.id)}
                >
                  {tool.short}
                </button>
              {/each}
            </div>
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">颜色与线宽</div>
            <div class="pe-color-row">
              {#each ANNOTATION_COLORS as col (col)}
                <button
                  type="button"
                  class="pe-color-dot"
                  class:active={annotColor === col}
                  style:background={col}
                  aria-label={`选择标注颜色 ${col}`}
                  onclick={() => (annotColor = col)}
                ></button>
              {/each}
            </div>
            <div class="pe-preset-row">
              {#each STROKE_WIDTH_PRESETS as sw (sw)}
                <button
                  type="button"
                  class="pe-chip-btn mono"
                  class:active={annotStrokeWidth === sw}
                  aria-label={`设置线宽 ${sw} 像素`}
                  onclick={() => (annotStrokeWidth = sw)}
                >
                  {sw}px
                </button>
              {/each}
              {#if activeAnnotTool === 'rect' || activeAnnotTool === 'ellipse'}
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={annotFilled}
                  aria-label="切换图形实心填充模式"
                  onclick={() => (annotFilled = !annotFilled)}
                >
                  {annotFilled ? '实心填充' : '描边'}
                </button>
              {/if}
            </div>

            {#if activeAnnotTool === 'text'}
              <div class="pe-sec-label" style:margin-top="8px">文字底色卡片</div>
              <div class="pe-preset-row">
                {#each TEXT_BG_PRESETS as bg (bg.id)}
                  <button
                    type="button"
                    class="pe-chip-btn"
                    class:active={annotTextBg === bg.value}
                    aria-label={`设置文字背景：${bg.label}`}
                    onclick={() => (annotTextBg = bg.value)}
                  >
                    {bg.label.replace(/（默认）/, '')}
                  </button>
                {/each}
              </div>
            {/if}

            {#if activeAnnotTool === 'mosaic'}
              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>马赛克像素块大小</span>
                  <span class="mono">{annotMosaicBlock}px</span>
                </div>
                <input
                  type="range"
                  min="4"
                  max="40"
                  step="2"
                  bind:value={annotMosaicBlock}
                  aria-label="调整马赛克像素块大小"
                />
              </label>
            {/if}

            {#if activeAnnotTool === 'blur'}
              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>模糊半径</span>
                  <span class="mono">{annotBlurRadius}px</span>
                </div>
                <input
                  type="range"
                  min="2"
                  max="28"
                  step="1"
                  bind:value={annotBlurRadius}
                  aria-label="调整高斯模糊打码半径"
                />
              </label>
            {/if}

            {#if selectedAnnotId}
              <button
                type="button"
                class="btn btn-sm btn-danger full"
                aria-label="删除当前选中的标注对象"
                onclick={deleteSelectedAnnotation}
              >
                <Icon name="trash" size={13} />
                删除选中标注 (Delete)
              </button>
            {/if}
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">离线视觉辅助</div>
            <div class="pe-stack-btns">
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="对当前照片执行离线 OCR 文字识别"
                onclick={handleRunOcr}
              >
                <Icon name="scan-text" size={14} />
                离线 OCR 提取文字 / 表格 / 翻译
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="离线扫描识别照片中的二维码"
                onclick={handleScanQr}
              >
                <Icon name="qr-code" size={14} />
                离线识别图中二维码
              </button>
              <button
                type="button"
                class="btn btn-sm btn-soft full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="自动检测并打码照片中的手机号、身份证、邮箱和密钥"
                onclick={handleSmartAutoRedact}
              >
                <Icon name="shield-check" size={14} />
                敏感隐私一键智能打码
              </button>
            </div>
          </section>
        </div>
      {:else if activeTab === 'frame'}
        <div class="pe-panel">
          <div class="pe-panel-head">
            <h3>美化画框与防伪水印</h3>
          </div>

          <section class="pe-section">
            <label class="pe-check-row">
              <input
                type="checkbox"
                bind:checked={editState.frame.enabled}
                aria-label="启用美化渐变背景与圆角阴影画框"
                onchange={() => pushUndoSnapshot()}
              />
              <span>启用渐变背景与圆角阴影套壳</span>
            </label>

            {#if editState.frame.enabled}
              <div class="pe-filter-grid">
                {#each PHOTO_FRAME_PRESETS as fp (fp.id)}
                  <button
                    type="button"
                    class="pe-filter-chip"
                    class:active={editState.frame.presetId === fp.id}
                    aria-label={`选择画框背景 ${fp.name}`}
                    onclick={() => {
                      pushUndoSnapshot();
                      editState = {
                        ...editState,
                        frame: { ...editState.frame, presetId: fp.id },
                      };
                    }}
                  >
                    <span
                      class="pe-filter-swatch"
                      style:background={`linear-gradient(${fp.angleDeg}deg, ${fp.start}, ${fp.end})`}
                    ></span>
                    <span>{fp.name}</span>
                  </button>
                {/each}
              </div>

              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>外留白边距</span>
                  <span class="mono">{editState.frame.paddingPx}px</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="160"
                  step="4"
                  bind:value={editState.frame.paddingPx}
                  aria-label="调整画框外留白边距"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>

              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>照片圆角</span>
                  <span class="mono">{editState.frame.borderRadiusPx}px</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="64"
                  step="2"
                  bind:value={editState.frame.borderRadiusPx}
                  aria-label="调整画框内照片圆角"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>

              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>弥散阴影强度</span>
                  <span class="mono">{editState.frame.shadowStrength}%</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="100"
                  step="5"
                  bind:value={editState.frame.shadowStrength}
                  aria-label="调整画框阴影强度"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>
            {/if}
          </section>

          <section class="pe-section">
            <label class="pe-check-row">
              <input
                type="checkbox"
                bind:checked={editState.frame.watermark.enabled}
                aria-label="启用文字防伪水印"
                onchange={() => pushUndoSnapshot()}
              />
              <span>启用防伪 / 版权文字水印</span>
            </label>

            {#if editState.frame.watermark.enabled}
              <label class="pe-field">
                <span>水印内容</span>
                <input
                  type="text"
                  bind:value={editState.frame.watermark.text}
                  placeholder="例如：仅供内部审阅 · 瞬贴 PinShot"
                  aria-label="输入水印显示文字"
                />
              </label>

              <label class="pe-field">
                <span>水印位置</span>
                <select
                  bind:value={editState.frame.watermark.position}
                  aria-label="选择水印排版位置"
                >
                  {#each WATERMARK_POSITIONS as wp (wp.id)}
                    <option value={wp.id}>{wp.label}</option>
                  {/each}
                </select>
              </label>

              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>透明度</span>
                  <span class="mono">{Math.round(editState.frame.watermark.opacity * 100)}%</span>
                </div>
                <input
                  type="range"
                  min="0.08"
                  max="0.9"
                  step="0.02"
                  bind:value={editState.frame.watermark.opacity}
                  aria-label="调整水印文字透明度"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>

              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>字号大小</span>
                  <span class="mono">{editState.frame.watermark.fontSizePx}px</span>
                </div>
                <input
                  type="range"
                  min="12"
                  max="64"
                  step="2"
                  bind:value={editState.frame.watermark.fontSizePx}
                  aria-label="调整水印文字字号"
                  onpointerdown={beginSliderGesture}
                  onpointerup={endSliderGesture}
                  onpointercancel={endSliderGesture}
                  onchange={endSliderGesture}
                />
              </label>
            {/if}
          </section>
        </div>
      {:else}
        <div class="pe-panel">
          <div class="pe-panel-head">
            <h3>保存、格式转换与分发</h3>
          </div>

          <section class="pe-section">
            <div class="pe-summary-box">
              <div class="pe-sum-row">
                <span>导出分辨率</span>
                <strong class="mono">{totalOutputW} × {totalOutputH} px</strong>
              </div>
              {#if session}
                <div class="pe-sum-row">
                  <span>源文件格式</span>
                  <strong class="mono">{session.formatLabel}</strong>
                </div>
              {/if}
              <div class="pe-sum-row">
                <span>已含标注数</span>
                <strong class="mono">{editState.annotations.length} 项</strong>
              </div>
            </div>
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">选择导出目标格式（支持格式互转）</div>
            <div class="pe-format-grid">
              {#each EXPORT_FORMATS as fmt (fmt.id)}
                <button
                  type="button"
                  class="pe-format-card"
                  class:active={exportFormat === fmt.id}
                  aria-label={`选择导出格式 ${fmt.label}`}
                  onclick={() => (exportFormat = fmt.id)}
                >
                  <strong class="mono">{fmt.label}</strong>
                  <span>{fmt.desc}</span>
                </button>
              {/each}
            </div>

            {#if selectedExportSpec.hasQuality}
              <label class="pe-slider-row">
                <div class="pe-slider-meta">
                  <span>压缩画质</span>
                  <span class="mono">{exportQuality}%</span>
                </div>
                <input
                  type="range"
                  min="50"
                  max="100"
                  step="1"
                  bind:value={exportQuality}
                  aria-label="调整导出图片压缩画质"
                />
              </label>
            {/if}

            <label class="pe-check-row">
              <input
                type="checkbox"
                bind:checked={saveToHistory}
                aria-label="保存后同步记录到 PinShot 历史记录"
              />
              <span>保存后同步加入历史记录（方便随时检索复用）</span>
            </label>
          </section>

          <section class="pe-section">
            <div class="pe-stack-btns">
              <button
                type="button"
                class="btn btn-primary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="选择保存路径另存为新照片文件"
                onclick={handleSaveAs}
              >
                <Icon name="save" size={14} />
                另存为 {selectedExportSpec.label}… (Ctrl+S)
              </button>

              <button
                type="button"
                class="btn btn-secondary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="直接保存到默认图片存储目录"
                onclick={handleQuickSaveToDefault}
              >
                <Icon name="download" size={14} />
                快捷保存到默认图片目录
              </button>

              {#if session?.canOverwriteOriginal && session.sourcePath}
                <button
                  type="button"
                  class="btn full"
                  class:btn-danger={overwriteArmed}
                  class:btn-secondary={!overwriteArmed}
                  disabled={!sourceImage || Boolean(busyLabel)}
                  aria-label={overwriteArmed ? '确认直接覆盖保存原始照片文件' : '直接覆盖更新原始照片文件'}
                  onclick={handleOverwriteOriginal}
                >
                  <Icon name="check" size={14} />
                  {overwriteArmed ? '确认覆盖原图文件（原子写入）' : '保存并覆盖原图'}
                </button>
              {/if}
            </div>
          </section>

          <section class="pe-section">
            <div class="pe-sec-label">跨模块快捷分发</div>
            <div class="pe-stack-btns">
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="复制高清结果到系统剪贴板"
                onclick={handleCopyPhoto}
              >
                <Icon name="copy" size={13} />
                复制高清图片到剪贴板 (Ctrl+C)
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="置顶贴图悬浮到桌面最前端"
                onclick={handlePinPhoto}
              >
                <Icon name="pin" size={13} />
                置顶贴图到桌面
              </button>
              <button
                type="button"
                class="btn btn-sm btn-soft full"
                disabled={!sourceImage || Boolean(busyLabel)}
                aria-label="上传编辑后照片到云盘或图床并复制外链"
                onclick={handleUploadPhoto}
              >
                <Icon name="cloud" size={13} />
                上传云盘 / NAS 图床并复制链接
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary full"
                disabled={!session}
                aria-label="在双图分屏对比窗口中打开当前照片"
                onclick={handleOpenSplitCompare}
              >
                <Icon name="compare" size={13} />
                打开双图分屏对比
              </button>
              {#if session?.sourcePath}
                <button
                  type="button"
                  class="btn btn-sm btn-ghost full"
                  aria-label="切换到极速截图标注画布打开原图"
                  onclick={handleOpenOverlayAnnotator}
                >
                  切换到极速截图标注画布
                </button>
              {/if}
            </div>
          </section>
        </div>
      {/if}
    </aside>
  </div>

  <!-- Bottom Folder Filmstrip (when opening a photo inside a folder with multiple photos) -->
  {#if session && session.siblings.length > 1}
    <footer class="pe-filmstrip" aria-label="同目录照片快速切换栏">
      <span class="pe-film-label mono">同目录 ({session.siblings.length})</span>
      <div class="pe-film-scroll">
        {#each session.siblings as sib, idx (sib.path)}
          <button
            type="button"
            class="pe-film-chip"
            class:active={idx === session.currentSiblingIndex}
            title={sib.fileName}
            aria-label={`切换到同目录照片 ${sib.fileName}`}
            onclick={() => handleOpenPath(sib.path)}
          >
            <span class="mono">{idx + 1}.</span>
            <span class="pe-film-name">{sib.fileName}</span>
          </button>
        {/each}
      </div>
    </footer>
  {/if}
</div>

<style>
  .pe-shell {
    display: flex;
    flex-direction: column;
    width: 100vw;
    height: 100vh;
    background: var(--bg-canvas);
    color: var(--text-primary);
    overflow: hidden;
  }

  .pe-topbar {
    min-height: 48px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 12px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
    overflow-x: auto;
    scrollbar-width: none;
  }

  .pe-topbar::-webkit-scrollbar {
    display: none;
  }

  .pe-top-left,
  .pe-top-center,
  .pe-top-right {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .pe-top-center,
  .pe-top-right {
    flex-shrink: 0;
  }

  .pe-top-left {
    flex: 1 1 auto;
    overflow: hidden;
  }

  .pe-nav-pair {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .pe-nav-counter {
    font-size: 11px;
    color: var(--text-muted);
    padding: 0 4px;
  }

  .pe-file-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
  }

  .pe-file-name {
    font-size: 12.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 240px;
  }

  .pe-pill {
    font-size: 10.5px;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .pe-pill-ok {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: color-mix(in srgb, var(--status-success) 30%, transparent);
  }

  .pe-pill-dirty {
    background: var(--status-warning-bg);
    color: var(--status-warning);
    border-color: color-mix(in srgb, var(--status-warning) 30%, transparent);
  }

  .pe-sep {
    width: 1px;
    height: 18px;
    background: var(--border-subtle);
    margin: 0 2px;
  }

  .pe-body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .pe-rail {
    width: 68px;
    flex-shrink: 0;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    padding: 10px 6px;
    gap: 6px;
  }

  .pe-rail-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 9px 4px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease, border-color 0.14s ease;
  }

  .pe-rail-btn:hover {
    background: var(--bg-card);
    color: var(--text-primary);
  }

  .pe-rail-btn.active {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: color-mix(in srgb, var(--brand-primary) 28%, transparent);
    font-weight: 600;
  }

  .pe-stage {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    position: relative;
    background: var(--bg-stage);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
    padding: 20px;
  }

  .pe-stage.drop-active {
    outline: 2px dashed var(--brand-primary);
    outline-offset: -8px;
  }

  .pe-canvas-wrap {
    position: relative;
    flex-shrink: 0;
    box-shadow: var(--shadow-lg);
    border-radius: 4px;
    background-image:
      linear-gradient(45deg, rgba(148, 163, 184, 0.22) 25%, transparent 25%),
      linear-gradient(-45deg, rgba(148, 163, 184, 0.22) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, rgba(148, 163, 184, 0.22) 75%),
      linear-gradient(-45deg, transparent 75%, rgba(148, 163, 184, 0.22) 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0;
  }

  .pe-canvas {
    display: block;
    border-radius: 4px;
    touch-action: none;
  }

  .pe-canvas.annot-cursor {
    cursor: crosshair;
  }

  /* Interactive Crop Box Overlay */
  .pe-crop-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .pe-crop-scrim {
    position: absolute;
    background: rgba(15, 23, 42, 0.56);
    pointer-events: none;
  }

  .pe-crop-box {
    position: absolute;
    border: 2px solid #ffffff;
    box-shadow: 0 0 0 1px rgba(15, 23, 42, 0.45);
    cursor: move;
    pointer-events: auto;
    touch-action: none;
  }

  .pe-grid-line {
    position: absolute;
    background: rgba(255, 255, 255, 0.35);
    pointer-events: none;
  }

  .pe-grid-line.v1 {
    left: 33.333%;
    top: 0;
    bottom: 0;
    width: 1px;
  }

  .pe-grid-line.v2 {
    left: 66.666%;
    top: 0;
    bottom: 0;
    width: 1px;
  }

  .pe-grid-line.h1 {
    top: 33.333%;
    left: 0;
    right: 0;
    height: 1px;
  }

  .pe-grid-line.h2 {
    top: 66.666%;
    left: 0;
    right: 0;
    height: 1px;
  }

  .pe-crop-dim {
    position: absolute;
    top: 8px;
    left: 8px;
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.84);
    color: #f8fafc;
    pointer-events: none;
  }

  .pe-crop-handle {
    position: absolute;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #ffffff;
    border: 2px solid var(--brand-primary);
    padding: 0;
    transform: translate(-50%, -50%);
    pointer-events: auto;
  }

  .pe-crop-handle.h-nw { left: 0; top: 0; cursor: nwse-resize; }
  .pe-crop-handle.h-n { left: 50%; top: 0; cursor: ns-resize; }
  .pe-crop-handle.h-ne { left: 100%; top: 0; cursor: nesw-resize; }
  .pe-crop-handle.h-e { left: 100%; top: 50%; cursor: ew-resize; }
  .pe-crop-handle.h-se { left: 100%; top: 100%; cursor: nwse-resize; }
  .pe-crop-handle.h-s { left: 50%; top: 100%; cursor: ns-resize; }
  .pe-crop-handle.h-sw { left: 0; top: 100%; cursor: nesw-resize; }
  .pe-crop-handle.h-w { left: 0; top: 50%; cursor: ew-resize; }

  .pe-text-popover {
    position: absolute;
    width: 248px;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 30;
    box-shadow: var(--shadow-lg);
  }

  .pe-text-popover textarea {
    width: 100%;
    resize: vertical;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: var(--font-sans);
    font-size: 13px;
  }

  .pe-text-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }

  .pe-empty-card {
    max-width: 440px;
    padding: 28px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .pe-stage-badge {
    position: absolute;
    top: 14px;
    left: 50%;
    transform: translateX(-50%);
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--bg-hud);
    color: var(--text-on-hud);
    font-size: 12px;
    font-weight: 600;
    pointer-events: none;
  }

  .pe-drop-overlay {
    position: absolute;
    inset: 12px;
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--brand-primary) 16%, var(--bg-card));
    border: 2px dashed var(--brand-primary);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 16px;
    color: var(--brand-text);
    pointer-events: none;
    z-index: 40;
  }

  .pe-busy-pill {
    position: absolute;
    top: 14px;
    right: 16px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--bg-hud);
    color: var(--text-on-hud);
    font-size: 12px;
    z-index: 35;
  }

  .pe-toast {
    position: absolute;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    padding: 7px 14px;
    border-radius: 999px;
    background: var(--bg-hud);
    color: var(--text-on-hud);
    font-size: 12px;
    box-shadow: var(--shadow-hud);
    z-index: 35;
    max-width: 85%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Right Inspector Sidebar */
  .pe-inspector {
    width: 304px;
    flex-shrink: 0;
    background: var(--bg-card);
    border-left: 1px solid var(--border-subtle);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }

  .pe-panel {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pe-panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pe-panel-head h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
  }

  .pe-head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .pe-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .pe-sec-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .pe-filter-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .pe-filter-chip {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px 4px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11px;
    cursor: pointer;
  }

  .pe-filter-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .pe-filter-swatch {
    width: 100%;
    height: 22px;
    border-radius: 5px;
    border: 1px solid rgba(15, 23, 42, 0.12);
  }

  .pe-sliders-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pe-slider-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pe-slider-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pe-val-btn {
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 11.5px;
    padding: 0 4px;
    border-radius: 4px;
    cursor: pointer;
  }

  .pe-val-btn:hover {
    background: var(--bg-surface-subtle);
    color: var(--brand-text);
  }

  .pe-slider-row input[type='range'] {
    width: 100%;
    accent-color: var(--brand-primary);
    margin: 0;
  }

  .pe-btn-grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .pe-aspect-grid,
  .pe-tool-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .pe-chip-btn {
    padding: 6px 6px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    cursor: pointer;
    text-align: center;
  }

  .pe-chip-btn:hover {
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .pe-chip-btn.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .pe-dim-note {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .pe-check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .pe-resize-row {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: end;
    gap: 6px;
  }

  .pe-num-field,
  .pe-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .pe-num-field input,
  .pe-field input,
  .pe-field select {
    width: 100%;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .pe-preset-row {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .pe-color-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pe-color-dot {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    cursor: pointer;
    padding: 0;
  }

  .pe-color-dot.active {
    box-shadow: 0 0 0 2px var(--bg-card), 0 0 0 4px var(--brand-primary);
  }

  .pe-stack-btns {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .pe-summary-box {
    padding: 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .pe-sum-row {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pe-format-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .pe-format-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    cursor: pointer;
    text-align: left;
  }

  .pe-format-card strong {
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .pe-format-card span {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .pe-format-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .pe-format-card.active strong {
    color: var(--brand-text);
  }

  .pe-filmstrip {
    height: 40px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    background: var(--bg-card);
    border-top: 1px solid var(--border-subtle);
  }

  .pe-film-label {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .pe-film-scroll {
    display: flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: thin;
  }

  .pe-film-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 9px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11.5px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .pe-film-chip.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
    font-weight: 600;
  }

  .pe-film-name {
    max-width: 150px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .full {
    width: 100%;
  }

  .subtitle {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.55;
  }
</style>
