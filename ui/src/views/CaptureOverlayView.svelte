<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    AnnotationHistory,
    STICKER_PRESETS,
    TEXT_BG_PRESETS,
    bringAnnotationToFront,
    clampTextEditorPosition,
    computeExportCropMapping,
    computeOverlayCanvasMetrics,
    computeTextFontSize,
    constrainPointWithShift,
    duplicateAnnotation,
    exportAnnotatedSelectionRgba,
    getAnnotationBounds,
    getNextStepNumber,
    hitTestAnnotation,
    isLightHexColor,
    moveAnnotation,
    normalizeTextBackgroundColor,
    renderAnnotationsToContext,
    renderWatermarkToContext,
    resizeAnnotationHandle,
    sendAnnotationToBack,
    type AnnotationItem,
    type AnnotationToolId,
    type HandleKind,
  } from '../lib/annotationEngine';
  import {
    cancelCapture,
    completeCaptureActionBinary,
    completeCaptureRegionAction,
    completeColorPick,
    copyTextToClipboard,
    focusOverlayWindow,
    frameUrl,
    getActiveCaptureSession,
    getAppSettings,
    getEntitlementStatus,
    isTauriRuntime,
    listDisplays,
    listHistory,
    loadHistoryFrameIntoOverlay,
    openExternalUrl,
    openPaywall,
    openStandaloneAnnotator,
    resolveSaveTargetPath,
    runSmartAutoRedactBinary,
    runSmartAutoRedactRegion,
    saveAppSettings,
    scanQrOnBinary,
    scanQrOnRegion,
    startGifRecording,
    startScreenRecording,
    startScrollCapture,
    subscribeEvent,
    switchCaptureDisplay,
    uploadCaptureBinary,
    uploadCaptureRegion,
  } from '../lib/api';
  import { formatColorValue, formatRgbSample } from '../lib/colorUtils';
  import { playShutterClick } from '../lib/shutterSound';
  import { isEditableEventTarget, resolveToolStyle, updateToolStyleMap } from '../lib/studioHelpers';
  import { applyAspectRatioToRect, aspectRatioPresetToNumber } from '../lib/toolbarLayout';
  import {
    CAPTURE_SIZE_PRESETS,
    createDefaultAppSettings,
    createDefaultBeautifyConfig,
    createDefaultEntitlementStatus,
    previewFilenameTemplate,
    type AppSettings,
    type AspectRatioPreset,
    type BeautifyConfig,
    type CaptureHistoryItem,
    type CaptureMode,
    type CaptureSessionData,
    type ColorCopyFormat,
    type DisplayTargetInfo,
    type EntitlementStatus,
    type LastCaptureRegion,
    type ProFeatureKey,
    type QrScanResultData,
    type RectArea,
    type WatermarkConfig,
  } from '../lib/types';
  import {
    captureIsolatedWindow,
    capturePreviousRegion,
    getPreviousCaptureRegion,
    saveAnnotationProjectSidecar,
    setActiveCaptureMode,
    startTimedCapture,
    type SelfTimerDelaySecs,
  } from '../lib/apiCaptureUltimate';

  import FloatingToolbar from '../components/FloatingToolbar.svelte';
  import MagnifierLoupe from '../components/MagnifierLoupe.svelte';
  import BeautifyPanel from '../components/BeautifyPanel.svelte';

  type ResizeEdge = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w' | 'move';

  let session = $state<CaptureSessionData | null>(null);
  let settings = $state<AppSettings>(createDefaultAppSettings());
  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let beautifyConfig = $state<BeautifyConfig>(createDefaultBeautifyConfig());

  let viewportW = $state(typeof window !== 'undefined' ? window.innerWidth : 1920);
  let viewportH = $state(typeof window !== 'undefined' ? window.innerHeight : 1080);
  let dpr = $state(typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1);

  let baseCanvas = $state<HTMLCanvasElement | null>(null);
  let overlayCanvas = $state<HTMLCanvasElement | null>(null);
  let frameLoaded = $state(false);
  let imageStageRect = $state<RectArea>({
    x: 0,
    y: 0,
    width: typeof window !== 'undefined' ? window.innerWidth : 1920,
    height: typeof window !== 'undefined' ? window.innerHeight : 1080,
  });

  // Selection state (CSS px in viewport)
  let selection = $state<RectArea | null>(null);
  let selecting = $state(false);
  let selectOrigin = $state({ x: 0, y: 0 });
  let spaceHeld = $state(false);
  let spaceLastPtr = $state({ x: 0, y: 0 });
  let resizingEdge = $state<ResizeEdge | null>(null);
  let resizeStartPtr = $state({ x: 0, y: 0 });
  let resizeStartRect = $state<RectArea | null>(null);
  let aspectRatio = $state<AspectRatioPreset>('free');
  let showSizePopover = $state(false);
  let customWidthInput = $state('');
  let customHeightInput = $state('');

  // Cursor & Loupe
  let cursorX = $state(0);
  let cursorY = $state(0);
  let cursorSample = $state(formatRgbSample(15, 23, 42));
  let hoveredSnapRect = $state<RectArea | null>(null);
  let hoveredWindowId = $state<number | null>(null);
  let hoveredWindowTitle = $state('');
  let selectedWindowId = $state<number | null>(null);
  let isolatedWindowShadow = $state(true);
  let previousRegionCache = $state<LastCaptureRegion | null>(null);
  let timerRunning = $state(false);
  let timerCountdownSec = $state(0);
  let timerIntervalHandle: ReturnType<typeof setInterval> | null = null;

  // Annotations (reactive historyVersion ensures Svelte 5 $derived updates Undo/Redo buttons)
  const history = new AnnotationHistory();
  let historyVersion = $state(0);
  let annotations = $state<AnnotationItem[]>([]);
  let draftItem = $state<AnnotationItem | null>(null);
  let activeTool = $state<AnnotationToolId>('select');
  let activeColor = $state('#EF4444');
  let strokeWidth = $state(4);
  let activeTextBg = $state<string>('transparent');
  let activeSticker = $state<string>(STICKER_PRESETS[0]);
  let shapeFilled = $state(false);
  let annotationShadow = $state(true);
  let redactionStrength = $state(12);
  let customStepNext = $state<number | null>(null);
  let selectedAnnId = $state<string | null>(null);
  let historyItems = $state<CaptureHistoryItem[]>([]);
  let historyCursor = $state(-1);
  let steppingHistory = $state(false);
  let dragAnnMode = $state<'none' | 'move' | 'handle'>('none');
  let dragAnnHandle = $state<HandleKind | null>(null);
  let dragAnnPrev = $state({ x: 0, y: 0 });
  let dragAnnDirty = $state(false);

  // Text / callout input overlay
  let textDraft = $state<{
    x: number;
    y: number;
    value: string;
    editingId: string | null;
    tool?: 'text' | 'callout';
  } | null>(null);
  let textAreaEl = $state<HTMLTextAreaElement | null>(null);

  const textEditorPos = $derived.by(() => {
    if (!textDraft) return { left: 8, top: 8 };
    return clampTextEditorPosition(textDraft.x, textDraft.y, viewportW, viewportH, 280, 108);
  });
  const textEditorFontSize = $derived(computeTextFontSize(strokeWidth));
  const textEditorIsTransparent = $derived(activeTextBg === 'transparent');
  const textEditorLightBg = $derived(activeTextBg !== 'transparent' && isLightHexColor(activeTextBg));
  const textEditorShadow = $derived(
    activeTextBg === 'transparent'
      ? isLightHexColor(activeColor)
        ? '0 1px 2px rgba(0, 0, 0, 0.55)'
        : '0 1px 2px rgba(255, 255, 255, 0.45)'
      : 'none'
  );
  const selectedTextAnnotation = $derived.by(() => {
    if (!selectedAnnId) return null;
    const found = annotations.find((it) => it.id === selectedAnnId);
    return found && found.tool === 'text' ? found : null;
  });
  const selectedShapeAnnotation = $derived.by(() => {
    if (!selectedAnnId) return null;
    const found = annotations.find((it) => it.id === selectedAnnId);
    return found && (found.tool === 'rect' || found.tool === 'ellipse') ? found : null;
  });
  const selectedShadowAnnotation = $derived.by(() => {
    if (!selectedAnnId) return null;
    const found = annotations.find((it) => it.id === selectedAnnId);
    return found &&
      (found.tool === 'rect' ||
        found.tool === 'ellipse' ||
        found.tool === 'arrow' ||
        found.tool === 'curvedArrow' ||
        found.tool === 'line' ||
        found.tool === 'pen')
      ? found
      : null;
  });
  const selectedRedactionAnnotation = $derived.by(() => {
    if (!selectedAnnId) return null;
    const found = annotations.find((it) => it.id === selectedAnnId);
    return found && (found.tool === 'mosaic' || found.tool === 'blur') ? found : null;
  });
  const effectiveStepNext = $derived(customStepNext ?? getNextStepNumber(annotations));
  const toolbarShadowActive = $derived(
    !textDraft && activeTool === 'select' && selectedShadowAnnotation
      ? Boolean(selectedShadowAnnotation.shadow)
      : annotationShadow
  );
  const toolbarRedactionStrength = $derived.by(() => {
    if (!textDraft && activeTool === 'select' && selectedRedactionAnnotation) {
      if (selectedRedactionAnnotation.tool === 'mosaic') {
        return selectedRedactionAnnotation.mosaicBlockSize ?? redactionStrength;
      }
      return Math.round((selectedRedactionAnnotation.blurRadius ?? 9) / 0.75);
    }
    return redactionStrength;
  });
  const effectiveLastRegion = $derived<LastCaptureRegion | null>(
    previousRegionCache &&
      previousRegionCache.region.width >= 8 &&
      previousRegionCache.region.height >= 8
      ? previousRegionCache
      : settings.lastCaptureRegion &&
          settings.lastCaptureRegion.region.width >= 8 &&
          settings.lastCaptureRegion.region.height >= 8
        ? settings.lastCaptureRegion
        : null
  );
  const hasSavedLastRegion = $derived(Boolean(effectiveLastRegion));
  const dimPillSizePx = $derived.by(() => {
    if (!selection) return { w: 0, h: 0 };
    if (baseCanvas && frameLoaded) {
      const m = computeExportCropMapping(baseCanvas.width, baseCanvas.height, selection, dpr, imageStageRect);
      return { w: m.outW, h: m.outH };
    }
    return { w: Math.round(selection.width * dpr), h: Math.round(selection.height * dpr) };
  });
  const toolbarTextBgColor = $derived(
    !textDraft && activeTool === 'select' && selectedTextAnnotation
      ? normalizeTextBackgroundColor(selectedTextAnnotation.backgroundColor)
      : activeTextBg
  );

  $effect(() => {
    const draftKey = textDraft
      ? `${textDraft.x}:${textDraft.y}:${textDraft.editingId ?? 'new'}`
      : null;
    const el = textAreaEl;
    if (!draftKey || !el) return;
    const focusNow = (): void => {
      if (textDraft && textAreaEl === el) {
        window.focus();
        el.focus({ preventScroll: true });
        const len = el.value.length;
        el.setSelectionRange(len, len);
      }
    };
    void focusOverlayWindow();
    if (isTauriRuntime()) {
      void getCurrentWindow()
        .setFocus()
        .catch(() => {});
    }
    focusNow();
    const rafId = requestAnimationFrame(focusNow);
    const retryTimer = setTimeout(() => {
      if (textDraft && textAreaEl === el && document.activeElement !== el) {
        focusNow();
      }
    }, 55);
    return () => {
      cancelAnimationFrame(rafId);
      clearTimeout(retryTimer);
    };
  });

  // Panels & feedback
  let showBeautifyPanel = $state(false);
  let redacting = $state(false);
  let scanningQr = $state(false);
  let uploading = $state(false);
  let actionBusy = $state(false);
  let activeActionKind = $state<string | null>(null);
  let actionBusyWatchdog: ReturnType<typeof setTimeout> | null = null;
  interface FrozenCaptureDisplayInfo {
    displayId: number;
    name: string;
    x: number;
    y: number;
    widthPx: number;
    heightPx: number;
    scaleFactor: number;
    isDefault: boolean;
    isActive: boolean;
    frameId: string;
    capturedAt: number;
  }

  let switchingDisplay = $state(false);
  let fallbackDisplays = $state<DisplayTargetInfo[]>([]);
  let frozenDisplays = $state<FrozenCaptureDisplayInfo[]>([]);
  let qrOverlay = $state<QrScanResultData | null>(null);
  let hudNotice = $state('');
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let frameLoadWatchdog: ReturnType<typeof setTimeout> | null = null;
  let overlayDisposed = false;

  // Lightweight 1×1 offscreen pixel sampler (4 bytes readback vs 33 MB full-4K getImageData freeze!)
  let pixelSampleCanvas: HTMLCanvasElement | null = null;
  let pixelSampleCtx: CanvasRenderingContext2D | null = null;
  let pendingMoveRaf: number | null = null;
  let pendingMoveSample: { x: number; y: number; shiftKey: boolean } | null = null;
  let pendingRedrawRaf: number | null = null;

  function beginOverlayAction(kind: string): void {
    actionBusy = true;
    activeActionKind = kind;
    if (actionBusyWatchdog !== null) {
      clearTimeout(actionBusyWatchdog);
    }
    actionBusyWatchdog = setTimeout(() => {
      actionBusyWatchdog = null;
      if (!overlayDisposed && actionBusy) {
        actionBusy = false;
        activeActionKind = null;
        showNotice('操作响应超时，已恢复工具栏交互，请重试或按 Esc 退出');
      }
    }, 8000);
  }

  function endOverlayAction(): void {
    if (actionBusyWatchdog !== null) {
      clearTimeout(actionBusyWatchdog);
      actionBusyWatchdog = null;
    }
    actionBusy = false;
    activeActionKind = null;
  }

  function guardToolbarMouseDown(e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
  }

  function handleInstantCancelCapture(): void {
    endOverlayAction();
    uploading = false;
    redacting = false;
    scanningQr = false;
    switchingDisplay = false;
    if (isTauriRuntime()) {
      void getCurrentWindow()
        .hide()
        .catch(() => {});
    }
    void cancelCapture().catch(() => {});
  }

  const isPro = $derived(entitlement.isPro);
  const isEyedropper = $derived(session?.mode === 'eyedropper');
  const isRecordFullscreen = $derived(session?.mode === 'record_fullscreen');
  const isRecordRegion = $derived(session?.mode === 'record_region');
  const isRecordMode = $derived(isRecordFullscreen || isRecordRegion);
  const isGifMode = $derived(session?.mode === 'gif_region');
  const isScrollMode = $derived(session?.mode === 'scroll');
  const supportsFullscreenConfirm = $derived(
    session?.mode === 'standard' || isRecordMode || isScrollMode
  );
  const availableDisplays = $derived(
    session?.availableDisplays && session.availableDisplays.length > 0
      ? session.availableDisplays
      : fallbackDisplays
  );
  const recordBarPos = $derived.by(() => {
    if (!selection) return { left: 16, top: 16 };
    const barW = isGifMode ? 320 : 540;
    const barH = 42;
    const centerX = selection.x + selection.width / 2 - barW / 2;
    const left = Math.max(12, Math.min(viewportW - barW - 12, Math.round(centerX)));
    const belowY = selection.y + selection.height + 10;
    const aboveY = selection.y - barH - 10;
    const top =
      belowY + barH <= viewportH - 12
        ? Math.round(belowY)
        : aboveY >= 12
          ? Math.round(aboveY)
          : Math.max(12, Math.round(viewportH - barH - 14));
    return { left, top };
  });

  let eyedropperFormat = $state<ColorCopyFormat>('hex');
  let continuousPick = $state(false);
  const formattedCursorColor = $derived(formatColorValue(cursorSample, eyedropperFormat));
  const EYEDROPPER_FORMATS: Array<{ id: ColorCopyFormat; label: string }> = [
    { id: 'hex', label: 'HEX' },
    { id: 'hex_no_hash', label: '无#' },
    { id: 'rgb', label: 'RGB' },
    { id: 'hsl', label: 'HSL' },
    { id: 'tailwind', label: 'Tailwind' },
  ];

  function cycleEyedropperFormat(): void {
    const idx = EYEDROPPER_FORMATS.findIndex((f) => f.id === eyedropperFormat);
    const next = EYEDROPPER_FORMATS[(idx + 1) % EYEDROPPER_FORMATS.length];
    eyedropperFormat = next.id;
    showNotice(`取色格式已切换为 ${next.label}`);
  }
  const canUndo = $derived.by(() => {
    void historyVersion;
    return history.canUndo;
  });
  const canRedo = $derived.by(() => {
    void historyVersion;
    return history.canRedo;
  });

  function resetAnnotations(next: AnnotationItem[] = []): void {
    history.reset(next);
    annotations = history.items;
    historyVersion += 1;
  }

  function commitAnnotations(next: AnnotationItem[]): void {
    annotations = history.commit(next);
    historyVersion += 1;
  }

  function undoAnnotations(): void {
    if (textDraft) commitTextDraft();
    const prev = history.undo();
    if (prev) {
      annotations = prev;
      if (selectedAnnId && !prev.some((it) => it.id === selectedAnnId)) {
        selectedAnnId = null;
      }
      historyVersion += 1;
    }
  }

  function redoAnnotations(): void {
    if (textDraft) commitTextDraft();
    const next = history.redo();
    if (next) {
      annotations = next;
      if (selectedAnnId && !next.some((it) => it.id === selectedAnnId)) {
        selectedAnnId = null;
      }
      historyVersion += 1;
    }
  }

  let beautifySaveTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleBeautifySettingsSave(next: typeof beautifyConfig): void {
    if (beautifySaveTimer) clearTimeout(beautifySaveTimer);
    beautifySaveTimer = setTimeout(() => {
      beautifySaveTimer = null;
      if (overlayDisposed) return;
      void getAppSettings()
        .then((fresh) => saveAppSettings({ ...fresh, beautifyConfig: next }))
        .catch(() => saveAppSettings({ ...settings, beautifyConfig: next }).catch(() => {}));
    }, 250);
  }

  function showNotice(msg: string): void {
    hudNotice = msg;
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      hudNotice = '';
    }, 2400);
  }

  function cancelPendingRafs(): void {
    if (beautifySaveTimer !== null) {
      clearTimeout(beautifySaveTimer);
      beautifySaveTimer = null;
    }
    if (actionBusyWatchdog !== null) {
      clearTimeout(actionBusyWatchdog);
      actionBusyWatchdog = null;
    }
    if (frameLoadWatchdog !== null) {
      clearTimeout(frameLoadWatchdog);
      frameLoadWatchdog = null;
    }
    if (pendingMoveRaf !== null) {
      cancelAnimationFrame(pendingMoveRaf);
      pendingMoveRaf = null;
    }
    pendingMoveSample = null;
    if (pendingRedrawRaf !== null) {
      cancelAnimationFrame(pendingRedrawRaf);
      pendingRedrawRaf = null;
    }
  }

  function scheduleRedraw(): void {
    if (pendingRedrawRaf !== null) return;
    pendingRedrawRaf = requestAnimationFrame(() => {
      pendingRedrawRaf = null;
      redrawOverlay();
    });
  }

  function clearAllSessionState(): void {
    cancelPendingRafs();
    endOverlayAction();
    // Shrink hidden prewarmed 4K GPU/CPU canvas backing stores immediately so idle overlay RAM stays tiny.
    if (baseCanvas) {
      baseCanvas.width = 1;
      baseCanvas.height = 1;
    }
    if (overlayCanvas) {
      overlayCanvas.width = 1;
      overlayCanvas.height = 1;
    }
    historyItems = [];
    historyCursor = -1;
    session = null;
    frameLoaded = false;
    imageStageRect = { x: 0, y: 0, width: viewportW, height: viewportH };
    selection = null;
    selecting = false;
    spaceHeld = false;
    resizingEdge = null;
    showSizePopover = false;
    customStepNext = null;
    hoveredSnapRect = null;
    hoveredWindowId = null;
    hoveredWindowTitle = '';
    selectedWindowId = null;
    resetAnnotations([]);
    draftItem = null;
    selectedAnnId = null;
    dragAnnMode = 'none';
    dragAnnHandle = null;
    dragAnnDirty = false;
    textDraft = null;
    showBeautifyPanel = false;
    qrOverlay = null;
    uploading = false;
    actionBusy = false;
    switchingDisplay = false;
    continuousPick = false;
    activeTool = 'select';
  }

  function computeCenteredStageRect(naturalW: number, naturalH: number, scale: number): RectArea {
    const natCssW = Math.max(1, naturalW / (scale > 0 ? scale : 1));
    const natCssH = Math.max(1, naturalH / (scale > 0 ? scale : 1));
    const maxFitW = Math.max(240, viewportW - 80);
    const maxFitH = Math.max(200, viewportH - 150);
    const fitRatio = Math.min(1, maxFitW / natCssW, maxFitH / natCssH);
    const dispW = Math.max(1, Math.round(natCssW * fitRatio));
    const dispH = Math.max(1, Math.round(natCssH * fitRatio));
    const dispX = Math.max(0, Math.round((viewportW - dispW) / 2));
    const dispY = Math.max(0, Math.round((viewportH - dispH) / 2));
    return { x: dispX, y: dispY, width: dispW, height: dispH };
  }

  function loadSessionFrame(next: CaptureSessionData): void {
    cancelPendingRafs();
    endOverlayAction();
    session = next;
    frameLoaded = false;
    selection = null;
    selecting = false;
    spaceHeld = false;
    resizingEdge = null;
    showSizePopover = false;
    customStepNext = null;
    hoveredSnapRect = null;
    hoveredWindowId = null;
    hoveredWindowTitle = '';
    selectedWindowId = null;
    resetAnnotations([]);
    draftItem = null;
    selectedAnnId = null;
    dragAnnMode = 'none';
    dragAnnHandle = null;
    dragAnnDirty = false;
    textDraft = null;
    qrOverlay = null;
    showBeautifyPanel = false;
    uploading = false;
    actionBusy = false;
    switchingDisplay = false;
    continuousPick = false;
    eyedropperFormat = settings.eyedropperDefaultFormat ?? 'hex';
    activeTool = 'select';

    if (!next.availableDisplays || next.availableDisplays.length === 0) {
      void listDisplays()
        .then((dispList) => {
          if (!overlayDisposed && dispList.length > 0) {
            fallbackDisplays = dispList;
          }
        })
        .catch(() => {
          // Non-fatal fallback
        });
    }

    if (isTauriRuntime()) {
      void invoke<FrozenCaptureDisplayInfo[]>('list_frozen_capture_displays')
        .then((frozenList) => {
          if (!overlayDisposed && Array.isArray(frozenList)) {
            frozenDisplays = frozenList;
          }
        })
        .catch(() => {
          if (!overlayDisposed) {
            frozenDisplays = [];
          }
        });
    }

    if (typeof window !== 'undefined') {
      viewportW = window.innerWidth;
      viewportH = window.innerHeight;
    }
    const nativeDpr =
      typeof window !== 'undefined' && window.devicePixelRatio > 0
        ? window.devicePixelRatio
        : next.scaleFactor > 0
          ? next.scaleFactor
          : 1;
    dpr = nativeDpr;
    if (next.mode === 'standard' && !next.sessionId.startsWith('hist_nav_')) {
      historyCursor = -1;
      historyItemsLoaded = false;
    }

    const img = new Image();
    img.crossOrigin = 'anonymous';
    // Watchdog: if WebView2 ever stalls loading the frame image, never strand the user behind
    // an invisible fullscreen always-on-top window swallowing mouse clicks.
    frameLoadWatchdog = setTimeout(() => {
      frameLoadWatchdog = null;
      if (!overlayDisposed && session?.sessionId === next.sessionId && !frameLoaded) {
        showNotice('载入截图画面超时，已自动退出，请重试');
        void cancelCapture();
      }
    }, 5000);
    img.onload = () => {
      if (frameLoadWatchdog !== null) {
        clearTimeout(frameLoadWatchdog);
        frameLoadWatchdog = null;
      }
      if (!baseCanvas || session?.sessionId !== next.sessionId) return;
      if (typeof window !== 'undefined') {
        viewportW = window.innerWidth;
        viewportH = window.innerHeight;
      }
      baseCanvas.width = img.naturalWidth;
      baseCanvas.height = img.naturalHeight;
      // Keep baseCanvas GPU-accelerated (never pass willReadFrequently:true or call full-4K
      // getImageData(0, 0, W, H) on the main thread, which stalls overlay buttons 350-800ms!).
      const ctx = baseCanvas.getContext('2d');
      if (ctx) {
        ctx.clearRect(0, 0, img.naturalWidth, img.naturalHeight);
        ctx.drawImage(img, 0, 0);
      }
      frameLoaded = true;

      // Render local / re-annotate images centered at natural aspect without stretching;
      // Fullscreen & window-pick captures align DPR strictly to physical bitmap / viewport ratio so preview is 1:1 crisp.
      const isCenteredStage = next.mode === 're_annotate';
      if (isCenteredStage) {
        const stageScale =
          typeof window !== 'undefined' && window.devicePixelRatio > 0
            ? window.devicePixelRatio
            : next.scaleFactor > 0
              ? next.scaleFactor
              : 1;
        dpr = stageScale;
        const fitted = computeCenteredStageRect(img.naturalWidth, img.naturalHeight, stageScale);
        imageStageRect = fitted;
        selection = { ...fitted };
      } else {
        dpr = img.naturalWidth / Math.max(1, viewportW);
        imageStageRect = { x: 0, y: 0, width: viewportW, height: viewportH };
      }
      redrawOverlay();
    };
    img.onerror = () => {
      if (frameLoadWatchdog !== null) {
        clearTimeout(frameLoadWatchdog);
        frameLoadWatchdog = null;
      }
      if (session?.sessionId !== next.sessionId) return;
      showNotice('载入截图画面失败，已自动取消，请重试');
      setTimeout(() => {
        if (!overlayDisposed && session?.sessionId === next.sessionId && !frameLoaded) {
          void cancelCapture();
        }
      }, 900);
    };
    img.src = `${frameUrl(next.frameId)}?t=${next.createdAt}`;
  }

  function ensurePixelSampler(): CanvasRenderingContext2D | null {
    if (pixelSampleCtx) return pixelSampleCtx;
    if (typeof document === 'undefined') return null;
    pixelSampleCanvas = document.createElement('canvas');
    pixelSampleCanvas.width = 1;
    pixelSampleCanvas.height = 1;
    pixelSampleCtx = pixelSampleCanvas.getContext('2d', { willReadFrequently: true });
    return pixelSampleCtx;
  }

  function sampleColorAt(cssX: number, cssY: number): void {
    if (!frameLoaded || !baseCanvas || baseCanvas.width <= 1 || baseCanvas.height <= 1) return;
    if (!settings.showMagnifier && !isEyedropper && activeTool !== 'eraser') return;
    const sctx = ensurePixelSampler();
    if (!sctx) return;
    const relX = imageStageRect.width > 0 ? (cssX - imageStageRect.x) / imageStageRect.width : 0;
    const relY = imageStageRect.height > 0 ? (cssY - imageStageRect.y) / imageStageRect.height : 0;
    const px = Math.max(0, Math.min(baseCanvas.width - 1, Math.round(relX * baseCanvas.width)));
    const py = Math.max(0, Math.min(baseCanvas.height - 1, Math.round(relY * baseCanvas.height)));
    try {
      sctx.drawImage(baseCanvas, px, py, 1, 1, 0, 0, 1, 1);
      const pxData = sctx.getImageData(0, 0, 1, 1).data;
      cursorSample = formatRgbSample(pxData[0], pxData[1], pxData[2]);
    } catch {
      // Ignore transient readback failure
    }
  }

  let overlayPixelPatchCache = new Map<string, ImageData>();
  let overlayPixelPatchCacheSig = '';

  function redrawOverlay(): void {
    if (!overlayCanvas || !baseCanvas || !frameLoaded) return;
    const isFullscreenCapture =
      !session || (session.mode !== 're_annotate' && session.mode !== 'window_pick');
    const metrics = computeOverlayCanvasMetrics({
      baseWidth: baseCanvas.width,
      baseHeight: baseCanvas.height,
      viewportWidth: viewportW,
      viewportHeight: viewportH,
      devicePixelRatio: dpr,
      stageRect: imageStageRect,
      isFullscreenCapture,
    });
    const nextCacheSig = `${session?.frameId ?? ''}|${metrics.canvasWidth}x${metrics.canvasHeight}|${metrics.dstX},${metrics.dstY},${metrics.dstW},${metrics.dstH}`;
    if (nextCacheSig !== overlayPixelPatchCacheSig) {
      overlayPixelPatchCache.clear();
      overlayPixelPatchCacheSig = nextCacheSig;
    }
    if (
      overlayCanvas.width !== metrics.canvasWidth ||
      overlayCanvas.height !== metrics.canvasHeight
    ) {
      overlayCanvas.width = metrics.canvasWidth;
      overlayCanvas.height = metrics.canvasHeight;
    }
    const ctx = overlayCanvas.getContext('2d');
    if (!ctx) return;

    // Dark studio backdrop so centered local/window-pick images never stretch or show white edges
    ctx.fillStyle = '#0B1120';
    ctx.fillRect(0, 0, metrics.canvasWidth, metrics.canvasHeight);

    // Pixel-exact 1:1 blit with imageSmoothingEnabled=false eliminates fractional-DPI preview blur;
    // high-quality resampling is used only when genuinely downscaling oversized images in re_annotate.
    ctx.imageSmoothingEnabled = !metrics.exactOneToOneBlit;
    if (!metrics.exactOneToOneBlit) {
      ctx.imageSmoothingQuality = 'high';
    }
    ctx.drawImage(
      baseCanvas,
      0,
      0,
      baseCanvas.width,
      baseCanvas.height,
      metrics.dstX,
      metrics.dstY,
      metrics.dstW,
      metrics.dstH
    );

    // Draw all annotations + live draft (hide text item currently being re-edited to prevent ghost double text)
    const visibleAnnotations = textDraft?.editingId
      ? annotations.filter((it) => it.id !== textDraft?.editingId)
      : annotations;
    const allItems = draftItem ? [...visibleAnnotations, draftItem] : visibleAnnotations;
    if (allItems.length > 0) {
      renderAnnotationsToContext(
        ctx,
        allItems,
        viewportW,
        viewportH,
        metrics.scaleX,
        selectedAnnId,
        activeTool === 'select',
        metrics.scaleY,
        overlayPixelPatchCache
      );
    }

    // Dim scrim outside selection (or full dim before selection unless Eyedropper)
    ctx.save();
    ctx.scale(metrics.scaleX, metrics.scaleY);

    if (!isEyedropper) {
      if (selection && selection.width > 1 && selection.height > 1) {
        const s = selection;
        if (
          showBeautifyPanel &&
          isPro &&
          beautifyConfig.watermark.enabled &&
          beautifyConfig.watermark.text.trim().length > 0
        ) {
          ctx.save();
          ctx.translate(s.x, s.y);
          renderWatermarkToContext(ctx, s.width, s.height, beautifyConfig.watermark, 1);
          ctx.restore();
        }
        ctx.fillStyle = 'rgba(0, 0, 0, 0.44)';
        ctx.fillRect(0, 0, viewportW, s.y);
        ctx.fillRect(0, s.y + s.height, viewportW, Math.max(0, viewportH - (s.y + s.height)));
        ctx.fillRect(0, s.y, s.x, s.height);
        ctx.fillRect(s.x + s.width, s.y, Math.max(0, viewportW - (s.x + s.width)), s.height);

        // Crisp 1.5px selection frame
        ctx.strokeStyle = isRecordMode ? '#F87171' : '#38BDF8';
        ctx.lineWidth = 1.5;
        ctx.strokeRect(s.x + 0.5, s.y + 0.5, s.width - 1, s.height - 1);

        // Rule-of-thirds composition guides while dragging or resizing selection
        if ((selecting || resizingEdge !== null) && s.width >= 90 && s.height >= 90) {
          ctx.save();
          ctx.strokeStyle = 'rgba(255, 255, 255, 0.34)';
          ctx.lineWidth = 1;
          ctx.setLineDash([4, 4]);
          const thirdW = s.width / 3;
          const thirdH = s.height / 3;
          ctx.beginPath();
          ctx.moveTo(Math.round(s.x + thirdW) + 0.5, s.y + 1);
          ctx.lineTo(Math.round(s.x + thirdW) + 0.5, s.y + s.height - 1);
          ctx.moveTo(Math.round(s.x + thirdW * 2) + 0.5, s.y + 1);
          ctx.lineTo(Math.round(s.x + thirdW * 2) + 0.5, s.y + s.height - 1);
          ctx.moveTo(s.x + 1, Math.round(s.y + thirdH) + 0.5);
          ctx.lineTo(s.x + s.width - 1, Math.round(s.y + thirdH) + 0.5);
          ctx.moveTo(s.x + 1, Math.round(s.y + thirdH * 2) + 0.5);
          ctx.lineTo(s.x + s.width - 1, Math.round(s.y + thirdH * 2) + 0.5);
          ctx.stroke();
          ctx.restore();
        }
      } else {
        const showFullscreenReady = !selecting && supportsFullscreenConfirm;
        ctx.fillStyle = showFullscreenReady ? 'rgba(0, 0, 0, 0.22)' : 'rgba(0, 0, 0, 0.44)';
        ctx.fillRect(0, 0, viewportW, viewportH);

        // Subtle dashed perimeter indicating full active monitor is ready for 1-click / Enter confirm
        if (showFullscreenReady) {
          ctx.save();
          ctx.strokeStyle = isRecordMode ? 'rgba(248, 113, 113, 0.92)' : 'rgba(56, 189, 248, 0.88)';
          ctx.lineWidth = 2.5;
          ctx.setLineDash([10, 6]);
          ctx.strokeRect(
            imageStageRect.x + 2,
            imageStageRect.y + 2,
            Math.max(1, imageStageRect.width - 4),
            Math.max(1, imageStageRect.height - 4)
          );
          ctx.restore();
        }

        // OS window-tree / SmartSnap highlight
        if (hoveredSnapRect) {
          ctx.strokeStyle = '#38BDF8';
          ctx.lineWidth = 2;
          ctx.fillStyle = 'rgba(56, 189, 248, 0.12)';
          ctx.fillRect(hoveredSnapRect.x, hoveredSnapRect.y, hoveredSnapRect.width, hoveredSnapRect.height);
          ctx.strokeRect(hoveredSnapRect.x, hoveredSnapRect.y, hoveredSnapRect.width, hoveredSnapRect.height);
        }

        // Crisp pixel-alignment crosshair guides before selection
        if (!selecting && settings.showCrosshairGuides && cursorX > 0 && cursorY > 0) {
          ctx.save();
          ctx.strokeStyle = 'rgba(56, 189, 248, 0.45)';
          ctx.lineWidth = 1;
          ctx.setLineDash([4, 4]);
          ctx.beginPath();
          ctx.moveTo(0, Math.round(cursorY) + 0.5);
          ctx.lineTo(viewportW, Math.round(cursorY) + 0.5);
          ctx.moveTo(Math.round(cursorX) + 0.5, 0);
          ctx.lineTo(Math.round(cursorX) + 0.5, viewportH);
          ctx.stroke();
          ctx.restore();
        }
      }
    }

    ctx.restore();
  }

  $effect(() => {
    // Reactively repaint (coalesced via rAF) whenever annotations, selection, stage rect, or snap highlight changes
    void annotations;
    void draftItem;
    void selection;
    void selecting;
    void resizingEdge;
    void session;
    void imageStageRect;
    void hoveredSnapRect;
    void selectedAnnId;
    void activeTool;
    void textDraft?.editingId;
    void showBeautifyPanel;
    void beautifyConfig;
    void isPro;
    void frameLoaded;
    void settings.showCrosshairGuides;
    // The cursor position only affects the picture while the pre-selection crosshair guides are
    // drawn. Tracking it unconditionally repainted the whole (often 4K) frame plus every
    // annotation on each mouse move, which made hovering and annotating sluggish.
    const crosshairVisible =
      settings.showCrosshairGuides &&
      !isEyedropper &&
      !selecting &&
      !(selection && selection.width > 1 && selection.height > 1);
    if (crosshairVisible) {
      void cursorX;
      void cursorY;
    }
    scheduleRedraw();
  });

  onMount(() => {
    overlayDisposed = false;
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const onResize = (): void => {
      viewportW = window.innerWidth;
      viewportH = window.innerHeight;
      if (session && session.mode === 're_annotate' && baseCanvas && frameLoaded) {
        dpr = window.devicePixelRatio > 0 ? window.devicePixelRatio : session.scaleFactor || 1;
        imageStageRect = computeCenteredStageRect(baseCanvas.width, baseCanvas.height, dpr);
      } else {
        dpr =
          baseCanvas && frameLoaded
            ? baseCanvas.width / Math.max(1, viewportW)
            : window.devicePixelRatio > 0
              ? window.devicePixelRatio
              : dpr;
        imageStageRect = { x: 0, y: 0, width: viewportW, height: viewportH };
      }
      scheduleRedraw();
    };
    window.addEventListener('resize', onResize);

    void (async () => {
      try {
        const [st, ent, active, dispList, prevReg] = await Promise.all([
          getAppSettings(),
          getEntitlementStatus(),
          getActiveCaptureSession(),
          listDisplays().catch(() => [] as DisplayTargetInfo[]),
          getPreviousCaptureRegion().catch(() => null),
        ]);
        if (disposed) return;
        settings = st;
        if (prevReg) {
          previousRegionCache = prevReg;
        }
        eyedropperFormat = st.eyedropperDefaultFormat ?? 'hex';
        beautifyConfig = { ...st.beautifyConfig };
        entitlement = ent;
        if (dispList.length > 0) {
          fallbackDisplays = dispList;
        }
        const initPreset = resolveToolStyle(activeTool, st.toolStyles);
        activeColor = initPreset.color;
        strokeWidth = initPreset.strokeWidth;
        activeTextBg = normalizeTextBackgroundColor(
          resolveToolStyle('text', st.toolStyles).backgroundColor
        );
        if (active) {
          loadSessionFrame(active);
        }
      } catch {
        // Prewarmed idle state
      }
      if (disposed) return;

      const subs = await Promise.all([
        subscribeEvent<CaptureSessionData | boolean>('capture-session-updated', async (next) => {
          if (disposed) return;
          if (next && typeof next === 'object' && 'frameId' in next) {
            loadSessionFrame(next);
          } else {
            const fresh = await getActiveCaptureSession();
            if (!disposed && fresh) loadSessionFrame(fresh);
          }
        }),
        subscribeEvent('capture-session-cleared', () => {
          if (!disposed) clearAllSessionState();
        }),
        subscribeEvent<RectArea>('capture-restore-selection', (restored) => {
          if (disposed || !restored || restored.width < 8 || restored.height < 8) return;
          const applyRestored = (): void => {
            if (disposed) return;
            const safeDpr = dpr > 0 ? dpr : 1;
            const cssW = Math.max(16, Math.min(viewportW, Math.round(restored.width / safeDpr)));
            const cssH = Math.max(16, Math.min(viewportH, Math.round(restored.height / safeDpr)));
            const nx = Math.max(0, Math.min(viewportW - cssW, Math.round(restored.x / safeDpr)));
            const ny = Math.max(0, Math.min(viewportH - cssH, Math.round(restored.y / safeDpr)));
            selection = { x: nx, y: ny, width: cssW, height: cssH };
            showNotice('延时捕捉完成，已按预设选区锁定最新画面');
          };
          if (frameLoaded) {
            applyRestored();
          } else {
            setTimeout(applyRestored, 120);
          }
        }),
        subscribeEvent('entitlement-updated', async () => {
          if (!disposed) entitlement = await getEntitlementStatus();
        }),
        subscribeEvent('settings-updated', async () => {
          if (disposed) return;
          try {
            const fresh = await getAppSettings();
            if (disposed) return;
            settings =
              pendingToolStyleSaves > 0
                ? { ...fresh, toolStyles: settings.toolStyles }
                : fresh;
            if (!isEyedropper) {
              eyedropperFormat = fresh.eyedropperDefaultFormat ?? 'hex';
            }
            if (!showBeautifyPanel) {
              beautifyConfig = { ...fresh.beautifyConfig };
            }
          } catch {
            // Non-fatal refresh error
          }
        }),
      ]);
      for (const fn of subs) {
        if (disposed) fn();
        else unlisteners.push(fn);
      }
    })();

    return () => {
      overlayDisposed = true;
      disposed = true;
      cancelPendingRafs();
      window.removeEventListener('resize', onResize);
      for (const fn of unlisteners) fn();
      if (noticeTimer) clearTimeout(noticeTimer);
      if (timerIntervalHandle) {
        clearInterval(timerIntervalHandle);
        timerIntervalHandle = null;
      }
    };
  });

  function findSnapCandidate(cssX: number, cssY: number): RectArea | null {
    if (!session || (!settings.enableSmartSnap && session.mode !== 'window_pick')) {
      hoveredWindowId = null;
      hoveredWindowTitle = '';
      return null;
    }
    const scale = dpr > 0 ? dpr : 1;
    const px = cssX * scale;
    const py = cssY * scale;

    // 1. Prefer visible OS window tree rects (smallest enclosing window)
    let best: RectArea | null = null;
    let bestArea = Number.MAX_SAFE_INTEGER;
    let bestWinId: number | null = null;
    let bestWinTitle = '';
    for (const w of session.windowRects) {
      const r = w.rect;
      if (px >= r.x && px <= r.x + r.width && py >= r.y && py <= r.y + r.height) {
        const area = r.width * r.height;
        if (area < bestArea && r.width >= 40 && r.height >= 40) {
          bestArea = area;
          bestWinId = typeof w.windowId === 'number' ? w.windowId : null;
          bestWinTitle = w.title || w.appName || '';
          best = {
            x: Math.round(r.x / scale),
            y: Math.round(r.y / scale),
            width: Math.round(r.width / scale),
            height: Math.round(r.height / scale),
          };
        }
      }
    }
    hoveredWindowId = bestWinId;
    hoveredWindowTitle = bestWinTitle;
    if (best) return best;

    // 2. Fallback to pixel-based SmartSnap candidates
    for (const c of session.smartSnapRects) {
      const r = c.rect;
      if (px >= r.x && px <= r.x + r.width && py >= r.y && py <= r.y + r.height) {
        const area = r.width * r.height;
        if (area < bestArea) {
          bestArea = area;
          best = {
            x: Math.round(r.x / scale),
            y: Math.round(r.y / scale),
            width: Math.round(r.width / scale),
            height: Math.round(r.height / scale),
          };
        }
      }
    }
    return best;
  }

  function applyAspectConstraint(x0: number, y0: number, x1: number, y1: number): RectArea {
    let dx = x1 - x0;
    let dy = y1 - y0;
    const ratio = aspectRatioPresetToNumber(aspectRatio);
    if (ratio !== null) {
      const signX = dx >= 0 ? 1 : -1;
      const signY = dy >= 0 ? 1 : -1;
      const absW = Math.max(Math.abs(dx), Math.abs(dy) * ratio);
      dx = signX * absW;
      dy = signY * (absW / ratio);
    }
    const left = Math.max(0, Math.min(x0, x0 + dx));
    const top = Math.max(0, Math.min(y0, y0 + dy));
    const right = Math.min(viewportW, Math.max(x0, x0 + dx));
    const bottom = Math.min(viewportH, Math.max(y0, y0 + dy));
    return {
      x: Math.round(left),
      y: Math.round(top),
      width: Math.max(1, Math.round(right - left)),
      height: Math.max(1, Math.round(bottom - top)),
    };
  }

  function isInsideSelection(x: number, y: number): boolean {
    if (!selection) return false;
    return (
      x >= selection.x &&
      x <= selection.x + selection.width &&
      y >= selection.y &&
      y <= selection.y + selection.height
    );
  }

  function openExistingTextForEdit(item: AnnotationItem): void {
    selectedAnnId = item.id;
    activeColor = item.color;
    strokeWidth = item.strokeWidth;
    activeTextBg = normalizeTextBackgroundColor(item.backgroundColor);
    textDraft = {
      x: item.startX,
      y: item.startY,
      value: item.text ?? '',
      editingId: item.id,
      tool: item.tool === 'callout' ? 'callout' : 'text',
    };
  }

  function cancelTextDraft(): void {
    textDraft = null;
  }

  function commitTextDraft(): void {
    if (!textDraft) return;
    const draft = textDraft;
    const val = draft.value.trim();
    const draftTool = draft.tool === 'callout' ? 'callout' : 'text';
    textDraft = null;

    if (draft.editingId) {
      if (val.length > 0) {
        commitAnnotations(
          annotations.map((it) =>
            it.id === draft.editingId
              ? {
                  ...it,
                  text: val,
                  color: activeColor,
                  strokeWidth,
                  fontSize: computeTextFontSize(strokeWidth),
                  backgroundColor:
                    it.tool === 'callout'
                      ? activeTextBg === 'transparent'
                        ? '#FFFFFF'
                        : activeTextBg
                      : activeTextBg,
                }
              : it
          )
        );
        selectedAnnId = draft.editingId;
      } else {
        commitAnnotations(annotations.filter((it) => it.id !== draft.editingId));
        if (selectedAnnId === draft.editingId) {
          selectedAnnId = null;
        }
      }
      return;
    }

    if (val.length > 0) {
      const clampedPos = clampTextEditorPosition(draft.x, draft.y, viewportW, viewportH, 280, 108);
      const item: AnnotationItem =
        draftTool === 'callout'
          ? {
              id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
              tool: 'callout',
              color: activeColor,
              strokeWidth,
              startX: clampedPos.left,
              startY: clampedPos.top,
              endX: clampedPos.left + 180,
              endY: clampedPos.top + 52,
              controlX: clampedPos.left - 24,
              controlY: clampedPos.top + 78,
              points: [],
              text: val,
              fontSize: computeTextFontSize(strokeWidth),
              backgroundColor: activeTextBg === 'transparent' ? '#FFFFFF' : activeTextBg,
              shadow: annotationShadow,
            }
          : {
              id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
              tool: 'text',
              color: activeColor,
              strokeWidth,
              startX: clampedPos.left,
              startY: clampedPos.top,
              endX: clampedPos.left + 120,
              endY: clampedPos.top + 32,
              points: [],
              text: val,
              fontSize: computeTextFontSize(strokeWidth),
              backgroundColor: activeTextBg,
            };
      commitAnnotations([...annotations, item]);
      selectedAnnId = item.id;
    }
  }

  async function switchToDisplay(targetDisplayId: number): Promise<void> {
    if (switchingDisplay || actionBusy || !session || session.displayId === targetDisplayId) return;
    switchingDisplay = true;
    cancelPendingRafs();
    try {
      const hasFrozen = frozenDisplays.some((d) => d.displayId === targetDisplayId);
      let nextSession: CaptureSessionData;
      if (hasFrozen && isTauriRuntime()) {
        try {
          nextSession = await invoke<CaptureSessionData>('switch_frozen_capture_display', {
            displayId: String(targetDisplayId),
          });
        } catch {
          nextSession = await switchCaptureDisplay(targetDisplayId);
        }
      } else {
        nextSession = await switchCaptureDisplay(targetDisplayId);
      }
      if (!overlayDisposed && nextSession && nextSession.sessionId !== session?.sessionId) {
        selecting = false;
        resizingEdge = null;
        selection = null;
        hoveredSnapRect = null;
        textDraft = null;
        showBeautifyPanel = false;
        qrOverlay = null;
        resetAnnotations([]);
        loadSessionFrame(nextSession);
      }
    } catch (err) {
      showNotice(`切换显示器失败：${String(err)}`);
    } finally {
      switchingDisplay = false;
    }
  }

  function flushPendingMouseMove(): void {
    if (pendingMoveRaf !== null) {
      cancelAnimationFrame(pendingMoveRaf);
      pendingMoveRaf = null;
    }
    if (pendingMoveSample) {
      const s = pendingMoveSample;
      pendingMoveSample = null;
      processMouseMove(s.x, s.y, s.shiftKey);
    }
  }

  function pickCurrentEyedropperColor(keepOpen: boolean): void {
    sampleColorAt(cursorX, cursorY);
    const formatted = formatColorValue(cursorSample, eyedropperFormat);
    void completeColorPick(
      {
        r: cursorSample.r,
        g: cursorSample.g,
        b: cursorSample.b,
        a: 255,
        hex: cursorSample.hex,
        rgbText: cursorSample.rgb,
        hslText: cursorSample.hsl,
      },
      eyedropperFormat,
      keepOpen
    )
      .then(() => {
        if (keepOpen) {
          showNotice(`✓ 已复制并入库 ${formatted}`);
        }
      })
      .catch((err) => {
        showNotice(`取色失败：${String(err)}`);
      });
  }

  function handleCanvasMouseDown(e: MouseEvent): void {
    if (e.button !== 0 || !session || switchingDisplay) return;
    flushPendingMouseMove();
    const x = e.clientX;
    const y = e.clientY;
    cursorX = x;
    cursorY = y;
    showSizePopover = false;

    if (isEyedropper) {
      pickCurrentEyedropperColor(continuousPick || e.shiftKey);
      return;
    }

    if (textDraft) {
      e.preventDefault();
      commitTextDraft();
      return;
    }

    // No selection yet -> start drawing selection (or click to snap window!)
    if (!selection) {
      selecting = true;
      selectOrigin = { x, y };
      return;
    }

    // Left-click outside existing selection: protect active drawing tools and existing annotations
    // from being silently wiped by a 1px stray click near the edge.
    if (!isInsideSelection(x, y)) {
      if (activeTool === 'text') {
        showNotice('请在选区内部点击输入文字标注（按 Esc 可退出文字工具）');
        return;
      }
      if (activeTool !== 'select') {
        showNotice('请在选区内部绘制标注（按 Esc 返回选择模式）');
        return;
      }
      if (annotations.length > 0) {
        selectedAnnId = null;
        showNotice('选区已有标注，如需重选区域请先清空标注或拖拽边缘手柄调整');
        return;
      }
      selectedAnnId = null;
      showBeautifyPanel = false;
      qrOverlay = null;
      resetAnnotations([]);
      selection = null;
      selecting = true;
      selectOrigin = { x, y };
      return;
    }

    // Inside existing selection: interact with annotations or move selection
    if (isInsideSelection(x, y)) {
      if (isRecordMode) {
        selectedAnnId = null;
        resizingEdge = 'move';
        resizeStartPtr = { x, y };
        resizeStartRect = { ...selection };
        return;
      }

      if (activeTool === 'select') {
        const hit = hitTestAnnotation(annotations, x, y, selectedAnnId);
        if (hit) {
          selectedAnnId = hit.itemId;
          dragAnnPrev = { x, y };
          dragAnnDirty = false;
          if (hit.handle) {
            dragAnnMode = 'handle';
            dragAnnHandle = hit.handle;
          } else {
            dragAnnMode = 'move';
            dragAnnHandle = null;
          }
          return;
        }
        selectedAnnId = null;
        resizingEdge = 'move';
        resizeStartPtr = { x, y };
        resizeStartRect = { ...selection };
        return;
      }

      if (activeTool === 'text') {
        e.preventDefault();
        const hit = hitTestAnnotation(annotations, x, y, selectedAnnId);
        if (hit) {
          const existing = annotations.find((it) => it.id === hit.itemId);
          if (existing && (existing.tool === 'text' || existing.tool === 'callout')) {
            openExistingTextForEdit(existing);
            void focusOverlayWindow();
            return;
          }
        }
        textDraft = { x, y, value: '', editingId: null, tool: 'text' };
        void focusOverlayWindow();
        return;
      }

      if (activeTool === 'callout') {
        e.preventDefault();
        const hit = hitTestAnnotation(annotations, x, y, selectedAnnId);
        if (hit) {
          const existing = annotations.find((it) => it.id === hit.itemId);
          if (existing && (existing.tool === 'text' || existing.tool === 'callout')) {
            openExistingTextForEdit(existing);
            void focusOverlayWindow();
            return;
          }
        }
        textDraft = { x, y, value: '', editingId: null, tool: 'callout' };
        void focusOverlayWindow();
        return;
      }

      if (activeTool === 'sticker') {
        const size = Math.max(36, Math.min(72, strokeWidth * 10));
        const half = Math.round(size / 2);
        const item: AnnotationItem = {
          id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          tool: 'sticker',
          color: activeColor,
          strokeWidth,
          startX: x - half,
          startY: y - half,
          endX: x + half,
          endY: y + half,
          points: [],
          text: activeSticker,
          fontSize: size,
          shadow: annotationShadow,
        };
        commitAnnotations([...annotations, item]);
        selectedAnnId = item.id;
        return;
      }

      if (activeTool === 'stepNumber') {
        const nextNum = effectiveStepNext;
        const item: AnnotationItem = {
          id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          tool: 'stepNumber',
          color: activeColor,
          strokeWidth,
          startX: x,
          startY: y,
          endX: x,
          endY: y,
          points: [],
          stepNumber: nextNum,
        };
        commitAnnotations([...annotations, item]);
        if (customStepNext !== null) {
          customStepNext = nextNum + 1;
        }
        selectedAnnId = item.id;
        return;
      }

      // Start drawing vector/redaction/spotlight/ruler item
      const usesVectorShadow =
        activeTool === 'rect' ||
        activeTool === 'ellipse' ||
        activeTool === 'arrow' ||
        activeTool === 'curvedArrow' ||
        activeTool === 'line' ||
        activeTool === 'pen';
      draftItem = {
        id: `ann_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        tool: activeTool,
        color: activeColor,
        strokeWidth,
        startX: x,
        startY: y,
        endX: x,
        endY: y,
        points: activeTool === 'pen' || activeTool === 'highlight' ? [{ x, y }] : [],
        filled: activeTool === 'rect' || activeTool === 'ellipse' ? shapeFilled : undefined,
        shadow: usesVectorShadow ? annotationShadow : undefined,
        mosaicBlockSize: activeTool === 'mosaic' ? redactionStrength : undefined,
        blurRadius:
          activeTool === 'blur' ? Math.max(4, Math.round(redactionStrength * 0.75)) : undefined,
      };
      return;
    }
  }

  function processMouseMove(x: number, y: number, shiftKey: boolean): void {
    cursorX = x;
    cursorY = y;
    if (settings.showMagnifier && (!selection || selecting || isEyedropper)) {
      sampleColorAt(x, y);
    }

    if (selecting) {
      if (spaceHeld && selection) {
        const dx = x - spaceLastPtr.x;
        const dy = y - spaceLastPtr.y;
        spaceLastPtr = { x, y };
        const nx = Math.max(0, Math.min(viewportW - selection.width, selection.x + dx));
        const ny = Math.max(0, Math.min(viewportH - selection.height, selection.y + dy));
        const appliedDx = nx - selection.x;
        const appliedDy = ny - selection.y;
        selectOrigin = {
          x: selectOrigin.x + appliedDx,
          y: selectOrigin.y + appliedDy,
        };
        selection = {
          x: Math.round(nx),
          y: Math.round(ny),
          width: selection.width,
          height: selection.height,
        };
        return;
      }
      selection = applyAspectConstraint(selectOrigin.x, selectOrigin.y, x, y);
      return;
    }

    if (resizingEdge && resizeStartRect) {
      const dx = x - resizeStartPtr.x;
      const dy = y - resizeStartPtr.y;
      const r = resizeStartRect;
      let left = r.x;
      let top = r.y;
      let right = r.x + r.width;
      let bottom = r.y + r.height;

      if (resizingEdge === 'move') {
        const nx = Math.max(0, Math.min(viewportW - r.width, r.x + dx));
        const ny = Math.max(0, Math.min(viewportH - r.height, r.y + dy));
        selection = { x: Math.round(nx), y: Math.round(ny), width: r.width, height: r.height };
        return;
      }
      if (resizingEdge.includes('w')) left = Math.min(right - 16, r.x + dx);
      if (resizingEdge.includes('e')) right = Math.max(left + 16, r.x + r.width + dx);
      if (resizingEdge.includes('n')) top = Math.min(bottom - 16, r.y + dy);
      if (resizingEdge.includes('s')) bottom = Math.max(top + 16, r.y + r.height + dy);

      let nextW = Math.max(16, Math.round(Math.min(viewportW, right) - Math.max(0, left)));
      let nextH = Math.max(16, Math.round(Math.min(viewportH, bottom) - Math.max(0, top)));

      // Enforce aspect ratio lock on corner resize handles
      const isCorner = resizingEdge.length === 2;
      const lockedRatio = isCorner ? aspectRatioPresetToNumber(aspectRatio) : null;
      if (lockedRatio !== null) {
        nextH = Math.max(16, Math.round(nextW / lockedRatio));
        if (resizingEdge.includes('n')) {
          top = Math.max(0, bottom - nextH);
          nextH = Math.max(16, Math.round(bottom - top));
          nextW = Math.max(16, Math.round(nextH * lockedRatio));
        }
        if (resizingEdge.includes('w')) {
          left = Math.max(0, right - nextW);
        }
      }

      selection = {
        x: Math.max(0, Math.min(viewportW - 16, Math.round(left))),
        y: Math.max(0, Math.min(viewportH - 16, Math.round(top))),
        width: Math.min(viewportW - Math.max(0, Math.round(left)), nextW),
        height: Math.min(viewportH - Math.max(0, Math.round(top)), nextH),
      };
      return;
    }

    if (draftItem) {
      if (draftItem.tool === 'pen' || draftItem.tool === 'highlight') {
        draftItem = {
          ...draftItem,
          endX: x,
          endY: y,
          points: [...draftItem.points, { x, y }],
        };
      } else {
        const constrained = constrainPointWithShift(
          draftItem.tool,
          { x: draftItem.startX, y: draftItem.startY },
          { x, y },
          shiftKey
        );
        draftItem = { ...draftItem, endX: constrained.x, endY: constrained.y };
      }
      return;
    }

    if (dragAnnMode !== 'none' && selectedAnnId) {
      const dx = x - dragAnnPrev.x;
      const dy = y - dragAnnPrev.y;
      if (dx === 0 && dy === 0) {
        return;
      }
      dragAnnPrev = { x, y };
      dragAnnDirty = true;
      annotations = annotations.map((it) => {
        if (it.id !== selectedAnnId) return it;
        if (dragAnnMode === 'move') return moveAnnotation(it, dx, dy);
        if (dragAnnHandle) return resizeAnnotationHandle(it, dragAnnHandle, x, y);
        return it;
      });
      return;
    }

    if (!selection && !isEyedropper) {
      hoveredSnapRect = findSnapCandidate(x, y);
    }
  }

  function handleMouseMove(e: MouseEvent): void {
    pendingMoveSample = { x: e.clientX, y: e.clientY, shiftKey: e.shiftKey };
    if (pendingMoveRaf === null) {
      pendingMoveRaf = requestAnimationFrame(() => {
        pendingMoveRaf = null;
        if (pendingMoveSample) {
          const s = pendingMoveSample;
          pendingMoveSample = null;
          processMouseMove(s.x, s.y, s.shiftKey);
        }
      });
    }
  }

  function handleMouseUp(): void {
    flushPendingMouseMove();
    spaceHeld = false;
    if (selecting) {
      selecting = false;
      if (!selection || (selection.width < 8 && selection.height < 8)) {
        if (hoveredSnapRect) {
          selection = { ...hoveredSnapRect };
          selectedWindowId = hoveredWindowId;
        } else {
          selection = null;
          selectedWindowId = null;
        }
      } else {
        selectedWindowId = null;
      }
      // Auto-trigger lightweight non-recording modes right after dragging region.
      // Video recording (`record_region`) and GIF recording (`gif_region`) ALWAYS wait for explicit
      // user confirmation via the floating confirm bar (never auto-start on mouse-up!).
      if (selection && session) {
        if (session.mode === 'ocr') {
          void finalizeAction('ocr');
        } else if (session.mode === 'ocr_silent') {
          void finalizeAction('ocr_silent');
        } else if (session.mode === 'qr_scan') {
          void handleScanQr();
        } else if (session.mode === 'scroll') {
          void handleStartScroll();
        }
      }
      return;
    }

    if (resizingEdge) {
      resizingEdge = null;
      resizeStartRect = null;
      return;
    }

    if (draftItem) {
      const b = getAnnotationBounds(draftItem);
      if (b.width >= 3 || b.height >= 3 || draftItem.points.length > 1) {
        commitAnnotations([...annotations, draftItem]);
        selectedAnnId = draftItem.id;
      }
      draftItem = null;
      return;
    }

    if (dragAnnMode !== 'none') {
      const shouldCommit = dragAnnDirty;
      dragAnnMode = 'none';
      dragAnnHandle = null;
      dragAnnDirty = false;
      if (shouldCommit) {
        commitAnnotations(annotations);
      }
    }
  }

  function startResize(edge: ResizeEdge, e: MouseEvent): void {
    if (!selection) return;
    if (textDraft) commitTextDraft();
    flushPendingMouseMove();
    e.stopPropagation();
    resizingEdge = edge;
    resizeStartPtr = { x: e.clientX, y: e.clientY };
    resizeStartRect = { ...selection };
  }

  function handleContextMenu(e: MouseEvent): void {
    e.preventDefault();
    flushPendingMouseMove();
    if (qrOverlay) {
      qrOverlay = null;
      return;
    }
    if (showBeautifyPanel) {
      showBeautifyPanel = false;
      return;
    }
    if (textDraft) {
      cancelTextDraft();
      return;
    }
    if (selecting) {
      selecting = false;
      selection = null;
      void cancelCapture();
      return;
    }
    if (
      !selection ||
      !isInsideSelection(e.clientX, e.clientY) ||
      settings.rightClickExitsCapture ||
      session?.mode === 're_annotate' ||
      isEyedropper
    ) {
      void cancelCapture();
      return;
    }
    selection = null;
    selectedAnnId = null;
    showBeautifyPanel = false;
    qrOverlay = null;
    resetAnnotations([]);
    showNotice('已取消选区 · 再次右键退出截图');
  }

  async function requireProPreservingCapture(feature: ProFeatureKey): Promise<boolean> {
    if (isPro) return true;
    // Non-destructive paywall: NEVER cancel capture or wipe annotations!
    await openPaywall(feature, true);
    showNotice('当前截图标注已保留，开通专业版或 7 天免费体验后即可继续');
    return false;
  }

  let toolStyleSaveSeq = 0;
  let pendingToolStyleSaves = 0;

  function persistToolStyle(
    tool: AnnotationToolId,
    patch: { color?: string; strokeWidth?: number; backgroundColor?: string }
  ): void {
    if (tool === 'select') return;
    const nextLocalStyles = updateToolStyleMap(settings.toolStyles, tool, patch);
    settings = { ...settings, toolStyles: nextLocalStyles };
    const seq = ++toolStyleSaveSeq;
    pendingToolStyleSaves += 1;
    void (async () => {
      try {
        const latest = await getAppSettings();
        if (seq !== toolStyleSaveSeq) return;
        const mergedStyles = updateToolStyleMap(
          { ...latest.toolStyles, ...nextLocalStyles },
          tool,
          patch
        );
        const saved = await saveAppSettings({
          ...latest,
          toolStyles: mergedStyles,
        });
        if (seq === toolStyleSaveSeq) {
          settings = saved;
        }
      } catch {
        // Non-fatal persistence failure during overlay capture
      } finally {
        pendingToolStyleSaves = Math.max(0, pendingToolStyleSaves - 1);
      }
    })();
  }

  async function handleSelectTool(tool: AnnotationToolId): Promise<void> {
    if (textDraft && tool !== 'text') {
      commitTextDraft();
    }
    if (tool === 'text' && textDraft) {
      textAreaEl?.focus();
      return;
    }
    // Manual MOSAIC and BLUR are permanently FREE!
    if (tool === 'spotlight') {
      const ok = await requireProPreservingCapture('advanced_annotation');
      if (!ok) return;
    }
    activeTool = tool;
    const preset = resolveToolStyle(tool, settings.toolStyles);
    activeColor = preset.color;
    strokeWidth = preset.strokeWidth;
    if (tool === 'text') {
      activeTextBg = normalizeTextBackgroundColor(preset.backgroundColor);
      void focusOverlayWindow();
      showNotice('文字标注模式：在选区内点击即可输入（Enter 确认 · Shift+Enter 换行）');
    } else if (tool === 'curvedArrow') {
      showNotice('弯曲弧线箭头：拖拽绘制后切换选择模式拖动橙色中点即可自由弯曲弧度');
    } else if (tool === 'redact') {
      showNotice('免费纯色遮挡条：不可逆纯色遮盖密码、密钥与隐私文本');
    } else if (tool === 'eraser') {
      showNotice('智能擦除：拖拽框选抹除原文字（自动吸取周围背景色），再按 T 键即可原地改字');
    } else if (tool === 'callout') {
      void focusOverlayWindow();
      showNotice('指向气泡注释：点击选区任意位置输入文字（可拖拽气泡尖角指向目标）');
    } else if (tool === 'sticker') {
      showNotice(`印章贴纸 (${activeSticker})：在选区内单击即可快速盖章`);
    } else if (tool === 'loupe') {
      showNotice('2× 局部放大镜：拖拽绘制圆形细节放大镜（按住 Shift 锁定正圆）');
    }
  }

  function handleDuplicateSelected(): void {
    if (!selectedAnnId) return;
    const target = annotations.find((it) => it.id === selectedAnnId);
    if (!target) return;
    const copy = duplicateAnnotation(target);
    commitAnnotations([...annotations, copy]);
    selectedAnnId = copy.id;
    showNotice('已复制选中标注副本 (Ctrl+D)');
  }

  function handleBringToFront(): void {
    if (!selectedAnnId) return;
    commitAnnotations(bringAnnotationToFront(annotations, selectedAnnId));
  }

  function handleSendToBack(): void {
    if (!selectedAnnId) return;
    commitAnnotations(sendAnnotationToBack(annotations, selectedAnnId));
  }

  async function handleOpenStandaloneAnnotator(): Promise<void> {
    if (actionBusy) return;
    if (textDraft) commitTextDraft();
    try {
      await openStandaloneAnnotator();
    } catch (err) {
      showNotice(`打开独立标注工作室失败：${String(err)}`);
    }
  }

  function handleToggleShadow(): void {
    annotationShadow = !annotationShadow;
    if (!textDraft && selectedAnnId && activeTool === 'select' && selectedShadowAnnotation) {
      commitAnnotations(
        annotations.map((it) =>
          it.id === selectedAnnId ? { ...it, shadow: annotationShadow } : it
        )
      );
    }
    showNotice(annotationShadow ? '已开启标注柔和投影' : '已关闭标注柔和投影');
  }

  function handleChangeRedactionStrength(strength: number): void {
    const clamped = Math.max(6, Math.min(28, Math.round(strength)));
    redactionStrength = clamped;
    if (!textDraft && selectedAnnId && activeTool === 'select' && selectedRedactionAnnotation) {
      commitAnnotations(
        annotations.map((it) =>
          it.id === selectedAnnId
            ? it.tool === 'mosaic'
              ? { ...it, mosaicBlockSize: clamped }
              : { ...it, blurRadius: Math.max(4, Math.round(clamped * 0.75)) }
            : it
        )
      );
    }
  }

  function handleChangeStepNextNumber(nextNum: number): void {
    customStepNext = Math.max(1, Math.min(99, Math.round(nextNum)));
  }

  function toggleCrosshairGuides(): void {
    const nextVal = !settings.showCrosshairGuides;
    const nextSettings = { ...settings, showCrosshairGuides: nextVal };
    settings = nextSettings;
    void saveAppSettings(nextSettings).catch(() => {});
    showNotice(nextVal ? '已开启全屏十字准星引导线 (X)' : '已隐藏全屏十字准星引导线 (X)');
  }

  function openSizePopover(): void {
    if (!selection) return;
    if (!showSizePopover) {
      customWidthInput = String(dimPillSizePx.w);
      customHeightInput = String(dimPillSizePx.h);
    }
    showSizePopover = !showSizePopover;
  }

  function applyCustomSelectionSize(targetPxW: number, targetPxH: number): void {
    if (!selection) return;
    const safeDpr = dpr > 0 ? dpr : 1;
    const clampedPxW = Math.max(16, Math.min(Math.round(viewportW * safeDpr), Math.round(targetPxW)));
    const clampedPxH = Math.max(16, Math.min(Math.round(viewportH * safeDpr), Math.round(targetPxH)));
    const cssW = Math.max(16, Math.min(viewportW, Math.round(clampedPxW / safeDpr)));
    const cssH = Math.max(16, Math.min(viewportH, Math.round(clampedPxH / safeDpr)));
    const cx = selection.x + selection.width / 2;
    const cy = selection.y + selection.height / 2;
    const nx = Math.max(0, Math.min(viewportW - cssW, Math.round(cx - cssW / 2)));
    const ny = Math.max(0, Math.min(viewportH - cssH, Math.round(cy - cssH / 2)));
    aspectRatio = 'free';
    selection = { x: nx, y: ny, width: cssW, height: cssH };
    showSizePopover = false;
    showNotice(`选区已精确设为 ${clampedPxW} × ${clampedPxH} px`);
  }

  function handleApplyCustomSizeForm(): void {
    const w = Number(customWidthInput);
    const h = Number(customHeightInput);
    if (!Number.isFinite(w) || !Number.isFinite(h) || w < 16 || h < 16) {
      showNotice('请输入有效的像素尺寸（最小 16 × 16）');
      return;
    }
    applyCustomSelectionSize(w, h);
  }

  function applyLastCaptureRegion(): void {
    const saved = effectiveLastRegion?.region;
    if (!saved || saved.width < 8 || saved.height < 8) {
      showNotice('暂无可恢复的上次截图选区');
      return;
    }
    const safeDpr = dpr > 0 ? dpr : 1;
    const cssW = Math.max(16, Math.min(viewportW, Math.round(saved.width / safeDpr)));
    const cssH = Math.max(16, Math.min(viewportH, Math.round(saved.height / safeDpr)));
    const nx = Math.max(0, Math.min(viewportW - cssW, Math.round(saved.x / safeDpr)));
    const ny = Math.max(0, Math.min(viewportH - cssH, Math.round(saved.y / safeDpr)));
    aspectRatio = 'free';
    selection = { x: nx, y: ny, width: cssW, height: cssH };
    showSizePopover = false;
    showNotice(`已恢复上次选区 (${saved.width} × ${saved.height} px)`);
  }

  function translateAnnotationsToCropLocal(
    items: AnnotationItem[],
    sel: RectArea,
    scaleX: number,
    scaleY: number
  ): AnnotationItem[] {
    const sx = scaleX > 0 ? scaleX : 1;
    const sy = scaleY > 0 ? scaleY : 1;
    return items.map((it) => ({
      ...it,
      strokeWidth: Math.max(1, Math.round(it.strokeWidth * sx)),
      fontSize: it.fontSize ? Math.max(10, Math.round(it.fontSize * sx)) : undefined,
      mosaicBlockSize: it.mosaicBlockSize
        ? Math.max(4, Math.round(it.mosaicBlockSize * sx))
        : undefined,
      blurRadius: it.blurRadius ? Math.max(2, Math.round(it.blurRadius * sx)) : undefined,
      startX: (it.startX - sel.x) * sx,
      startY: (it.startY - sel.y) * sy,
      endX: (it.endX - sel.x) * sx,
      endY: (it.endY - sel.y) * sy,
      controlX: typeof it.controlX === 'number' ? (it.controlX - sel.x) * sx : undefined,
      controlY: typeof it.controlY === 'number' ? (it.controlY - sel.y) * sy : undefined,
      points: it.points.map((pt) => ({
        x: (pt.x - sel.x) * sx,
        y: (pt.y - sel.y) * sy,
      })),
    }));
  }

  const DOCK_MODES: Array<{ mode: CaptureMode; icon: string; label: string }> = [
    { mode: 'standard', icon: '⬚', label: '区域截图' },
    { mode: 'window_pick', icon: '🪟', label: '单窗口抓取' },
    { mode: 'scroll', icon: '↕', label: '滚动长图' },
    { mode: 'record_region', icon: '⏺', label: '区域录屏' },
    { mode: 'gif_region', icon: '🎞', label: '录制 GIF' },
    { mode: 'ocr', icon: '🔤', label: '区域识字' },
  ];

  const TIMER_DELAYS: readonly SelfTimerDelaySecs[] = [3, 5, 10];

  async function handleDockSwitchMode(nextMode: CaptureMode): Promise<void> {
    if (!session || actionBusy || timerRunning) return;
    if (textDraft) commitTextDraft();
    const currentEffective =
      session.mode === 'record_fullscreen' ? 'record_region' : session.mode;
    if (currentEffective === nextMode && !selection) return;
    try {
      const updated = await setActiveCaptureMode(nextMode);
      if (overlayDisposed) return;
      session = updated ?? { ...session, mode: nextMode };
      const modeName = DOCK_MODES.find((m) => m.mode === nextMode)?.label ?? '当前';
      if (selection) {
        if (nextMode === 'scroll') {
          void handleStartScroll();
          return;
        }
        if (nextMode === 'ocr') {
          void finalizeAction('ocr');
          return;
        }
      }
      if (nextMode === 'window_pick') {
        hoveredSnapRect = findSnapCandidate(cursorX, cursorY);
        showNotice('单窗口抓取：悬停高亮窗口单击选中，支持圆角透明悬浮阴影');
      } else {
        showNotice(`已切换至「${modeName}」模式`);
      }
    } catch (err) {
      showNotice(`切换模式失败：${String(err)}`);
    }
  }

  async function handleTriggerTimedCapture(delaySecs: SelfTimerDelaySecs): Promise<void> {
    if (!session || actionBusy || timerRunning) return;
    if (textDraft) commitTextDraft();
    const region = selection ? computePhysicalRegionForSelection() : null;
    const dispId = session.displayId;
    const targetMode: CaptureMode =
      session.mode === 're_annotate' ? 'standard' : session.mode;

    timerRunning = true;
    timerCountdownSec = delaySecs;
    showNotice(`${delaySecs} 秒延时捕捉已启动：冻结遮罩即将收起，请展开菜单等待自动抓拍`);
    if (timerIntervalHandle) clearInterval(timerIntervalHandle);
    timerIntervalHandle = setInterval(() => {
      if (timerCountdownSec > 1) {
        timerCountdownSec -= 1;
      }
    }, 1000);

    try {
      const res = await startTimedCapture({
        delaySecs,
        region,
        displayId: dispId,
        mode: targetMode,
        autoCopy: false,
      });
      if (res.kind === 'direct_region' && res.actionResponse?.success) {
        playShutterClick(settings.playShutterSound);
      }
    } catch (err) {
      if (!overlayDisposed) {
        showNotice(`延时捕捉未完成：${String(err)}`);
      }
    } finally {
      if (timerIntervalHandle) {
        clearInterval(timerIntervalHandle);
        timerIntervalHandle = null;
      }
      timerRunning = false;
      timerCountdownSec = 0;
    }
  }

  async function handleRepeatPreviousRegion(e?: MouseEvent): Promise<void> {
    if (actionBusy || timerRunning) return;
    if (!effectiveLastRegion) {
      const fetched = await getPreviousCaptureRegion().catch(() => null);
      if (fetched) {
        previousRegionCache = fetched;
      }
    }
    if (!effectiveLastRegion) {
      showNotice('暂无上次截图选区记录，请先完成一次区域截图');
      return;
    }
    if (e?.shiftKey) {
      applyLastCaptureRegion();
      return;
    }
    actionBusy = true;
    try {
      const res = await capturePreviousRegion(true);
      if (res.success) {
        playShutterClick(settings.playShutterSound);
      } else if (res.message) {
        showNotice(res.message);
      }
    } catch (err) {
      showNotice(`复刻上次选区失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  function handleToggleShapeFilled(): void {
    shapeFilled = !shapeFilled;
    if (!textDraft && selectedAnnId && activeTool === 'select') {
      commitAnnotations(
        annotations.map((it) =>
          it.id === selectedAnnId && (it.tool === 'rect' || it.tool === 'ellipse')
            ? { ...it, filled: shapeFilled }
            : it
        )
      );
    }
    showNotice(shapeFilled ? '图形样式：半透明实心填充' : '图形样式：空心边框');
  }

  function handleClearAllAnnotations(): void {
    if (textDraft) cancelTextDraft();
    if (annotations.length === 0) return;
    commitAnnotations([]);
    selectedAnnId = null;
    showNotice('已清空全部标注（Ctrl+Z 可撤销）');
  }

  let historyItemsLoaded = false;

  async function ensureOverlayHistoryLoaded(): Promise<void> {
    if (historyItemsLoaded) return;
    historyItemsLoaded = true;
    try {
      const list = await listHistory();
      if (!overlayDisposed) {
        historyItems = list.filter(
          (item) => item.kind === 'screenshot' || item.kind === 'long_screenshot'
        );
      }
    } catch {
      // Non-fatal
    }
  }

  async function stepCaptureHistory(delta: -1 | 1): Promise<void> {
    if (steppingHistory || actionBusy) return;
    steppingHistory = true;
    try {
      await ensureOverlayHistoryLoaded();
      if (overlayDisposed) return;
      if (historyItems.length === 0) {
        showNotice('暂无可回溯的历史截图记录');
        return;
      }
      const nextIdx =
        historyCursor < 0
          ? delta < 0
            ? 0
            : -1
          : historyCursor - delta;
      if (nextIdx < 0 || nextIdx >= historyItems.length) {
        showNotice(nextIdx < 0 ? '已是最新一张截图' : '已到达最早一条历史截图');
        return;
      }
      const target = historyItems[nextIdx];
      if (!target) return;
      const nextSession = await loadHistoryFrameIntoOverlay(target.id);
      if (overlayDisposed) return;
      historyCursor = nextIdx;
      if (nextSession && nextSession.sessionId !== session?.sessionId) {
        loadSessionFrame(nextSession);
      }
      showNotice(`历史回溯 ${nextIdx + 1}/${historyItems.length} · ${target.title}`);
    } catch (err) {
      showNotice(`载入历史截图失败：${String(err)}`);
    } finally {
      steppingHistory = false;
    }
  }

  function handleSelectTextBg(bg: string): void {
    const normalized = normalizeTextBackgroundColor(bg);
    activeTextBg = normalized;
    persistToolStyle('text', { backgroundColor: normalized });
    if (!textDraft && selectedAnnId && activeTool === 'select' && selectedTextAnnotation) {
      commitAnnotations(
        annotations.map((it) =>
          it.id === selectedAnnId && it.tool === 'text'
            ? { ...it, backgroundColor: normalized }
            : it
        )
      );
    }
  }

  function handleSelectColor(color: string): void {
    activeColor = color;
    persistToolStyle(activeTool, { color });
    if (!textDraft && selectedAnnId && activeTool === 'select') {
      commitAnnotations(
        annotations.map((it) => (it.id === selectedAnnId ? { ...it, color } : it))
      );
    }
  }

  function handleSelectStroke(w: number): void {
    strokeWidth = w;
    persistToolStyle(activeTool, { strokeWidth: w });
    if (!textDraft && selectedAnnId && activeTool === 'select') {
      commitAnnotations(
        annotations.map((it) =>
          it.id === selectedAnnId
            ? it.tool === 'text'
              ? { ...it, strokeWidth: w, fontSize: computeTextFontSize(w) }
              : { ...it, strokeWidth: w }
            : it
        )
      );
    }
  }

  function handleSelectAspectRatio(ratio: AspectRatioPreset): void {
    aspectRatio = ratio;
    const targetRatio = aspectRatioPresetToNumber(ratio);
    if (selection && targetRatio !== null) {
      selection = applyAspectRatioToRect(selection, targetRatio, viewportW, viewportH);
    }
  }

  /**
   * Returns display-local physical pixel coordinates inside the captured monitor frame
   * (matches `capture_display_region(display_id, region)` on both primary & secondary monitors).
   */
  function computePhysicalRegionForSelection(): RectArea {
    if (!selection) {
      return { x: 0, y: 0, width: 1, height: 1 };
    }
    if (baseCanvas && frameLoaded) {
      const m = computeExportCropMapping(
        baseCanvas.width,
        baseCanvas.height,
        selection,
        dpr,
        imageStageRect
      );
      return {
        x: m.sx,
        y: m.sy,
        width: m.sw,
        height: m.sh,
      };
    }
    return {
      x: Math.round(selection.x * dpr),
      y: Math.round(selection.y * dpr),
      width: Math.max(1, Math.round(selection.width * dpr)),
      height: Math.max(1, Math.round(selection.height * dpr)),
    };
  }

  async function finalizeAction(
    action: 'copy' | 'save' | 'pin' | 'dock' | 'ocr' | 'ocr_silent' | 'qr'
  ): Promise<void> {
    if (!selection || actionBusy) return;
    if (textDraft) commitTextDraft();
    if (action === 'ocr' || action === 'ocr_silent') {
      const ok = await requireProPreservingCapture('offline_ocr');
      if (!ok) return;
    }
    beginOverlayAction(action);
    try {
      let targetPath: string | undefined = undefined;
      if (action === 'save') {
        const useBeautify = showBeautifyPanel && isPro;
        const ext = useBeautify ? 'png' : settings.exportFormat === 'jpeg' ? 'jpg' : settings.exportFormat;
        const baseName = previewFilenameTemplate(settings.filenameTemplate, useBeautify ? 'beautify' : 'shot');
        const picked = await resolveSaveTargetPath(
          settings.autoSaveToDownloadDir,
          baseName,
          ext,
          `${ext.toUpperCase()} 图片`
        );
        if (picked === null) {
          return;
        }
        targetPath = picked;
      }

      const cropRect = computePhysicalRegionForSelection();
      const pixelRect: RectArea = {
        x: Math.round(selection.x * dpr),
        y: Math.round(selection.y * dpr),
        width: cropRect.width,
        height: cropRect.height,
      };
      const snapSessionId = session?.sessionId ?? null;
      const snapBaseFrameId = session?.frameId ?? null;
      const snapMode = session?.mode ?? 'standard';
      const snapWinId = selectedWindowId;
      const snapSelection = { ...selection };
      const snapAnnotations = annotations.map((it) => ({ ...it, points: [...it.points] }));
      const snapScaleX = cropRect.width / Math.max(1, snapSelection.width);
      const snapScaleY = cropRect.height / Math.max(1, snapSelection.height);

      const useBeautify = showBeautifyPanel && isPro;
      const canvasWatermark: WatermarkConfig | undefined =
        action !== 'ocr' &&
        action !== 'ocr_silent' &&
        action !== 'qr' &&
        useBeautify &&
        beautifyConfig.watermark.enabled &&
        beautifyConfig.watermark.text.trim().length > 0
          ? beautifyConfig.watermark
          : undefined;
      const beautifyPayload: BeautifyConfig | undefined = useBeautify
        ? {
            ...beautifyConfig,
            enabled: true,
            // Real CJK+Latin watermark text is rendered directly via Canvas2D before Rust beautify framing
            watermark: { ...beautifyConfig.watermark, enabled: false },
          }
        : undefined;

      let res;
      if (
        snapMode === 'window_pick' &&
        isolatedWindowShadow &&
        snapAnnotations.length === 0 &&
        !useBeautify &&
        (action === 'copy' || action === 'save' || action === 'pin' || action === 'dock')
      ) {
        res = await captureIsolatedWindow({
          windowId: snapWinId,
          frameId: snapBaseFrameId,
          cropRect,
          action,
          isolatedShadow: true,
          cornerRadiusPx: 12,
          targetPath: targetPath ?? null,
        });
      } else if (annotations.length === 0 && !canvasWatermark && session?.frameId) {
        // Zero-IPC fast path: crop directly inside Rust RAM store (<1ms, zero pixel transfer!)
        res = await completeCaptureRegionAction({
          frameId: session.frameId,
          cropRect,
          action,
          rect: pixelRect,
          beautify: beautifyPayload,
          targetPath,
        });
      } else {
        if (!baseCanvas) {
          throw new Error('截图画布未就绪，请重试');
        }
        // Raw RGBA binary IPC fast path (zero slow canvas.toBlob PNG encode, zero JSON Array.from!)
        const exported = exportAnnotatedSelectionRgba(
          baseCanvas,
          selection,
          annotations,
          dpr,
          imageStageRect,
          canvasWatermark
        );
        res = await completeCaptureActionBinary({
          action,
          bytes: exported.rgba,
          pixelFormat: 'rgba',
          width: exported.width,
          height: exported.height,
          rect: pixelRect,
          beautify: beautifyPayload,
          targetPath,
        });
      }

      if (res.success) {
        previousRegionCache = {
          region: cropRect,
          displayId: session?.displayId ?? 0,
        };
        if (
          (action === 'copy' || action === 'save' || action === 'pin') &&
          (snapAnnotations.length > 0 || useBeautify) &&
          snapBaseFrameId
        ) {
          const localAnns = translateAnnotationsToCropLocal(
            snapAnnotations,
            snapSelection,
            snapScaleX,
            snapScaleY
          );
          void saveAnnotationProjectSidecar({
            sourceSessionId: snapSessionId,
            quickAccessFrameId: res.frameId ?? null,
            savedPath: res.savedPath ?? targetPath ?? null,
            baseFrameId: snapBaseFrameId,
            baseCropRect: cropRect,
            canvasWidth: cropRect.width,
            canvasHeight: cropRect.height,
            annotations: localAnns,
            beautify: useBeautify ? beautifyConfig : null,
            showBeautifyPanel: useBeautify,
          }).catch(() => {});
        }
      }

      if (res.success && (action === 'copy' || action === 'save')) {
        playShutterClick(settings.playShutterSound);
      } else if (!res.success && res.message) {
        showNotice(res.message);
      }
    } catch (err) {
      showNotice(String(err));
    } finally {
      endOverlayAction();
    }
  }

  async function handleUploadCapture(): Promise<void> {
    if (!selection || actionBusy || uploading) return;
    if (textDraft) commitTextDraft();
    const ok = await requireProPreservingCapture('cloud_upload');
    if (!ok) return;
    if (!settings.imageUpload?.enabled || settings.imageUpload.provider === 'none') {
      showNotice('请先在主窗口「设置中心 → 云端图床」启用并保存您的图床配置');
      return;
    }
    uploading = true;
    actionBusy = true;
    try {
      const useBeautify = showBeautifyPanel && isPro;
      const canvasWatermark: WatermarkConfig | undefined =
        useBeautify &&
        beautifyConfig.watermark.enabled &&
        beautifyConfig.watermark.text.trim().length > 0
          ? beautifyConfig.watermark
          : undefined;
      const beautifyPayload: BeautifyConfig | undefined = useBeautify
        ? {
            ...beautifyConfig,
            enabled: true,
            watermark: { ...beautifyConfig.watermark, enabled: false },
          }
        : undefined;
      if (annotations.length === 0 && !beautifyPayload && !canvasWatermark && session?.frameId) {
        await uploadCaptureRegion(session.frameId, computePhysicalRegionForSelection());
      } else {
        if (!baseCanvas) {
          throw new Error('截图画布未就绪，请重试');
        }
        const exported = exportAnnotatedSelectionRgba(
          baseCanvas,
          selection,
          annotations,
          dpr,
          imageStageRect,
          canvasWatermark
        );
        await uploadCaptureBinary({
          bytes: exported.rgba,
          pixelFormat: 'rgba',
          width: exported.width,
          height: exported.height,
          beautify: beautifyPayload,
        });
      }
      playShutterClick(settings.playShutterSound);
    } catch (err) {
      showNotice(`上传图床失败：${String(err)}`);
    } finally {
      uploading = false;
      actionBusy = false;
    }
  }

  async function handleSmartRedact(): Promise<void> {
    if (!selection || !session || redacting || actionBusy) return;
    if (textDraft) commitTextDraft();
    const reqSessionId = session.sessionId;
    const reqSelection = { ...selection };
    const ok = await requireProPreservingCapture('offline_ocr');
    if (!ok || overlayDisposed || session?.sessionId !== reqSessionId || !selection) return;
    redacting = true;
    actionBusy = true;
    try {
      let matches;
      if (annotations.length === 0 && session?.frameId) {
        matches = await runSmartAutoRedactRegion(session.frameId, computePhysicalRegionForSelection());
      } else {
        if (!baseCanvas) throw new Error('截图画布未就绪');
        const exported = exportAnnotatedSelectionRgba(
          baseCanvas,
          reqSelection,
          annotations,
          dpr,
          imageStageRect
        );
        matches = await runSmartAutoRedactBinary(exported.rgba, 'rgba', exported.width, exported.height);
      }
      if (overlayDisposed || session?.sessionId !== reqSessionId || !selection) return;
      if (matches.length === 0) {
        showNotice('未检测到手机号、身份证、银行卡、金额或密钥等敏感信息');
        return;
      }
      const mapping = baseCanvas
        ? computeExportCropMapping(baseCanvas.width, baseCanvas.height, reqSelection, dpr, imageStageRect)
        : {
            sx: 0,
            sy: 0,
            sw: reqSelection.width,
            sh: reqSelection.height,
            outW: reqSelection.width,
            outH: reqSelection.height,
            pxPerCssX: dpr,
            pxPerCssY: dpr,
          };
      const cropOriginCssX = imageStageRect.x + mapping.sx / mapping.pxPerCssX;
      const cropOriginCssY = imageStageRect.y + mapping.sy / mapping.pxPerCssY;
      const added: AnnotationItem[] = matches.map((m, idx) => ({
        id: `pii_${Date.now()}_${idx}`,
        tool: 'mosaic',
        color: '#000000',
        strokeWidth: 5,
        startX: cropOriginCssX + m.rect.x / mapping.pxPerCssX,
        startY: cropOriginCssY + m.rect.y / mapping.pxPerCssY,
        endX: cropOriginCssX + (m.rect.x + m.rect.width) / mapping.pxPerCssX,
        endY: cropOriginCssY + (m.rect.y + m.rect.height) / mapping.pxPerCssY,
        points: [],
        mosaicBlockSize: 12,
      }));
      commitAnnotations([...annotations, ...added]);
      showNotice(`离线智能脱敏已自动打码 ${matches.length} 处敏感信息（支持撤销与微调）`);
    } catch (err) {
      showNotice(`智能脱敏失败：${String(err)}`);
    } finally {
      redacting = false;
      actionBusy = false;
    }
  }

  async function handleScanQr(): Promise<void> {
    if (!selection || !session || scanningQr || actionBusy) return;
    if (textDraft) commitTextDraft();
    const reqSessionId = session.sessionId;
    const reqSelection = { ...selection };
    scanningQr = true;
    actionBusy = true;
    try {
      let res;
      if (annotations.length === 0 && session?.frameId) {
        res = await scanQrOnRegion(session.frameId, computePhysicalRegionForSelection());
      } else {
        if (!baseCanvas) throw new Error('截图画布未就绪');
        const exported = exportAnnotatedSelectionRgba(
          baseCanvas,
          reqSelection,
          annotations,
          dpr,
          imageStageRect
        );
        res = await scanQrOnBinary(exported.rgba, 'rgba', exported.width, exported.height);
      }
      if (overlayDisposed || session?.sessionId !== reqSessionId || !selection) return;
      if (res.items.length > 0) {
        qrOverlay = res;
      } else {
        showNotice('选区内未检测到可解码的二维码');
      }
    } catch (err) {
      showNotice(`扫码失败：${String(err)}`);
    } finally {
      scanningQr = false;
      actionBusy = false;
    }
  }

  async function handleStartScroll(): Promise<void> {
    if (!selection || !session || actionBusy) return;
    if (textDraft) commitTextDraft();
    const ok = await requireProPreservingCapture('long_screenshot');
    if (!ok || overlayDisposed || !selection || !session) return;
    actionBusy = true;
    try {
      const region = computePhysicalRegionForSelection();
      const dispId = session.displayId;
      await cancelCapture();
      await startScrollCapture(region, dispId, true);
    } catch (err) {
      showNotice(`启动滚动长截图失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  async function handleStartGif(): Promise<void> {
    if (!selection || !session || actionBusy) return;
    if (textDraft) commitTextDraft();
    const ok = await requireProPreservingCapture('screen_record');
    if (!ok || overlayDisposed || !selection || !session) return;
    actionBusy = true;
    try {
      const region = computePhysicalRegionForSelection();
      const dispId = session.displayId;
      await cancelCapture();
      await startGifRecording(region, dispId);
    } catch (err) {
      showNotice(`启动区域 GIF 录制失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  function getFullDisplayPhysicalRect(): RectArea {
    const w =
      baseCanvas && frameLoaded
        ? baseCanvas.width
        : session?.screenWidthPx || Math.max(1, Math.round(viewportW * dpr));
    const h =
      baseCanvas && frameLoaded
        ? baseCanvas.height
        : session?.screenHeightPx || Math.max(1, Math.round(viewportH * dpr));
    return { x: 0, y: 0, width: Math.max(1, w), height: Math.max(1, h) };
  }

  async function handleFullscreenCaptureAction(action: 'copy' | 'pin'): Promise<void> {
    if (!session || actionBusy) return;
    beginOverlayAction(action);
    try {
      const fullRect = getFullDisplayPhysicalRect();
      const res = await completeCaptureRegionAction({
        frameId: session.frameId,
        cropRect: fullRect,
        action,
        rect: fullRect,
      });
      if (res.success && action === 'copy') {
        playShutterClick(settings.playShutterSound);
      } else if (!res.success && res.message) {
        showNotice(res.message);
      }
    } catch (err) {
      showNotice(String(err));
    } finally {
      endOverlayAction();
    }
  }

  function handleFullscreenAnnotate(): void {
    selecting = false;
    hoveredSnapRect = null;
    selection = { ...imageStageRect };
  }

  async function handleFullscreenScroll(): Promise<void> {
    if (!session || actionBusy) return;
    const ok = await requireProPreservingCapture('long_screenshot');
    if (!ok) return;
    actionBusy = true;
    try {
      const region = getFullDisplayPhysicalRect();
      const dispId = session.displayId;
      await cancelCapture();
      await startScrollCapture(region, dispId, true);
    } catch (err) {
      showNotice(`启动全屏滚动长截图失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  async function handleStartRecord(): Promise<void> {
    if (!selection || !session || actionBusy) return;
    if (textDraft) commitTextDraft();
    const ok = await requireProPreservingCapture('screen_record');
    if (!ok) return;
    actionBusy = true;
    try {
      const region = computePhysicalRegionForSelection();
      const dispId = session.displayId;
      const coversFullDisplay =
        region.x <= 4 &&
        region.y <= 4 &&
        region.width + 8 >= session.screenWidthPx &&
        region.height + 8 >= session.screenHeightPx;
      await cancelCapture();
      await startScreenRecording({
        isRegion: !coversFullDisplay,
        region,
        videoWidth: coversFullDisplay ? settings.recordingWidth : region.width,
        videoHeight: coversFullDisplay ? settings.recordingHeight : region.height,
        frameRate: settings.recordingFps,
        videoBitrate: 8_000_000,
        recordSystemAudio: settings.recordingSystemAudio,
        recordMicrophone: settings.recordingMicrophone,
        microphoneDeviceId: settings.preferredMicDeviceId ?? null,
        showRecordingBorder: settings.showRecordingBorder,
        excludeSelfFromRecording: settings.excludeSelfFromRecording,
        displayId: dispId,
        codecPreset: settings.videoCodecPreset,
        qualityPreset: settings.videoQualityPreset,
        countdownSeconds: settings.recordCountdownSeconds,
      });
    } catch (err) {
      showNotice(`启动区域录屏失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  async function handleSwitchToFullscreenRecord(): Promise<void> {
    if (!session || actionBusy) return;
    const ok = await requireProPreservingCapture('screen_record');
    if (!ok) return;
    actionBusy = true;
    try {
      const dispId = session.displayId;
      const w = session.screenWidthPx;
      const h = session.screenHeightPx;
      await cancelCapture();
      await startScreenRecording({
        isRegion: false,
        region: { x: 0, y: 0, width: w, height: h },
        videoWidth: settings.recordingWidth,
        videoHeight: settings.recordingHeight,
        frameRate: settings.recordingFps,
        videoBitrate: 8_000_000,
        recordSystemAudio: settings.recordingSystemAudio,
        recordMicrophone: settings.recordingMicrophone,
        microphoneDeviceId: settings.preferredMicDeviceId ?? null,
        showRecordingBorder: settings.showRecordingBorder,
        excludeSelfFromRecording: settings.excludeSelfFromRecording,
        displayId: dispId,
        codecPreset: settings.videoCodecPreset,
        qualityPreset: settings.videoQualityPreset,
        countdownSeconds: settings.recordCountdownSeconds,
      });
    } catch (err) {
      showNotice(`启动全屏录屏失败：${String(err)}`);
    } finally {
      actionBusy = false;
    }
  }

  function handleCanvasDoubleClick(e: MouseEvent): void {
    if (!selection || isEyedropper || textDraft) return;
    if (!isInsideSelection(e.clientX, e.clientY)) return;
    // Never auto-start video/GIF recording on double-click; require explicit confirmation button / Enter.
    if (isRecordMode || isGifMode) {
      return;
    }
    if (activeTool !== 'select') return;
    const hit = hitTestAnnotation(annotations, e.clientX, e.clientY, selectedAnnId);
    if (hit) {
      const existing = annotations.find((it) => it.id === hit.itemId);
      if (existing && existing.tool === 'text') {
        e.preventDefault();
        openExistingTextForEdit(existing);
      }
      return;
    }
    e.preventDefault();
    void finalizeAction('copy');
  }

  function handleKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;

    if (textDraft) {
      if (
        ((e.ctrlKey || e.metaKey) && e.key === 'Enter') ||
        (e.key === 'Enter' && !e.shiftKey && !e.altKey)
      ) {
        e.preventDefault();
        commitTextDraft();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        cancelTextDraft();
      }
      return;
    }

    if (isEditableEventTarget(e.target)) {
      if (e.key === 'Escape') {
        e.preventDefault();
        const el = e.target as { blur?: () => void };
        el.blur?.();
        if (showBeautifyPanel) {
          showBeautifyPanel = false;
        }
      }
      return;
    }

    if (e.code === 'Space' && selecting && !textDraft) {
      e.preventDefault();
      if (!spaceHeld) {
        spaceHeld = true;
        spaceLastPtr = { x: cursorX, y: cursorY };
      }
      return;
    }

    if (e.key === 'Escape') {
      e.preventDefault();
      if (draftItem) {
        draftItem = null;
      } else if (showSizePopover) {
        showSizePopover = false;
      } else if (qrOverlay) {
        qrOverlay = null;
      } else if (showBeautifyPanel) {
        showBeautifyPanel = false;
      } else if (activeTool !== 'select' && selection && !isRecordMode) {
        activeTool = 'select';
        showNotice('已返回选择模式（再按一次 Esc 退出截图）');
      } else {
        handleInstantCancelCapture();
      }
      return;
    }

    const k = e.key.toLowerCase();

    if (
      e.key === 'Tab' &&
      !actionBusy &&
      availableDisplays.length > 1 &&
      session &&
      session.mode !== 're_annotate'
    ) {
      e.preventDefault();
      const idx = availableDisplays.findIndex((d) => d.displayId === session?.displayId);
      const nextDisplay = availableDisplays[(idx + 1 + availableDisplays.length) % availableDisplays.length];
      if (nextDisplay) {
        void switchToDisplay(nextDisplay.displayId);
      }
      return;
    }

    if ((e.ctrlKey || e.metaKey) && k === 'a' && !isEyedropper) {
      e.preventDefault();
      selecting = false;
      hoveredSnapRect = null;
      selection = { ...imageStageRect };
      if (isRecordMode) {
        showNotice('已全选当前显示器，请点击「确认开始录屏」或按 Enter 开始录制');
      }
      return;
    }

    if ((e.ctrlKey || e.metaKey) && k === 'c' && selection && !isRecordMode) {
      const selectedText = typeof window !== 'undefined' ? window.getSelection()?.toString() : '';
      if (qrOverlay && selectedText) {
        return;
      }
      e.preventDefault();
      void finalizeAction('copy');
      return;
    }

    if ((e.ctrlKey || e.metaKey) && k === 'z' && !isRecordMode) {
      e.preventDefault();
      if (e.shiftKey) {
        redoAnnotations();
      } else {
        undoAnnotations();
      }
      return;
    }
    if ((e.ctrlKey || e.metaKey) && k === 'y' && !isRecordMode) {
      e.preventDefault();
      redoAnnotations();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && k === 's' && !isRecordMode) {
      e.preventDefault();
      void finalizeAction('save');
      return;
    }
    if ((e.ctrlKey || e.metaKey) && k === 'd' && selection && !isRecordMode && !isEyedropper) {
      e.preventDefault();
      if (selectedAnnId) {
        handleDuplicateSelected();
      } else {
        void finalizeAction('dock');
      }
      return;
    }

    if (e.key === 'Enter') {
      if (isEyedropper) {
        e.preventDefault();
        flushPendingMouseMove();
        pickCurrentEyedropperColor(continuousPick || e.shiftKey);
        return;
      }
      if (isRecordMode) {
        e.preventDefault();
        if (selection) {
          void handleStartRecord();
        } else {
          void handleSwitchToFullscreenRecord();
        }
        return;
      }
      if (isGifMode) {
        e.preventDefault();
        if (selection) {
          void handleStartGif();
        }
        return;
      }
      if (isScrollMode && !selection) {
        e.preventDefault();
        void handleFullscreenScroll();
        return;
      }
      if (!selection && session?.mode === 'standard') {
        e.preventDefault();
        void handleFullscreenCaptureAction('copy');
        return;
      }
      if (selection) {
        e.preventDefault();
        void finalizeAction('copy');
        return;
      }
    }

    if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === 'Delete' || e.key === 'Backspace')) {
      e.preventDefault();
      handleClearAllAnnotations();
      return;
    }

    if ((e.key === 'Delete' || e.key === 'Backspace') && selectedAnnId) {
      e.preventDefault();
      commitAnnotations(annotations.filter((it) => it.id !== selectedAnnId));
      selectedAnnId = null;
      return;
    }

    // 1px / 10px keyboard cursor nudge before selection (or in Eyedropper) via Arrows or W/A/S/D
    if (
      (isEyedropper || !selection) &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      (['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key) ||
        ['w', 'a', 's', 'd'].includes(k))
    ) {
      e.preventDefault();
      flushPendingMouseMove();
      const step = e.shiftKey ? 10 : 1;
      const dx =
        e.key === 'ArrowLeft' || k === 'a' ? -step : e.key === 'ArrowRight' || k === 'd' ? step : 0;
      const dy =
        e.key === 'ArrowUp' || k === 'w' ? -step : e.key === 'ArrowDown' || k === 's' ? step : 0;
      cursorX = Math.max(0, Math.min(viewportW - 1, cursorX + dx));
      cursorY = Math.max(0, Math.min(viewportH - 1, cursorY + dy));
      sampleColorAt(cursorX, cursorY);
      if (!selection && !isEyedropper) {
        hoveredSnapRect = findSnapCandidate(cursorX, cursorY);
      }
      return;
    }

    // Eyedropper format switching shortcuts (F to cycle, 1-4 for HEX / 无# / RGB / HSL)
    if (isEyedropper && !e.ctrlKey && !e.metaKey) {
      if (k === 'f') {
        e.preventDefault();
        cycleEyedropperFormat();
        return;
      }
      if (k === '1') {
        e.preventDefault();
        eyedropperFormat = 'hex';
        return;
      }
      if (k === '2') {
        e.preventDefault();
        eyedropperFormat = 'hex_no_hash';
        return;
      }
      if (k === '3') {
        e.preventDefault();
        eyedropperFormat = 'rgb';
        return;
      }
      if (k === '4') {
        e.preventDefault();
        eyedropperFormat = 'hsl';
        return;
      }
      if (k === '5') {
        e.preventDefault();
        eyedropperFormat = 'tailwind';
        return;
      }
    }

    // Pixel-precision selection adjustment:
    // - Arrows: move selection (1px / Shift 10px)
    // - Ctrl+Arrows: expand/shrink right & bottom edge (1px / Shift 10px)
    // - Alt+Arrows: expand/shrink left & top edge (1px / Shift 10px)
    if (selection && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      const step = e.shiftKey ? 10 : 1;
      const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
      const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
      if (e.ctrlKey || e.metaKey) {
        const nextW = Math.max(16, Math.min(viewportW - selection.x, selection.width + dx));
        const nextH = Math.max(16, Math.min(viewportH - selection.y, selection.height + dy));
        selection = { ...selection, width: nextW, height: nextH };
      } else if (e.altKey) {
        const right = selection.x + selection.width;
        const bottom = selection.y + selection.height;
        const nextX = Math.max(0, Math.min(right - 16, selection.x + dx));
        const nextY = Math.max(0, Math.min(bottom - 16, selection.y + dy));
        selection = { x: nextX, y: nextY, width: right - nextX, height: bottom - nextY };
      } else {
        selection = {
          ...selection,
          x: Math.max(0, Math.min(viewportW - selection.width, selection.x + dx)),
          y: Math.max(0, Math.min(viewportH - selection.height, selection.y + dy)),
        };
      }
      return;
    }

    if (e.ctrlKey || e.metaKey || e.altKey) {
      return;
    }

    // `,` / `.` quick capture history replay inside overlay
    if ((e.key === ',' || e.key === '.') && !isEyedropper && !isRecordMode) {
      e.preventDefault();
      void stepCaptureHistory(e.key === ',' ? -1 : 1);
      return;
    }

    if (k === 'c') {
      flushPendingMouseMove();
      sampleColorAt(cursorX, cursorY);
      const val = formatColorValue(cursorSample, eyedropperFormat);
      void copyTextToClipboard(val).then(() => showNotice(`已复制色值 ${val}`));
    } else if (k === 'f') {
      if (selection && (activeTool === 'rect' || activeTool === 'ellipse')) {
        e.preventDefault();
        handleToggleShapeFilled();
      } else {
        e.preventDefault();
        cycleEyedropperFormat();
      }
    } else if (isEyedropper || isRecordMode) {
      return;
    } else if (k === 'p' && selection) {
      void finalizeAction('pin');
    } else if (k === 'v') {
      void handleSelectTool('select');
    } else if (k === '1') {
      void handleSelectTool('rect');
    } else if (k === '2') {
      void handleSelectTool('ellipse');
    } else if (k === '3') {
      void handleSelectTool('arrow');
    } else if (k === 'u') {
      void handleSelectTool('curvedArrow');
    } else if (k === '4') {
      void handleSelectTool('line');
    } else if (k === '5') {
      void handleSelectTool('pen');
    } else if (k === '6') {
      void handleSelectTool('highlight');
    } else if (k === '7') {
      void handleSelectTool('stepNumber');
    } else if (k === '8' || k === 't') {
      void handleSelectTool('text');
    } else if (k === 'q') {
      void handleSelectTool('callout');
    } else if (k === 'j') {
      void handleSelectTool('sticker');
    } else if (k === '9') {
      void handleSelectTool('ruler');
    } else if (k === 'm') {
      void handleSelectTool('mosaic');
    } else if (k === 'b') {
      void handleSelectTool('blur');
    } else if (k === 'k') {
      void handleSelectTool('redact');
    } else if (k === 'e') {
      void handleSelectTool('eraser');
    } else if (k === 'l') {
      void handleSelectTool('loupe');
    } else if (k === 's') {
      void handleSelectTool('spotlight');
    } else if (k === 'x') {
      toggleCrosshairGuides();
    }
  }

  function handleKeyUp(e: KeyboardEvent): void {
    if (e.code === 'Space') {
      spaceHeld = false;
    }
  }
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onkeyup={handleKeyUp}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
  oncontextmenu={handleContextMenu}
/>

<div
  class="overlay-root"
  role="application"
  aria-label="瞬贴 PinShot 全屏截图标注遮罩"
>
  <!-- Hidden original-resolution offscreen bitmap for pixel sampling & crisp export -->
  <canvas bind:this={baseCanvas} class="hidden-canvas"></canvas>

  <!-- Interactive 120fps Display Canvas -->
  <canvas
    bind:this={overlayCanvas}
    class="stage-canvas"
    class:crosshair={!selection || (activeTool !== 'select' && activeTool !== 'text')}
    class:text-cursor={Boolean(selection) && activeTool === 'text'}
    onmousedown={handleCanvasMouseDown}
    ondblclick={handleCanvasDoubleClick}
  ></canvas>

  <!-- Always-Visible Top-Center Stacked HUD Controls (Monitor Switcher + Mode / Direct Fullscreen Confirm Bar) -->
  {#if !selecting && !qrOverlay && session && session.mode !== 're_annotate'}
    <div class="top-hud-stack">
      <!-- Row 1: Monitor Switcher (ALWAYS visible!) -->
      <div
        class="monitor-switcher hud-glass"
        role="toolbar"
        tabindex="-1"
        aria-label="多显示器截图切换栏"
        onmousedown={(e) => e.stopPropagation()}
      >
        {#if frozenDisplays.length > 1}
          <span class="mon-frozen-badge" title="所有显示器已在截屏瞬间同步定格，切屏不丢失悬停菜单">
            ❄ 已同步冻结 {frozenDisplays.length} 屏
          </span>
          {#each frozenDisplays as disp, idx (disp.displayId)}
            <button
              type="button"
              class="mon-btn frozen-pill"
              class:active={session.displayId === disp.displayId}
              disabled={switchingDisplay}
              aria-label={`即时切换至已冻结的显示器 ${idx + 1}${disp.isDefault ? '（主屏）' : ''} (${disp.widthPx}×${disp.heightPx})`}
              aria-pressed={session.displayId === disp.displayId}
              onmousedown={guardToolbarMouseDown}
              onclick={() => switchToDisplay(disp.displayId)}
            >
              <span>🖥 显示器 {idx + 1}{disp.isDefault ? ' (主)' : ''}</span>
              <span class="mon-res mono">· {disp.widthPx}×{disp.heightPx}</span>
            </button>
          {/each}
          <span class="mon-hint mono">Tab 瞬切</span>
        {:else if availableDisplays.length > 1}
          {#each availableDisplays as disp, idx (disp.displayId)}
            <button
              type="button"
              class="mon-btn"
              class:active={session.displayId === disp.displayId}
              disabled={switchingDisplay}
              aria-label={`切换到显示器 ${idx + 1}${disp.isDefault ? '（主屏）' : ''} (${disp.widthPx}×${disp.heightPx})`}
              onmousedown={guardToolbarMouseDown}
              onclick={() => switchToDisplay(disp.displayId)}
            >
              <span>🖥 显示器 {idx + 1}{disp.isDefault ? ' (主)' : ''}</span>
              <span class="mon-res mono">· {disp.widthPx}×{disp.heightPx}</span>
            </button>
          {/each}
          <span class="mon-hint mono">Tab 切屏</span>
        {:else}
          <span class="mon-single mono">
            🖥 当前显示器 · {session.screenWidthPx}×{session.screenHeightPx}
          </span>
        {/if}
        {#if session.mode === 'standard' && !isEyedropper && !isRecordMode}
          <span class="mon-hint mono">|</span>
          <button
            type="button"
            class="mon-btn"
            disabled={steppingHistory}
            title="回溯上一张历史截图 (,)"
            aria-label="回溯上一张历史截图"
            onmousedown={guardToolbarMouseDown}
            onclick={() => stepCaptureHistory(-1)}
          >
            ◀ 上一张 (,)
          </button>
          {#if historyCursor >= 0}
            <button
              type="button"
              class="mon-btn"
              disabled={steppingHistory}
              title="切换下一张历史截图 (.)"
              aria-label="切换下一张历史截图"
              onmousedown={guardToolbarMouseDown}
              onclick={() => stepCaptureHistory(1)}
            >
              下一张 (.) ▶
            </button>
          {/if}
        {/if}
      </div>

      <!-- Row 2: Direct Fullscreen Confirm Bar (before dragging a custom selection) -->
      {#if !selection && !isEyedropper}
        {#if session.mode === 'standard'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="全屏截图一键确认栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              class="mon-btn active"
              disabled={actionBusy}
              aria-label="确定截取并复制当前显示器全屏"
              onmousedown={guardToolbarMouseDown}
              onclick={() => handleFullscreenCaptureAction('copy')}
            >
              {activeActionKind === 'copy' ? '复制中…' : '✓ 确定截取全屏 (Enter)'}
            </button>
            <button
              type="button"
              class="mon-btn"
              disabled={actionBusy}
              aria-label="选中当前显示器全屏并进入标注"
              onmousedown={guardToolbarMouseDown}
              onclick={handleFullscreenAnnotate}
            >
              ✏ 全屏标注
            </button>
            <button
              type="button"
              class="mon-btn"
              disabled={actionBusy}
              aria-label="将当前显示器全屏一键置顶贴图"
              onmousedown={guardToolbarMouseDown}
              onclick={() => handleFullscreenCaptureAction('pin')}
            >
              {activeActionKind === 'pin' ? '贴图中…' : '📌 全屏贴图'}
            </button>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出截图"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if isRecordMode}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="录屏模式确认与选区引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              class="mon-btn record-primary"
              disabled={actionBusy}
              aria-label="确定立即开始录制当前显示器全屏"
              onmousedown={guardToolbarMouseDown}
              onclick={handleSwitchToFullscreenRecord}
            >
              ⏺ 确定开始全屏录屏 (Enter)
            </button>
            <span class="mode-sub">或左键拖拽框选录屏区域</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出录屏准备"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if isScrollMode}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="滚动长截图一键确认栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              class="mon-btn active"
              disabled={actionBusy}
              aria-label="确定对当前显示器全屏开始滚动长截图"
              onmousedown={guardToolbarMouseDown}
              onclick={handleFullscreenScroll}
            >
              ↕ 确定长截当前全屏 (Enter)
            </button>
            <span class="mode-sub">或左键拖拽框选滚动区域</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出滚动长截图"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if session.mode === 'gif_region'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="区域 GIF 录制引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <span class="mode-sub">🎞 左键拖拽框选区域，确认后即可开始录制循环 GIF 动图</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出 GIF 录制选区"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if session.mode === 'window_pick'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="单窗口透明阴影截图引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <span class="mode-sub">
              🪟 {hoveredWindowTitle
                ? `已锁定窗口「${hoveredWindowTitle.slice(0, 28)}」· 左键单击抓取`
                : '悬停高亮任意窗口，左键单击自动选中'}
            </span>
            <button
              type="button"
              class="mon-btn"
              class:active={isolatedWindowShadow}
              aria-pressed={isolatedWindowShadow}
              aria-label="开关单窗口圆角透明悬浮阴影"
              onmousedown={guardToolbarMouseDown}
              onclick={() => (isolatedWindowShadow = !isolatedWindowShadow)}
            >
              {isolatedWindowShadow ? '✓ 透明悬浮阴影' : '直角无阴影'}
            </button>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出单窗口截图"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if session.mode === 'ocr_silent'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="极速静默识字引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <span class="mode-sub">⚡ 左键拖拽框选文字，松手后自动离线识字并直接写入系统剪贴板（不弹结果窗）</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出静默识字"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if session.mode === 'ocr'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="离线 OCR 识字引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <span class="mode-sub">🔤 左键拖拽框选区域即可离线提取文字或表格</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出 OCR 选区"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {:else if session.mode === 'qr_scan'}
          <div
            class="mode-pill hud-glass"
            role="toolbar"
            tabindex="-1"
            aria-label="离线二维码识别引导栏"
            onmousedown={(e) => e.stopPropagation()}
          >
            <span class="mode-sub">⊞ 左键拖拽框选屏幕二维码即可离线解码</span>
            <button
              type="button"
              class="mon-btn cancel-btn"
              aria-label="取消并退出扫码选区"
              onmousedown={guardToolbarMouseDown}
              onclick={handleInstantCancelCapture}
            >
              ✕ 取消
            </button>
          </div>
        {/if}
      {/if}

      {#if isEyedropper}
        <div
          class="mode-pill hud-glass"
          role="toolbar"
          tabindex="-1"
          aria-label="屏幕取色器控制栏"
          onmousedown={(e) => e.stopPropagation()}
        >
          <span class="eye-swatch" style:background={cursorSample.hex}></span>
          <span class="mono eye-val">{formattedCursorColor}</span>
          <div class="eye-fmt-group" role="group" aria-label="切换取色复制格式">
            {#each EYEDROPPER_FORMATS as fmt (fmt.id)}
              <button
                type="button"
                class="mon-btn"
                class:active={eyedropperFormat === fmt.id}
                aria-label={`切换取色格式为 ${fmt.label}`}
                onclick={() => (eyedropperFormat = fmt.id)}
              >
                {fmt.label}
              </button>
            {/each}
          </div>
          <button
            type="button"
            class="mon-btn"
            class:cont-on={continuousPick}
            aria-pressed={continuousPick}
            aria-label="开关连续取色模式"
            onclick={() => (continuousPick = !continuousPick)}
          >
            {continuousPick ? '✓ 连续取色' : '连续取色'}
          </button>
          <button
            type="button"
            class="mon-btn"
            aria-label="退出屏幕取色器"
            onmousedown={guardToolbarMouseDown}
            onclick={handleInstantCancelCapture}
          >
            ✕
          </button>
        </div>
      {/if}
    </div>
  {/if}

  <!-- Subtle Bottom Shortcut Hint Strip before selection -->
  {#if session && !selecting && !selection && !isEyedropper}
    <div class="bottom-hint hud-glass" role="status">
      {supportsFullscreenConfirm
        ? '默认选中当前显示器全屏 · 点顶部「确定」或按 Enter 立即生效 · 左键拖拽自选（按住 Space 边拖边移） · X 十字线 · Esc 退出'
        : '左键拖拽框选目标区域（按住 Space 边拖边移） · X 切换十字线 · 右键 / Esc 退出'}{availableDisplays.length > 1 ? ' · Tab 切换显示器' : ''}
    </div>
  {/if}

  <!-- All-in-One Floating Capture Mode Dock + 3s/5s/10s Self-Timer + Repeat Previous Region (immediately interactive on frame 0) -->
  {#if !selecting && !qrOverlay && !isEyedropper && session && session.mode !== 're_annotate' && (!selection || selection.y + selection.height < viewportH - 124)}
    <div
      class="capture-dock hud-glass"
      role="toolbar"
      tabindex="-1"
      aria-label="全能捕捉模式坞"
      onmousedown={(e) => e.stopPropagation()}
    >
      <div class="dock-group" role="group" aria-label="捕捉模式一键切换">
        {#each DOCK_MODES as dm (dm.mode)}
          {@const isCurrent =
            session.mode === dm.mode ||
            (dm.mode === 'record_region' && session.mode === 'record_fullscreen') ||
            (dm.mode === 'ocr' && session.mode === 'ocr_silent')}
          <button
            type="button"
            class="dock-btn"
            class:active={isCurrent}
            disabled={actionBusy || timerRunning}
            aria-pressed={isCurrent}
            aria-label={`切换到${dm.label}模式`}
            onmousedown={guardToolbarMouseDown}
            onclick={() => void handleDockSwitchMode(dm.mode)}
          >
            <span class="dock-ico" aria-hidden="true">{dm.icon}</span>
            <span>{dm.label}</span>
          </button>
        {/each}
      </div>

      {#if session.mode === 'window_pick'}
        <span class="dock-sep" aria-hidden="true"></span>
        <button
          type="button"
          class="dock-btn"
          class:active={isolatedWindowShadow}
          aria-pressed={isolatedWindowShadow}
          aria-label="切换单窗口圆角透明悬浮阴影"
          title="开启后抓取单窗口自带圆角与透明通道高斯悬浮阴影，粘贴到文档/演示稿无桌面壁纸杂边"
          onmousedown={guardToolbarMouseDown}
          onclick={() => (isolatedWindowShadow = !isolatedWindowShadow)}
        >
          <span>{isolatedWindowShadow ? '✓ 透明阴影' : '无阴影'}</span>
        </button>
      {/if}

      <span class="dock-sep" aria-hidden="true"></span>

      <div class="dock-group" role="group" aria-label="延时自拍捕捉">
        <span class="dock-tag">⏱ 延时</span>
        {#each TIMER_DELAYS as sec (sec)}
          <button
            type="button"
            class="dock-btn timer-chip mono"
            class:active={timerRunning && timerCountdownSec === sec}
            disabled={actionBusy || timerRunning}
            title={`关闭冻结画面倒计时 ${sec} 秒，方便展开悬停菜单或右键菜单后自动干净抓拍`}
            aria-label={`${sec} 秒延时捕捉`}
            onmousedown={guardToolbarMouseDown}
            onclick={() => void handleTriggerTimedCapture(sec)}
          >
            {sec}s
          </button>
        {/each}
      </div>

      <span class="dock-sep" aria-hidden="true"></span>

      <button
        type="button"
        class="dock-btn repeat-btn"
        disabled={actionBusy || timerRunning || !hasSavedLastRegion}
        title={hasSavedLastRegion
          ? `一键按上次选区 (${effectiveLastRegion?.region.width}×${effectiveLastRegion?.region.height}) 重新抓拍并复制（按住 Shift 点击仅在屏幕恢复选框）`
          : '完成一次区域截图后即可一键复刻上次选区'}
        aria-label="复刻上次选区立即截图"
        onmousedown={guardToolbarMouseDown}
        onclick={(e) => void handleRepeatPreviousRegion(e)}
      >
        <span>↺ 复刻上次选区</span>
      </button>
    </div>
  {/if}

  {#if timerRunning}
    <div class="timer-toast hud-glass" role="status" aria-live="assertive">
      <span class="timer-pulse" aria-hidden="true"></span>
      <span>延时捕捉倒计时 <strong class="mono">{timerCountdownSec}s</strong> · 请展开目标菜单</span>
    </div>
  {/if}

  <!-- Selection Dimension Pill + Editable Size Popover + Aspect Ratio Bar + 8 Resize Handles -->
  {#if selection && !isEyedropper}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="dim-pill hud-glass mono"
      style:left="{Math.min(Math.max(8, selection.x), Math.max(8, viewportW - 350))}px"
      style:top="{Math.max(8, selection.y - 30)}px"
      onmousedown={(e) => e.stopPropagation()}
    >
      <button
        type="button"
        class="dim-size-btn mono"
        class:active={showSizePopover}
        title="点击自定义精确像素尺寸或套用常用画幅预设"
        aria-label="自定义选区像素尺寸与预设"
        onclick={openSizePopover}
      >
        {dimPillSizePx.w} × {dimPillSizePx.h} ▾
      </button>
      <span class="sep">|</span>
      {#each ['free', '16:9', '4:3', '1:1', '3:4', '9:16'] as ratio}
        <button
          type="button"
          class="ratio-btn"
          class:active={aspectRatio === ratio}
          aria-label={`选区宽高比：${ratio === 'free' ? '自由' : ratio}`}
          onclick={() => handleSelectAspectRatio(ratio as AspectRatioPreset)}
        >
          {ratio === 'free' ? '自由' : ratio}
        </button>
      {/each}
    </div>

    {#if showSizePopover && !selecting}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="size-popover hud-glass"
        role="dialog"
        tabindex="-1"
        aria-label="精确选区尺寸与常用预设弹窗"
        style:left="{Math.min(Math.max(8, selection.x), Math.max(8, viewportW - 296))}px"
        style:top="{Math.min(viewportH - 220, Math.max(40, selection.y + 4))}px"
        onmousedown={(e) => e.stopPropagation()}
        oncontextmenu={(e) => e.stopPropagation()}
      >
        <div class="sp-title">精确尺寸（物理像素）</div>
        <div class="sp-inputs">
          <input
            type="number"
            min="16"
            max="7680"
            class="sp-num mono"
            bind:value={customWidthInput}
            aria-label="选区目标宽度像素"
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                handleApplyCustomSizeForm();
              }
            }}
          />
          <span class="sp-x">×</span>
          <input
            type="number"
            min="16"
            max="4320"
            class="sp-num mono"
            bind:value={customHeightInput}
            aria-label="选区目标高度像素"
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                handleApplyCustomSizeForm();
              }
            }}
          />
          <button
            type="button"
            class="sp-apply"
            aria-label="应用自定义选区像素尺寸"
            onclick={handleApplyCustomSizeForm}
          >
            应用
          </button>
        </div>
        <div class="sp-title">常用像素预设</div>
        <div class="sp-presets">
          {#each CAPTURE_SIZE_PRESETS as preset (preset.id)}
            <button
              type="button"
              class="sp-preset-btn"
              aria-label={`套用预设尺寸 ${preset.label} (${preset.width}×${preset.height})`}
              onclick={() => applyCustomSelectionSize(preset.width, preset.height)}
            >
              <span>{preset.label}</span>
              <span class="mono sp-dim">{preset.width}×{preset.height}</span>
            </button>
          {/each}
        </div>
        {#if hasSavedLastRegion}
          <button
            type="button"
            class="sp-restore-btn"
            aria-label="恢复上次截图的选区坐标与尺寸"
            onclick={applyLastCaptureRegion}
          >
            ↺ 恢复上次选区 ({effectiveLastRegion?.region.width}×{effectiveLastRegion?.region.height})
          </button>
        {/if}
      </div>
    {/if}

    <!-- 8 Selection Resize Handles -->
    {#if !selecting}
      <div class="handle nw" style:left="{selection.x - 4}px" style:top="{selection.y - 4}px" role="presentation" onmousedown={(e) => startResize('nw', e)}></div>
      <div class="handle n" style:left="{selection.x + selection.width / 2 - 4}px" style:top="{selection.y - 4}px" role="presentation" onmousedown={(e) => startResize('n', e)}></div>
      <div class="handle ne" style:left="{selection.x + selection.width - 4}px" style:top="{selection.y - 4}px" role="presentation" onmousedown={(e) => startResize('ne', e)}></div>
      <div class="handle e" style:left="{selection.x + selection.width - 4}px" style:top="{selection.y + selection.height / 2 - 4}px" role="presentation" onmousedown={(e) => startResize('e', e)}></div>
      <div class="handle se" style:left="{selection.x + selection.width - 4}px" style:top="{selection.y + selection.height - 4}px" role="presentation" onmousedown={(e) => startResize('se', e)}></div>
      <div class="handle s" style:left="{selection.x + selection.width / 2 - 4}px" style:top="{selection.y + selection.height - 4}px" role="presentation" onmousedown={(e) => startResize('s', e)}></div>
      <div class="handle sw" style:left="{selection.x - 4}px" style:top="{selection.y + selection.height - 4}px" role="presentation" onmousedown={(e) => startResize('sw', e)}></div>
      <div class="handle w" style:left="{selection.x - 4}px" style:top="{selection.y + selection.height / 2 - 4}px" role="presentation" onmousedown={(e) => startResize('w', e)}></div>
    {/if}

    <!-- Recording / GIF Selection Confirm Bar OR Floating Annotation Toolbar -->
    {#if !selecting && isRecordMode}
      <div
        class="record-confirm-bar hud-glass"
        role="toolbar"
        tabindex="-1"
        aria-label="区域录屏选区确认栏"
        style:left="{recordBarPos.left}px"
        style:top="{recordBarPos.top}px"
        onmousedown={(e) => e.stopPropagation()}
      >
        <button
          type="button"
          class="mon-btn record-primary"
          disabled={actionBusy}
          aria-label="确认开始录制当前框选区域"
          onmousedown={guardToolbarMouseDown}
          onclick={handleStartRecord}
        >
          ⏺ 确认开始录屏 (Enter)
        </button>
        <button
          type="button"
          class="mon-btn"
          class:active={settings.recordingSystemAudio}
          disabled={actionBusy}
          title="切换是否录制系统声音"
          aria-label="切换录制系统声音"
          onmousedown={guardToolbarMouseDown}
          onclick={() => (settings = { ...settings, recordingSystemAudio: !settings.recordingSystemAudio })}
        >
          {settings.recordingSystemAudio ? '🔊 系统声' : '🔇 静音'}
        </button>
        <button
          type="button"
          class="mon-btn"
          class:active={settings.recordingMicrophone}
          disabled={actionBusy}
          title="切换是否录制麦克风人声"
          aria-label="切换录制麦克风"
          onmousedown={guardToolbarMouseDown}
          onclick={() => (settings = { ...settings, recordingMicrophone: !settings.recordingMicrophone })}
        >
          {settings.recordingMicrophone ? '🎙 麦克风' : '🎙 关麦'}
        </button>
        <button
          type="button"
          class="mon-btn"
          disabled={actionBusy}
          title="清除当前框选区域重新拖拽"
          aria-label="重新框选录屏区域"
          onmousedown={guardToolbarMouseDown}
          onclick={() => (selection = null)}
        >
          ↺ 重选
        </button>
        <button
          type="button"
          class="mon-btn"
          disabled={actionBusy}
          aria-label="改为选中整个显示器并确认全屏录屏"
          onmousedown={guardToolbarMouseDown}
          onclick={() => {
            selection = { ...imageStageRect };
            showNotice('已切换为全屏选区，点击「确认开始录屏」开始录制');
          }}
        >
          🖥 全屏
        </button>
        <button
          type="button"
          class="mon-btn cancel-btn"
          aria-label="取消录屏"
          onmousedown={guardToolbarMouseDown}
          onclick={handleInstantCancelCapture}
        >
          ✕ 取消
        </button>
      </div>
    {:else if !selecting && isGifMode}
      <div
        class="record-confirm-bar hud-glass"
        role="toolbar"
        tabindex="-1"
        aria-label="区域 GIF 录制确认栏"
        style:left="{recordBarPos.left}px"
        style:top="{recordBarPos.top}px"
        onmousedown={(e) => e.stopPropagation()}
      >
        <button
          type="button"
          class="mon-btn record-primary"
          disabled={actionBusy}
          aria-label="确认开始录制当前区域 GIF 动图"
          onmousedown={guardToolbarMouseDown}
          onclick={handleStartGif}
        >
          🎞 确认录制 GIF (Enter)
        </button>
        <button
          type="button"
          class="mon-btn"
          disabled={actionBusy}
          aria-label="重新框选 GIF 录制区域"
          onmousedown={guardToolbarMouseDown}
          onclick={() => (selection = null)}
        >
          ↺ 重选
        </button>
        <button
          type="button"
          class="mon-btn cancel-btn"
          aria-label="取消 GIF 录制"
          onmousedown={guardToolbarMouseDown}
          onclick={handleInstantCancelCapture}
        >
          ✕ 取消
        </button>
      </div>
    {:else if !selecting}
      <FloatingToolbar
        {selection}
        viewportWidth={viewportW}
        viewportHeight={viewportH}
        {activeTool}
        {activeColor}
        {strokeWidth}
        textBgColor={toolbarTextBgColor}
        showTextBgControl={activeTool === 'text' || Boolean(textDraft) || (activeTool === 'select' && selectedTextAnnotation !== null)}
        {shapeFilled}
        showShapeFillControl={activeTool === 'rect' || activeTool === 'ellipse' || (activeTool === 'select' && selectedShapeAnnotation !== null)}
        annotationShadow={toolbarShadowActive}
        showShadowControl={activeTool === 'rect' || activeTool === 'ellipse' || activeTool === 'arrow' || activeTool === 'curvedArrow' || activeTool === 'line' || activeTool === 'pen' || (activeTool === 'select' && selectedShadowAnnotation !== null)}
        redactionStrength={toolbarRedactionStrength}
        showRedactionStrengthControl={activeTool === 'mosaic' || activeTool === 'blur' || (activeTool === 'select' && selectedRedactionAnnotation !== null)}
        stepNextNumber={effectiveStepNext}
        showStepStartControl={activeTool === 'stepNumber'}
        {activeSticker}
        showStickerPicker={activeTool === 'sticker'}
        hasSelection={Boolean(selectedAnnId)}
        annotationsCount={annotations.length}
        {canUndo}
        {canRedo}
        {isPro}
        beautifyActive={showBeautifyPanel}
        {redacting}
        {scanningQr}
        {uploading}
        busy={actionBusy}
        activeAction={activeActionKind}
        onSelectTool={handleSelectTool}
        onSelectColor={handleSelectColor}
        onSelectStroke={handleSelectStroke}
        onSelectTextBg={handleSelectTextBg}
        onSelectSticker={(sticker) => (activeSticker = sticker)}
        onOpenStandaloneAnnotator={handleOpenStandaloneAnnotator}
        onDuplicateSelected={handleDuplicateSelected}
        onBringToFront={handleBringToFront}
        onSendToBack={handleSendToBack}
        onToggleShapeFilled={handleToggleShapeFilled}
        onToggleShadow={handleToggleShadow}
        onChangeRedactionStrength={handleChangeRedactionStrength}
        onChangeStepNextNumber={handleChangeStepNextNumber}
        onClearAnnotations={handleClearAllAnnotations}
        onUndo={undoAnnotations}
        onRedo={redoAnnotations}
        onSmartRedact={handleSmartRedact}
        onScanQr={handleScanQr}
        onToggleBeautify={async () => {
          if (textDraft) commitTextDraft();
          if (!showBeautifyPanel) {
            const ok = await requireProPreservingCapture('advanced_annotation');
            if (!ok) return;
          }
          showBeautifyPanel = !showBeautifyPanel;
        }}
        onOcr={() => finalizeAction('ocr')}
        onStartScroll={session?.mode === 're_annotate' ? undefined : handleStartScroll}
        onStartGif={session?.mode === 're_annotate' ? undefined : handleStartGif}
        onStartRecord={session?.mode === 're_annotate' ? undefined : handleStartRecord}
        onUpload={handleUploadCapture}
        onDock={() => finalizeAction('dock')}
        onPin={() => finalizeAction('pin')}
        onSave={() => finalizeAction('save')}
        onCopy={() => finalizeAction('copy')}
        onCancel={handleInstantCancelCapture}
      />
    {/if}
  {/if}

  <!-- Zero-IPC 16x Magnifier Loupe (during selection or Eyedropper) -->
  {#if frameLoaded && settings.showMagnifier && (!selection || selecting || isEyedropper)}
    <MagnifierLoupe
      sourceCanvas={baseCanvas}
      stageRect={imageStageRect}
      {cursorX}
      {cursorY}
      viewportWidth={viewportW}
      viewportHeight={viewportH}
      {dpr}
      selectionWidth={selection ? selection.width * dpr : 0}
      selectionHeight={selection ? selection.height * dpr : 0}
      hex={cursorSample.hex}
      rgb={cursorSample.rgb}
      hsl={cursorSample.hsl}
      eyedropperMode={isEyedropper}
      activeFormat={eyedropperFormat}
      continuousPick={continuousPick}
    />
  {/if}

  <!-- Inline Text Annotation Editor (WYSIWYG, default-transparent, IME-safe, zero-blur-loss) -->
  {#if textDraft}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="inline-text-wrap"
      class:transparent-mode={textEditorIsTransparent}
      class:light-bg={textEditorLightBg}
      role="dialog"
      tabindex="-1"
      aria-label="文字标注编辑框"
      style:left="{textEditorPos.left}px"
      style:top="{textEditorPos.top}px"
      onmousedown={(e) => {
        e.stopPropagation();
        if (e.target !== textAreaEl) {
          e.preventDefault();
        }
      }}
      onclick={(e) => e.stopPropagation()}
      ondblclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
    >
      <textarea
        bind:this={textAreaEl}
        class="inline-text"
        class:transparent-mode={textEditorIsTransparent}
        class:light-bg={textEditorLightBg}
        style:color={activeColor}
        style:background={textEditorIsTransparent ? 'rgba(15, 23, 42, 0.04)' : activeTextBg}
        style:font-size="{textEditorFontSize}px"
        style:text-shadow={textEditorShadow}
        rows={2}
        bind:value={textDraft.value}
        placeholder="输入标注文字（Enter 确认 · Shift+Enter 换行）…"
        aria-label="输入截图文字标注内容"
        onkeydown={(e) => {
          if (e.isComposing || e.keyCode === 229) return;
          if (
            ((e.ctrlKey || e.metaKey) && e.key === 'Enter') ||
            (e.key === 'Enter' && !e.shiftKey && !e.altKey)
          ) {
            e.preventDefault();
            e.stopPropagation();
            commitTextDraft();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            cancelTextDraft();
          }
        }}
      ></textarea>
      <div class="inline-text-actions">
        <div class="inline-bg-swatches" role="group" aria-label="快捷切换文字背景颜色">
          {#each TEXT_BG_PRESETS as preset (preset.id)}
            <button
              type="button"
              class="inline-bg-dot"
              class:transparent-swatch={preset.value === 'transparent'}
              class:selected={activeTextBg === preset.value}
              style:background={preset.value === 'transparent' ? undefined : preset.value}
              title={preset.label}
              aria-label={`文字背景：${preset.label}`}
              aria-pressed={activeTextBg === preset.value}
              onmousedown={(e) => {
                e.preventDefault();
                e.stopPropagation();
              }}
              onclick={() => handleSelectTextBg(preset.value)}
            ></button>
          {/each}
        </div>
        <span class="inline-text-hint">Enter 确认 · Shift+Enter 换行</span>
        <div class="inline-text-btns">
          <button
            type="button"
            class="inline-text-btn cancel"
            title="取消 (Esc)"
            aria-label="取消本次文字标注"
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={cancelTextDraft}
          >
            ✕ 取消
          </button>
          <button
            type="button"
            class="inline-text-btn confirm"
            title="确认 (Enter / Ctrl+Enter)"
            aria-label="确认添加文字标注"
            onmousedown={(e) => {
              e.preventDefault();
              e.stopPropagation();
            }}
            onclick={commitTextDraft}
          >
            ✓ 确认
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Beautify Side Panel -->
  {#if showBeautifyPanel && selection}
    <BeautifyPanel
      config={beautifyConfig}
      onChange={(next) => {
        beautifyConfig = next;
        settings = { ...settings, beautifyConfig: next };
        scheduleBeautifySettingsSave(next);
      }}
      onClose={() => (showBeautifyPanel = false)}
    />
  {/if}

  <!-- Inline Offline QR Decode Result Card -->
  {#if qrOverlay && qrOverlay.items.length > 0}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="qr-card hud-glass"
      role="dialog"
      tabindex="-1"
      aria-label="离线二维码识别结果"
      onmousedown={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
    >
      <div class="qr-head">
        <strong>🔍 离线扫码结果 ({qrOverlay.items.length})</strong>
        <button type="button" class="qr-close" aria-label="关闭扫码结果卡片" onclick={() => (qrOverlay = null)}>✕</button>
      </div>
      {#each qrOverlay.items as item}
        <div class="qr-entry">
          <div class="mono qr-val selectable">{item.displayTitle || item.rawValue}</div>
          <div class="qr-btns">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              aria-label="复制二维码解码内容"
              onclick={() => copyTextToClipboard(item.rawValue).then(() => showNotice('已复制二维码内容'))}
            >
              复制
            </button>
            {#if item.wifiPassword}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="复制 Wi-Fi 密码"
                onclick={() => copyTextToClipboard(item.wifiPassword).then(() => showNotice('已复制 Wi-Fi 密码'))}
              >
                复制密码
              </button>
            {/if}
            {#if item.safeHttpUrl}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="安全打开二维码网址"
                onclick={() => openExternalUrl(item.safeHttpUrl)}
              >
                打开链接 ↗
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {#if hudNotice}
    <div class="notice hud-glass" role="status">{hudNotice}</div>
  {/if}
</div>

<style>
  .overlay-root {
    position: fixed;
    inset: 0;
    overflow: hidden;
    background: transparent;
  }

  .hidden-canvas {
    display: none;
  }

  .stage-canvas {
    width: 100%;
    height: 100%;
    display: block;
  }

  .stage-canvas.crosshair {
    cursor: crosshair;
  }

  .stage-canvas.text-cursor {
    cursor: text;
  }

  .dim-pill {
    position: fixed;
    z-index: 45;
    height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 11px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: #f8fafc;
  }

  .sep {
    opacity: 0.35;
  }

  .ratio-btn {
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 10.5px;
    color: #cbd5e1;
  }

  .ratio-btn.active {
    background: #1d5ce0;
    color: #ffffff;
    font-weight: 700;
  }

  .dim-size-btn {
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 700;
    color: #f8fafc;
    background: rgba(255, 255, 255, 0.08);
    cursor: pointer;
  }

  .dim-size-btn:hover,
  .dim-size-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .size-popover {
    position: fixed;
    z-index: 62;
    width: 280px;
    padding: 10px 12px;
    border-radius: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    color: #f8fafc;
  }

  .sp-title {
    font-size: 10.5px;
    font-weight: 700;
    color: #cbd5e1;
  }

  .sp-inputs {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .sp-num {
    width: 78px;
    height: 26px;
    padding: 0 7px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.24);
    background: rgba(0, 0, 0, 0.3);
    color: #ffffff;
    font-size: 11.5px;
  }

  .sp-x {
    color: #94a3b8;
    font-size: 12px;
  }

  .sp-apply {
    flex: 1;
    height: 26px;
    border-radius: 6px;
    background: #0850e0;
    color: #ffffff;
    font-size: 11.5px;
    font-weight: 600;
  }

  .sp-apply:hover {
    background: #1d5ce0;
  }

  .sp-presets {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .sp-preset-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.08);
    color: #e2e8f0;
    font-size: 11px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .sp-preset-btn:hover {
    background: rgba(56, 189, 248, 0.22);
    color: #ffffff;
  }

  .sp-dim {
    font-size: 10.5px;
    color: #94a3b8;
  }

  .sp-restore-btn {
    height: 28px;
    padding: 0 9px;
    border-radius: 6px;
    background: rgba(14, 165, 233, 0.22);
    border: 1px solid rgba(56, 189, 248, 0.35);
    color: #e0f2fe;
    font-size: 11px;
    font-weight: 600;
  }

  .sp-restore-btn:hover {
    background: rgba(14, 165, 233, 0.36);
  }

  .handle {
    position: fixed;
    z-index: 46;
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: #ffffff;
    border: 1.5px solid #0850e0;
  }

  .handle.nw,
  .handle.se {
    cursor: nwse-resize;
  }
  .handle.ne,
  .handle.sw {
    cursor: nesw-resize;
  }
  .handle.n,
  .handle.s {
    cursor: ns-resize;
  }
  .handle.e,
  .handle.w {
    cursor: ew-resize;
  }

  .inline-text-wrap {
    position: fixed;
    z-index: 56;
    min-width: 268px;
    max-width: min(500px, calc(100vw - 16px));
    padding: 0;
    border: none;
    background: transparent;
    display: flex;
    flex-direction: column;
    gap: 5px;
    user-select: text;
    -webkit-user-select: text;
  }

  .inline-text {
    width: 100%;
    min-width: 240px;
    min-height: 48px;
    padding: 5px 9px;
    border-radius: 7px;
    border: 1.5px solid #38bdf8;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.24);
    font-family: 'Segoe UI Variable', 'PingFang SC', 'Microsoft YaHei UI', sans-serif;
    font-weight: 600;
    line-height: 1.35;
    resize: both;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }

  .inline-text.transparent-mode {
    background: rgba(15, 23, 42, 0.04);
    border: 1.5px dashed #38bdf8;
    box-shadow: 0 0 0 1px rgba(15, 23, 42, 0.35);
    caret-color: #38bdf8;
  }

  .inline-text-hint {
    font-size: 10px;
    color: #94a3b8;
    white-space: nowrap;
  }

  .inline-text.light-bg {
    border-color: #0850e0;
  }

  .inline-text::placeholder {
    color: rgba(226, 232, 240, 0.72);
    font-weight: 400;
  }

  .inline-text.transparent-mode::placeholder {
    color: rgba(248, 250, 252, 0.78);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.65);
  }

  .inline-text.light-bg::placeholder {
    color: rgba(51, 65, 85, 0.56);
    text-shadow: none;
  }

  .inline-text-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 6px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.9);
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
  }

  .inline-bg-swatches {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .inline-bg-dot {
    position: relative;
    width: 15px;
    height: 15px;
    border-radius: 4px;
    border: 1.5px solid rgba(255, 255, 255, 0.45);
    padding: 0;
    overflow: hidden;
  }

  .inline-bg-dot.transparent-swatch {
    background-color: #ffffff;
    background-image:
      linear-gradient(45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(-45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #cbd5e1 75%),
      linear-gradient(-45deg, transparent 75%, #cbd5e1 75%);
    background-size: 6px 6px;
    background-position: 0 0, 0 3px, 3px -3px, -3px 0;
  }

  .inline-bg-dot.transparent-swatch::after {
    content: '';
    position: absolute;
    inset: -2px;
    background: linear-gradient(
      135deg,
      transparent calc(50% - 1px),
      #ef4444 calc(50% - 1px),
      #ef4444 calc(50% + 1px),
      transparent calc(50% + 1px)
    );
  }

  .inline-bg-dot.selected {
    transform: scale(1.16);
    border: 2px solid #38bdf8;
    box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.35);
  }

  .inline-text-btns {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .inline-text-btn {
    height: 22px;
    padding: 0 8px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }

  .inline-text-btn.cancel {
    background: rgba(255, 255, 255, 0.14);
    color: #e2e8f0;
  }

  .inline-text-btn.cancel:hover {
    background: rgba(255, 255, 255, 0.24);
  }

  .inline-text-btn.confirm {
    background: #0850e0;
    color: #ffffff;
  }

  .inline-text-btn.confirm:hover {
    background: #1d5ce0;
  }

  .qr-card {
    position: fixed;
    top: 18px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 62;
    width: 420px;
    max-width: calc(100vw - 32px);
    padding: 12px 14px;
    border-radius: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .qr-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .qr-close {
    width: 24px;
    height: 24px;
    border-radius: 5px;
    color: #cbd5e1;
  }

  .qr-entry {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.08);
  }

  .qr-val {
    font-size: 12px;
    word-break: break-all;
  }

  .qr-btns {
    display: flex;
    gap: 6px;
  }

  .qr-card :global(.btn-secondary) {
    background: rgba(255, 255, 255, 0.1);
    color: #f1f5f9;
    border: 1px solid rgba(255, 255, 255, 0.2);
    box-shadow: none;
  }

  .qr-card :global(.btn-secondary:hover:not(:disabled)) {
    background: rgba(255, 255, 255, 0.18);
    border-color: rgba(255, 255, 255, 0.34);
    color: #ffffff;
  }

  .notice {
    position: fixed;
    top: 62px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 65;
    padding: 7px 14px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
  }

  .top-hud-stack {
    position: fixed;
    top: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 60;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    max-width: calc(100vw - 24px);
  }

  .monitor-switcher,
  .mode-pill {
    padding: 4px 8px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    overflow-x: auto;
  }

  .eye-swatch {
    width: 18px;
    height: 18px;
    border-radius: 5px;
    border: 1.5px solid rgba(255, 255, 255, 0.72);
    flex-shrink: 0;
  }

  .eye-val {
    font-size: 12px;
    font-weight: 700;
    color: #f8fafc;
    min-width: 72px;
    white-space: nowrap;
  }

  .eye-fmt-group {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .mon-btn.cont-on {
    background: #059669;
    color: #ffffff;
  }

  .mon-btn {
    height: 26px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    font-size: 11.5px;
    font-weight: 600;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.08);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .mon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.18);
    color: #ffffff;
  }

  .mon-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .mon-btn.record-primary {
    background: #dc2626;
    color: #ffffff;
  }

  .mon-btn.record-primary:hover:not(:disabled) {
    background: #b91c1c;
    color: #ffffff;
  }

  .mon-btn.cancel-btn {
    color: #fca5a5;
  }

  .mon-single {
    font-size: 11.5px;
    font-weight: 600;
    color: #e2e8f0;
    padding: 0 8px;
    white-space: nowrap;
  }

  .mode-sub {
    font-size: 11.5px;
    color: #cbd5e1;
    padding: 0 4px;
    white-space: nowrap;
  }

  .record-confirm-bar {
    position: fixed;
    z-index: 58;
    padding: 5px 8px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }

  .mon-res {
    font-size: 10.5px;
    opacity: 0.85;
  }

  .mon-frozen-badge {
    font-size: 10.5px;
    font-weight: 700;
    color: #7dd3fc;
    background: rgba(14, 165, 233, 0.16);
    border: 1px solid rgba(56, 189, 248, 0.38);
    border-radius: 999px;
    padding: 2px 8px;
    white-space: nowrap;
  }

  .mon-hint {
    font-size: 10.5px;
    color: #94a3b8;
    padding: 0 6px 0 4px;
    white-space: nowrap;
  }

  .bottom-hint {
    position: fixed;
    bottom: 66px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 48;
    padding: 5px 13px;
    border-radius: var(--radius-pill);
    font-size: 11.5px;
    font-weight: 500;
    color: #e2e8f0;
    pointer-events: none;
    white-space: nowrap;
  }

  .capture-dock {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 59;
    max-width: calc(100vw - 24px);
    padding: 6px 10px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    box-shadow: 0 14px 36px rgba(2, 6, 23, 0.55);
  }

  .dock-group {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .dock-sep {
    width: 1px;
    height: 18px;
    background: rgba(255, 255, 255, 0.18);
    flex-shrink: 0;
  }

  .dock-tag {
    font-size: 11px;
    font-weight: 700;
    color: #94a3b8;
    padding: 0 3px;
    white-space: nowrap;
  }

  .dock-btn {
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    font-size: 11.5px;
    font-weight: 600;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.07);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    transition: background 120ms ease, color 120ms ease;
  }

  .dock-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.18);
    color: #ffffff;
  }

  .dock-btn.active {
    background: #1d5ce0;
    color: #ffffff;
  }

  .dock-btn:disabled {
    opacity: 0.42;
    cursor: default;
  }

  .dock-ico {
    font-size: 12px;
    line-height: 1;
  }

  .dock-btn.timer-chip {
    padding: 0 8px;
    background: rgba(14, 165, 233, 0.16);
    color: #bae6fd;
  }

  .dock-btn.timer-chip:hover:not(:disabled) {
    background: rgba(14, 165, 233, 0.34);
    color: #ffffff;
  }

  .dock-btn.repeat-btn {
    background: rgba(16, 185, 129, 0.18);
    color: #a7f3d0;
  }

  .dock-btn.repeat-btn:hover:not(:disabled) {
    background: rgba(16, 185, 129, 0.34);
    color: #ffffff;
  }

  .timer-toast {
    position: fixed;
    top: 102px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 66;
    padding: 7px 14px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 600;
    color: #f8fafc;
  }

  .timer-pulse {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: #38bdf8;
    box-shadow: 0 0 0 3px rgba(56, 189, 248, 0.28);
  }
</style>
