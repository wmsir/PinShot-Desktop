<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon, { type IconName } from '../components/Icon.svelte';
  import PhotoAiPanel, { type PhotoAiAppliedPayload } from '../components/PhotoAiPanel.svelte';
  import PhotoAnimTimelineBar from '../components/PhotoAnimTimelineBar.svelte';
  import PhotoArchiveAndGifModal, {
    type ArchiveGifStudioTab,
  } from '../components/PhotoArchiveAndGifModal.svelte';
  import PhotoBatchModal from '../components/PhotoBatchModal.svelte';
  import PhotoCadViewerOverlay from '../components/PhotoCadViewerOverlay.svelte';
  import PhotoCollageModal from '../components/PhotoCollageModal.svelte';
  import PhotoDuplicateModal from '../components/PhotoDuplicateModal.svelte';
  import PhotoFileAssocModal from '../components/PhotoFileAssocModal.svelte';
  import PhotoGalleryGrid from '../components/PhotoGalleryGrid.svelte';
  import PhotoGalleryWallModal from '../components/PhotoGalleryWallModal.svelte';
  import PhotoInfoDrawer from '../components/PhotoInfoDrawer.svelte';
  import PhotoOfdCanvas from '../components/PhotoOfdCanvas.svelte';
  import PhotoPrintModal from '../components/PhotoPrintModal.svelte';
  import PhotoPsdLayersDrawer from '../components/PhotoPsdLayersDrawer.svelte';
  import PhotoQuadCompareModal from '../components/PhotoQuadCompareModal.svelte';
  import PhotoRawDevelopPanel from '../components/PhotoRawDevelopPanel.svelte';
  import {
    closePhotoEditor,
    copyEditedPhotoBinary,
    copyTextToClipboard,
    createPhotoViewerShortcut,
    frameUrl,
    getActivePhotoEditorSession,
    getAppSettings,
    isPhotoViewerStandalone,
    isTauriRuntime,
    openLocalImageForAnnotation,
    openMainDashboardFromViewer,
    openPhotoFolderInViewer,
    openPhotoInEditor,
    openSplitCompare,
    photoExtractAnimationFrame,
    photoExtractIcoEntry,
    photoExtractPdfImages,
    photoExtractTiffPage,
    photoLosslessRotateJpeg,
    photoPrefetchSibling,
    photoRawUrl,
    photoRenameFile,
    photoRevealInFolder,
    photoSetWallpaper,
    photoStripExifPrivacy,
    photoStripExifPrivacyBatch,
    photoThumbUrl,
    photoTrashFile,
    photoUpdateExifDatetime,
    pickDirectoryPath,
    pickLocalImagePath,
    pickSaveFilePath,
    pinEditedPhotoBinary,
    runOcrOnBinary,
    runSmartAutoRedactBinary,
    saveAppSettings,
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
    ID_PHOTO_SIZE_PRESETS,
    PHOTO_FILTER_PRESETS,
    PHOTO_FRAME_PRESETS,
    PhotoHistoryStack,
    clampCropRect,
    computeCroppedOutputDims,
    computeTransformedBaseDims,
    createDefaultAdjustments,
    createDefaultCutoutStyle,
    createDefaultPhotoEditState,
    disposePhotoWorkCanvas,
    fitCropRectToAspect,
    renderPhotoToCanvas,
    type CropAspectPresetId,
    type CutoutBackdropMode,
    type IdPhotoSizePreset,
    type NormalizedCropRect,
    type PhotoAdjustments,
    type PhotoEditState,
    type PhotoRenderMetrics,
  } from '../lib/photoEditor';
  import {
    SLIDESHOW_INTERVAL_OPTIONS,
    VIEWER_BACKDROP_OPTIONS,
    clampPanOffset,
    clampViewerZoom,
    computeCursorAnchoredZoom,
    computeMinimapViewportRect,
    loadPhotoFavorites,
    loadPhotoViewerPrefs,
    minimapNormToPan,
    removeViewerTab,
    rgbToHex,
    rgbToHslText,
    savePhotoFavorites,
    savePhotoViewerPrefs,
    sortAndFilterSiblings,
    toggleFavoritePath,
    upsertViewerTab,
    type PhotoViewerPrefs,
    type PhotoViewerTab,
    type ViewerBackdropId,
    type ViewerSortField,
  } from '../lib/photoViewer';
  import {
    ID_PHOTO_OUTFIT_OPTIONS,
    applyPortraitBeautyToRgba,
    applySpotHealToRgba,
    createDefaultPortraitBeautyConfig,
    drawIdPhotoOutfitOverlay,
    type IdPhotoOutfitPreset,
    type PortraitBeautyConfig,
    type SpotHealStroke,
  } from '../lib/photoBeauty';
  import { modalFocus, preferredScrollBehavior } from '../lib/uiUtils';
  import {
    ICO_SIZE_PRESETS,
    exportPhotoMultiSizeIco,
    isArchivePasswordRequiredError,
    isExtendedArchivePathV18,
    normalizeIcoSizesV18,
    pickIcoSavePathV18,
  } from '../lib/apiPhotoV17';
  import {
    formatFileSize,
    type AppSettings,
    type PhotoEditorSession,
    type PhotoExifMetadata,
    type PhotoExportFormat,
  } from '../lib/types';
  import {
    applyThemePreference,
    getSavedThemePreference,
    type ThemePreference,
  } from '../lib/theme';
  import {
    SLIDESHOW_ULTIMATE_TRANSITIONS,
    dataUrlToObjectUrl,
    isArchivePhotoPath,
    isLongTailProPhotoPath,
    isPsdPhotoPath,
    loadSlideshowUltimatePrefs,
    photoDecodeArchiveEntry,
    photoDecodeProFormatPreview,
    photoInspectArchive,
    photoReadAudioDataUrl,
    pickPhotoOrArchivePath,
    pickSlideshowAudioPath,
    saveSlideshowUltimatePrefs,
    type ArchiveEntryDecodeResponse,
    type ArchiveInspectResult,
    type PsdCompositeResponse,
    type SlideshowUltimatePrefs,
    type SlideshowUltimateTransitionId,
  } from '../lib/apiPhotoUltimate';

  type WorkspaceMode = 'viewer' | 'editor' | 'gallery';
  type InspectorTab = 'adjust' | 'raw' | 'crop' | 'cutout' | 'ai' | 'annotate' | 'frame' | 'export';
  type CropDragKind = 'move' | 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';

  const MODE_TABS: Array<{ id: InspectorTab; icon: IconName; label: string }> = [
    { id: 'adjust', icon: 'sliders', label: '调色滤镜' },
    { id: 'raw', icon: 'camera', label: '深度显影' },
    { id: 'crop', icon: 'scissors', label: '裁剪变换' },
    { id: 'cutout', icon: 'user', label: '抠图美颜' },
    { id: 'ai', icon: 'sparkles', label: '画质增强' },
    { id: 'annotate', icon: 'edit', label: '标注消除' },
    { id: 'frame', icon: 'image', label: '画框水印' },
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
    { id: 'curvedArrow', label: '弯曲弧线箭头', short: '弧箭' },
    { id: 'line', label: '直线段', short: '直线' },
    { id: 'pen', label: '自由画笔', short: '画笔' },
    { id: 'highlight', label: '荧光笔高亮', short: '荧光' },
    { id: 'stepNumber', label: '自增步骤序号', short: '序号' },
    { id: 'text', label: '文字标注', short: '文字' },
    { id: 'callout', label: '指向气泡注释', short: '气泡' },
    { id: 'sticker', label: '印章贴纸', short: '贴纸' },
    { id: 'mosaic', label: '像素马赛克（免费）', short: '马赛克' },
    { id: 'blur', label: '高斯模糊打码（免费）', short: '模糊' },
    { id: 'redact', label: '纯色隐私遮挡条（免费）', short: '遮挡' },
    { id: 'spotlight', label: '聚光灯聚焦', short: '聚光' },
    { id: 'ruler', label: '像素测距标尺', short: '标尺' },
    { id: 'loupe', label: '局部放大镜', short: '放大镜' },
    { id: 'eraser', label: '魔法消除笔（去水印 / 去杂物）', short: '消除笔' },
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
    { id: 'ico', label: 'ICO', ext: 'ico', desc: '桌面多尺寸图标 · 16–256px', hasQuality: false },
    { id: 'pdf', label: 'PDF', ext: 'pdf', desc: '单页文档 · 方便打印发送', hasQuality: true },
  ];

  const WATERMARK_POSITIONS: Array<{ id: string; label: string }> = [
    { id: 'bottom_right', label: '右下角' },
    { id: 'bottom_left', label: '左下角' },
    { id: 'top_right', label: '右上角' },
    { id: 'top_left', label: '左上角' },
    { id: 'center_tile', label: '全图平铺防伪' },
  ];

  const SHORTCUT_ITEMS: Array<{ keys: string; label: string }> = [
    { keys: '← / →', label: '上一张 / 下一张照片（或压缩包翻页）' },
    { keys: '滚轮 / + / −', label: '以鼠标为中心缩放（或切换滚轮翻页）' },
    { keys: '双击画布 / Ctrl+1', label: '1:1 原始像素 ↔ 适应窗口' },
    { keys: 'Ctrl+0', label: '适应窗口并居中' },
    { keys: 'L / R', label: '逆时针 / 顺时针旋转 90°' },
    { keys: 'E', label: '切换精修编辑工作台' },
    { keys: 'G', label: '切换文件夹图库网格视图' },
    { keys: 'C', label: '打开 2/3/4 图同屏同步选片对比' },
    { keys: 'B', label: '展开 / 折叠底部缩略图胶片栏' },
    { keys: 'I', label: '打开 / 关闭图片属性与 EXIF 直方图' },
    { keys: 'F5 / Space', label: '启动配乐幻灯片放映 / 暂停动图播放' },
    { keys: ', / .', label: '动图上一帧 / 下一帧逐帧查看' },
    { keys: 'K', label: '开启 / 关闭像素取色放大镜' },
    { keys: 'M', label: '切换极简纯图无框悬浮模式' },
    { keys: 'F2 / Delete', label: '重命名文件 / 安全移入系统回收站' },
    { keys: 'F11 / Esc', label: '切换全屏沉浸看图 / 退出弹层' },
    { keys: 'Ctrl+C / Ctrl+S / Ctrl+P', label: '复制图片 / 另存为 / 打印图片' },
  ];

  let session = $state<PhotoEditorSession | null>(null);
  let editState = $state<PhotoEditState>(createDefaultPhotoEditState(1920, 1080));
  let workspaceMode = $state<WorkspaceMode>('viewer');
  let activeTab = $state<InspectorTab>('adjust');
  let prefs = $state<PhotoViewerPrefs>(loadPhotoViewerPrefs());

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

  // Viewport, cursor-anchored zoom, 2D pan & Eagle-Eye minimap
  let stageEl = $state<HTMLDivElement | null>(null);
  let previewCanvasEl = $state<HTMLCanvasElement | null>(null);
  let filmstripScrollEl = $state<HTMLDivElement | null>(null);
  let stageWidth = $state(980);
  let stageHeight = $state(680);
  let fitMode = $state(true);
  let manualZoom = $state(1.0);
  let panX = $state(0);
  let panY = $state(0);
  let panning = $state(false);
  let panStartClient = { x: 0, y: 0 };
  let panStartOffset = { x: 0, y: 0 };
  let minimapDragging = $state(false);
  let showOriginal = $state(false);
  let alwaysOnTop = $state(false);
  let isFullscreen = $state(false);

  // Panels, overlays & modals
  let standaloneMode = $state(false);
  let openTabs = $state<PhotoViewerTab[]>([]);
  let activeTabId = $state('');
  let favoritePaths = $state<string[]>(loadPhotoFavorites());
  let showInfoDrawer = $state(false);
  let showBatchModal = $state(false);
  let showCollageModal = $state(false);
  let showFileAssocModal = $state(false);
  let showDuplicateModal = $state(false);
  let minimalMode = $state(false);
  let activeTiffPage = $state(0);
  let portraitBeauty = $state<PortraitBeautyConfig>(createDefaultPortraitBeautyConfig());
  let spotHealStrokes = $state<SpotHealStroke[]>([]);
  let batchInitialPaths = $state<string[]>([]);
  let showShortcutModal = $state(false);
  let showBackdropPopover = $state(false);
  let appThemeMode = $state<ThemePreference>(getSavedThemePreference() ?? 'system');
  let renameModalOpen = $state(false);
  let renameDraft = $state('');
  let renameInputEl = $state<HTMLInputElement | null>(null);
  let trashArmed = $state(false);
  let trashArmTimer: ReturnType<typeof setTimeout> | null = null;
  let icoLayerIndex = $state(0);
  let exportIcoSizes = $state<number[]>([16, 32, 48, 64, 128, 256]);
  let exportIcoBusy = $state(false);
  let printSheetOpen = $state(false);
  let printSheetPaths = $state<string[]>([]);
  let dedicatedPrintSheetUrl = $state<string | null>(null);
  let showGalleryWallModal = $state(false);
  let showArchiveGifModal = $state(false);
  let archiveGifInitialTab = $state<ArchiveGifStudioTab>('archive');
  let pendingLockedArchivePath = $state<string | null>(null);
  let showQuadCompareModal = $state(false);
  let showPsdLayersDrawer = $state(false);
  let activeArchive = $state<ArchiveInspectResult | null>(null);
  let activeArchiveEntryIndex = $state(0);
  let activeArchiveFolder = $state<string>('__ALL__');
  const archiveDecodeCache = new Map<string, ArchiveEntryDecodeResponse>();
  let cadOverlayOpen = $state(false);
  let rawPreviewDataUrl = $state<string | null>(null);
  let pdfExtracting = $state(false);
  let pdfPageIndex = $state(0);
  let pdfRenderedUrl = $state<string | null>(null);
  let pdfRenderedW = $state(0);
  let pdfRenderedH = $state(0);
  let pdfRendering = $state(false);
  let pdfZoom = $state(1.0);
  let pdfNativeIframeMode = $state(false);

  const isDocumentSession = $derived(
    session?.documentKind === 'pdf' || session?.documentKind === 'ofd'
  );
  const isPsdSession = $derived(isPsdPhotoPath(session?.sourcePath, session?.formatLabel));
  const filteredMainArchiveEntries = $derived.by(() => {
    if (!activeArchive) return [];
    if (activeArchiveFolder === '__ALL__') return activeArchive.entries;
    return activeArchive.entries.filter((e) => e.folderPath === activeArchiveFolder);
  });
  const activeArchiveFilteredPos = $derived(
    filteredMainArchiveEntries.findIndex((e) => e.index === activeArchiveEntryIndex)
  );
  const isCadDrawing = $derived(
    Boolean(
      session?.sourcePath &&
        (/\.(dxf|dwg)$/i.test(session.sourcePath) ||
          session.formatLabel === 'DXF' ||
          session.formatLabel === 'DWG')
    )
  );
  const isCurrentFavorited = $derived(
    Boolean(session?.sourcePath && favoritePaths.includes(session.sourcePath))
  );

  // Context menu state
  let contextMenu = $state<{ x: number; y: number } | null>(null);

  // Slideshow state (with local audio BGM & 5 transitions)
  let slideshowActive = $state(false);
  let slideshowTimer: ReturnType<typeof setInterval> | null = null;
  let slideAnimNonce = $state(0);
  let slideshowUltPrefs = $state<SlideshowUltimatePrefs>(loadSlideshowUltimatePrefs());
  let bgmAudioEl = $state<HTMLAudioElement | null>(null);
  let bgmObjectUrl = $state<string | null>(null);
  let bgmTrackName = $state('');
  let bgmLoading = $state(false);

  // Animated GIF / WebP / APNG playback & frame stepping state
  let animPaused = $state(false);
  let animFrameIndex = $state(0);
  let animStepUrl = $state<string | null>(null);
  let animStepping = $state(false);
  let animTimelineBarRef = $state<{
    togglePlayPause: () => Promise<void>;
    stepToFrame: (targetIndex: number) => Promise<void>;
  } | null>(null);

  // Live Pixel Eyedropper Loupe (`K`)
  let eyedropperActive = $state(false);
  let eyedropperSample = $state<{
    screenX: number;
    screenY: number;
    imgX: number;
    imgY: number;
    hex: string;
    rgb: string;
    hsl: string;
  } | null>(null);
  let loupeCanvasEl = $state<HTMLCanvasElement | null>(null);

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

  // Derived sorted sibling list & navigation state
  const sortedSiblings = $derived(
    sortAndFilterSiblings(session?.siblings ?? [], prefs.sortField, prefs.sortAsc, '')
  );
  const siblingCount = $derived(sortedSiblings.length);
  const activeSortedIndex = $derived.by(() => {
    const src = session?.sourcePath;
    if (!src || sortedSiblings.length === 0) return -1;
    const exact = sortedSiblings.findIndex((s) => s.path === src);
    if (exact >= 0) return exact;
    const fname = session?.fileName;
    return fname ? sortedSiblings.findIndex((s) => s.fileName === fname) : -1;
  });
  const canStepPrev = $derived(
    activeArchive
      ? filteredMainArchiveEntries.length > 1 &&
          (prefs.loopNavigation || activeArchiveFilteredPos > 0)
      : siblingCount > 1 && (prefs.loopNavigation || activeSortedIndex > 0)
  );
  const canStepNext = $derived(
    activeArchive
      ? filteredMainArchiveEntries.length > 1 &&
          (prefs.loopNavigation ||
            (activeArchiveFilteredPos >= 0 &&
              activeArchiveFilteredPos < filteredMainArchiveEntries.length - 1))
      : siblingCount > 1 &&
          (prefs.loopNavigation || (activeSortedIndex >= 0 && activeSortedIndex < siblingCount - 1))
  );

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
  const displayCanvasNaturalW = $derived(
    workspaceMode === 'editor' && activeTab === 'crop' ? baseDims.width : totalOutputW
  );
  const displayCanvasNaturalH = $derived(
    workspaceMode === 'editor' && activeTab === 'crop' ? baseDims.height : totalOutputH
  );

  const effectiveZoom = $derived.by(() => {
    if (!fitMode) return manualZoom;
    const padX = workspaceMode === 'viewer' ? 32 : 56;
    const padY = workspaceMode === 'viewer' ? 32 : 56;
    const availW = Math.max(120, stageWidth - padX);
    const availH = Math.max(120, stageHeight - padY);
    const ratio = Math.min(
      availW / Math.max(1, displayCanvasNaturalW),
      availH / Math.max(1, displayCanvasNaturalH)
    );
    // In viewer fit mode, avoid blowing tiny icons up past 100% by default unless user zooms
    return Math.min(workspaceMode === 'viewer' ? 1.0 : 2.5, Math.max(0.05, ratio));
  });

  const displayCssW = $derived(Math.max(1, Math.round(displayCanvasNaturalW * effectiveZoom)));
  const displayCssH = $derived(Math.max(1, Math.round(displayCanvasNaturalH * effectiveZoom)));

  const minimapRect = $derived(
    computeMinimapViewportRect(panX, panY, displayCssW, displayCssH, stageWidth, stageHeight)
  );
  const canPanCanvas = $derived(
    workspaceMode === 'viewer' &&
      !eyedropperActive &&
      (displayCssW > stageWidth + 4 || displayCssH > stageHeight + 4)
  );

  // Whether we should show the live native animated <img> layer instead of static canvas
  const showAnimatedLiveLayer = $derived(
    Boolean(
      workspaceMode === 'viewer' &&
        session?.isAnimated &&
        session.rawMediaToken &&
        !dirty &&
        !eyedropperActive &&
        !animPaused &&
        !animStepUrl
    )
  );
  const animCssTransform = $derived.by(() => {
    const parts: string[] = [];
    if (editState.transform.flipH) parts.push('scaleX(-1)');
    if (editState.transform.flipV) parts.push('scaleY(-1)');
    if (editState.transform.rotate90 !== 0) parts.push(`rotate(${editState.transform.rotate90}deg)`);
    return parts.length > 0 ? parts.join(' ') : 'none';
  });

  const selectedExportSpec = $derived(
    EXPORT_FORMATS.find((f) => f.id === exportFormat) ?? EXPORT_FORMATS[0]
  );

  function updatePrefs(patch: Partial<PhotoViewerPrefs>): void {
    prefs = { ...prefs, ...patch };
    savePhotoViewerPrefs(prefs);
  }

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

  function resetPanAndFit(): void {
    fitMode = true;
    panX = 0;
    panY = 0;
  }

  function setZoomAtAnchor(nextZoomRaw: number, anchorOffsetX = 0, anchorOffsetY = 0): void {
    const oldZoom = effectiveZoom;
    const nextZoom = clampViewerZoom(nextZoomRaw);
    const anchored = computeCursorAnchoredZoom(
      oldZoom,
      nextZoom,
      panX,
      panY,
      anchorOffsetX,
      anchorOffsetY
    );
    fitMode = false;
    manualZoom = Number(nextZoom.toFixed(3));
    const nextW = Math.max(1, Math.round(displayCanvasNaturalW * nextZoom));
    const nextH = Math.max(1, Math.round(displayCanvasNaturalH * nextZoom));
    const clamped = clampPanOffset(anchored.panX, anchored.panY, nextW, nextH, stageWidth, stageHeight);
    panX = clamped.panX;
    panY = clamped.panY;
  }

  function toggleFitOrActualSize(): void {
    if (fitMode || Math.abs(effectiveZoom - 1.0) > 0.04) {
      fitMode = false;
      manualZoom = 1.0;
      panX = 0;
      panY = 0;
      flashToast('1:1 原始像素尺寸 (100%)');
    } else {
      resetPanAndFit();
      flashToast('自适应窗口完整显示');
    }
  }

  let hydrateSeq = 0;

  async function hydrateSession(
    next: PhotoEditorSession | null,
    opts?: { keepArchive?: boolean }
  ): Promise<void> {
    const seq = ++hydrateSeq;
    if (!opts?.keepArchive) {
      activeArchive = null;
      activeArchiveEntryIndex = 0;
      activeArchiveFolder = '__ALL__';
      archiveDecodeCache.clear();
    }
    if (!isPsdPhotoPath(next?.sourcePath, next?.formatLabel)) {
      showPsdLayersDrawer = false;
    }
    session = next;
    loadError = '';
    overwriteArmed = false;
    trashArmed = false;
    textDraftOpen = false;
    selectedAnnotId = null;
    drawingAnnot = null;
    contextMenu = null;
    animPaused = false;
    animFrameIndex = 0;
    animStepUrl = null;
    icoLayerIndex = 0;
    rawPreviewDataUrl = null;
    pdfPageIndex = 0;
    pdfRenderedUrl = null;
    pdfRenderedW = 0;
    pdfRenderedH = 0;
    pdfZoom = 1.0;
    pdfNativeIframeMode = false;
    cadOverlayOpen = Boolean(
      next?.sourcePath &&
        (/\.(dxf|dwg)$/i.test(next.sourcePath) ||
          next.formatLabel === 'DXF' ||
          next.formatLabel === 'DWG')
    );
    historyStack.clear();
    syncHistoryFlags();
    dirty = false;
    resetPanAndFit();
    showOriginal = false;
    slideAnimNonce += 1;

    if (!next) {
      sourceImage = null;
      srcWidth = 0;
      srcHeight = 0;
      stopSlideshow();
      if (isTauriRuntime()) {
        void getCurrentWindow().setTitle('瞬贴 PinShot 极速看图 · 照片工作台');
      }
      return;
    }

    const tabUpdate = upsertViewerTab(openTabs, next);
    openTabs = tabUpdate.tabs;
    activeTabId = tabUpdate.activeTabId;

    // PDF / OFD multi-page document mode: skip raster decoding and open directly in Document Reader
    if (next.documentKind === 'pdf' || next.documentKind === 'ofd') {
      workspaceMode = 'viewer';
      sourceImage = null;
      srcWidth = next.originalWidth || 1200;
      srcHeight = next.originalHeight || 1600;
      loadingPhoto = false;
      if (isTauriRuntime()) {
        void getCurrentWindow().setTitle(
          `${next.fileName} (${next.formatLabel} · ${next.multiPageCount ?? 1}页) — 极速看图 · 瞬贴 PinShot`
        );
      }
      if (next.documentKind === 'pdf' && next.sourcePath && isTauriRuntime()) {
        void renderNativePdfPage(0);
      } else if (next.documentKind === 'pdf') {
        pdfNativeIframeMode = true;
      }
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
        const counter =
          next.siblings.length > 1 && next.currentSiblingIndex >= 0
            ? `[${next.currentSiblingIndex + 1}/${next.siblings.length}] `
            : '';
        void getCurrentWindow().setTitle(
          `${counter}${next.fileName} (${next.originalWidth}×${next.originalHeight}) — 极速看图 · 瞬贴 PinShot`
        );
      }
      await tick();
      if (seq !== hydrateSeq) return;
      schedulePreviewRender(false);
      scrollActiveFilmstripIntoView();
      prefetchAdjacentSiblings();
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

  function scrollActiveFilmstripIntoView(): void {
    if (!filmstripScrollEl) return;
    const activeEl = filmstripScrollEl.querySelector('.pe-thumb-item.active');
    if (activeEl instanceof HTMLElement) {
      activeEl.scrollIntoView({
        behavior: preferredScrollBehavior(),
        inline: 'center',
        block: 'nearest',
      });
    }
  }

  function prefetchAdjacentSiblings(): void {
    if (sortedSiblings.length <= 1 || activeSortedIndex < 0) return;
    const nextIdx = (activeSortedIndex + 1) % sortedSiblings.length;
    const nextEntry = sortedSiblings[nextIdx];
    if (nextEntry && nextEntry.path !== session?.sourcePath) {
      void photoPrefetchSibling(nextEntry.path);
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
      renderPreviewNow(isInteractive ? 960 : 2560);
      if (isInteractive) {
        refinePreviewTimer = setTimeout(() => {
          refinePreviewTimer = null;
          if (!sliderSnapshotTaken && cropDragKind === null) {
            renderPreviewNow(2560);
          }
        }, 120);
      }
    });
  }

  function hasActivePortraitBeauty(): boolean {
    return (
      portraitBeauty.smooth > 0 ||
      portraitBeauty.whiten > 0 ||
      portraitBeauty.rosy > 0 ||
      portraitBeauty.eyeBrighten > 0 ||
      portraitBeauty.outfitPreset !== 'none' ||
      spotHealStrokes.length > 0
    );
  }

  function applyBeautyAndOutfitToCanvas(canvas: HTMLCanvasElement): void {
    if (!hasActivePortraitBeauty()) return;
    const w = canvas.width;
    const h = canvas.height;
    if (w <= 0 || h <= 0) return;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;

    if (
      portraitBeauty.smooth > 0 ||
      portraitBeauty.whiten > 0 ||
      portraitBeauty.rosy > 0 ||
      portraitBeauty.eyeBrighten > 0 ||
      spotHealStrokes.length > 0
    ) {
      const imgData = ctx.getImageData(0, 0, w, h);
      if (
        portraitBeauty.smooth > 0 ||
        portraitBeauty.whiten > 0 ||
        portraitBeauty.rosy > 0 ||
        portraitBeauty.eyeBrighten > 0
      ) {
        applyPortraitBeautyToRgba(imgData.data, w, h, portraitBeauty);
      }
      for (const stroke of spotHealStrokes) {
        applySpotHealToRgba(imgData.data, w, h, {
          x: stroke.x * w,
          y: stroke.y * h,
          radius: Math.max(2, Math.round(stroke.radius * Math.min(w, h))),
        });
      }
      ctx.putImageData(imgData, 0, 0);
    }
    if (portraitBeauty.outfitPreset !== 'none') {
      drawIdPhotoOutfitOverlay(ctx, w, h, portraitBeauty.outfitPreset);
    }
  }

  function renderPreviewNow(previewMaxEdge = 2560): void {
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
        skipCrop: workspaceMode === 'editor' && activeTab === 'crop',
        selectedAnnotationId:
          workspaceMode === 'editor' && activeTab === 'annotate' ? selectedAnnotId : null,
        showSelectionChrome:
          workspaceMode === 'editor' && activeTab === 'annotate' && !showOriginal,
      }
    );
    if (!showOriginal) {
      applyBeautyAndOutfitToCanvas(previewCanvasEl);
    }
  }

  $effect(() => {
    void sourceImage;
    void srcWidth;
    void srcHeight;
    void workspaceMode;
    void activeTab;
    void showOriginal;
    void selectedAnnotId;
    void drawingAnnot;
    void showAnimatedLiveLayer;
    void portraitBeauty.smooth;
    void portraitBeauty.whiten;
    void portraitBeauty.rosy;
    void portraitBeauty.eyeBrighten;
    void portraitBeauty.outfitPreset;
    void spotHealStrokes;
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
    if (workspaceMode !== 'gallery') {
      schedulePreviewRender();
    }
  });

  // Clamp pan whenever stage or zoom changes
  $effect(() => {
    const clamped = clampPanOffset(panX, panY, displayCssW, displayCssH, stageWidth, stageHeight);
    if (clamped.panX !== panX) panX = clamped.panX;
    if (clamped.panY !== panY) panY = clamped.panY;
  });

  // ---------- Photo Navigation, Archive Direct Streaming & Long-Tail Format Opening ----------

  function createBlankPhotoExif(): PhotoExifMetadata {
    return {
      hasExif: false,
      cameraMake: '',
      cameraModel: '',
      lensModel: '',
      dateTaken: '',
      exposureTime: '',
      fNumber: '',
      iso: null,
      focalLength: '',
      focalLength35mm: '',
      exposureBias: '',
      flash: '',
      whiteBalance: '',
      meteringMode: '',
      colorSpace: 'sRGB',
      software: '',
      dpiX: null,
      dpiY: null,
      gpsLat: null,
      gpsLon: null,
    };
  }

  function extractParentDir(filePath: string): string | null {
    const slash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
    return slash > 0 ? filePath.slice(0, slash) : null;
  }

  function openArchiveGifStudio(tab: ArchiveGifStudioTab): void {
    contextMenu = null;
    archiveGifInitialTab = tab;
    showArchiveGifModal = true;
  }

  function prefetchNextArchiveEntry(archive: ArchiveInspectResult, currentIndex: number): void {
    const list =
      activeArchiveFolder === '__ALL__'
        ? archive.entries
        : archive.entries.filter((e) => e.folderPath === activeArchiveFolder);
    if (list.length <= 1) return;
    const pos = list.findIndex((e) => e.index === currentIndex);
    if (pos < 0) return;
    const nextEntry = list[(pos + 1) % list.length];
    if (!nextEntry) return;
    const cacheKey = `${archive.archivePath}::${nextEntry.entryPath}`;
    if (archiveDecodeCache.has(cacheKey)) return;
    void photoDecodeArchiveEntry(archive.archivePath, nextEntry.entryPath, 2560)
      .then((res) => {
        if (archiveDecodeCache.size >= 24) {
          const oldest = archiveDecodeCache.keys().next().value;
          if (typeof oldest === 'string') archiveDecodeCache.delete(oldest);
        }
        archiveDecodeCache.set(cacheKey, res);
      })
      .catch(() => {});
  }

  async function loadAndHydrateArchiveEntry(
    archive: ArchiveInspectResult,
    entryIndex: number,
    preDecoded?: ArchiveEntryDecodeResponse
  ): Promise<void> {
    const entry = archive.entries.find((e) => e.index === entryIndex) ?? archive.entries[0];
    if (!entry) return;
    activeArchive = archive;
    activeArchiveEntryIndex = entry.index;
    const cacheKey = `${archive.archivePath}::${entry.entryPath}`;
    let decoded = preDecoded ?? archiveDecodeCache.get(cacheKey);
    if (!decoded) {
      loadingPhoto = true;
      decoded = await photoDecodeArchiveEntry(archive.archivePath, entry.entryPath, 2560);
    }
    if (archiveDecodeCache.size >= 24) {
      const oldest = archiveDecodeCache.keys().next().value;
      if (typeof oldest === 'string') archiveDecodeCache.delete(oldest);
    }
    archiveDecodeCache.set(cacheKey, decoded);

    const syntheticSession: PhotoEditorSession = {
      sessionId: `archive_${Date.now()}_${entry.index}`,
      frameId: decoded.frameId,
      sourcePath: null,
      fileName: entry.fileName,
      formatLabel: `${archive.archiveFormat} · ${decoded.formatLabel}`,
      width: decoded.width,
      height: decoded.height,
      originalWidth: decoded.originalWidth,
      originalHeight: decoded.originalHeight,
      fileSizeBytes: entry.uncompressedBytes || entry.compressedBytes,
      exifOrientation: 1,
      canOverwriteOriginal: false,
      svgDataUrl: decoded.dataUrl,
      siblings: session?.siblings ?? [],
      currentSiblingIndex: -1,
      openedAt: Date.now(),
      isAnimated: false,
      frameCount: 1,
      frameDelaysMs: [],
      rawMediaToken: null,
      exif: createBlankPhotoExif(),
      createdAtMs: Date.now(),
      modifiedAtMs: Date.now(),
      folderPath: extractParentDir(archive.archivePath),
    };
    await hydrateSession(syntheticSession, { keepArchive: true });
    prefetchNextArchiveEntry(archive, entry.index);
  }

  async function openArchiveDirectly(archivePath: string): Promise<void> {
    loadingPhoto = true;
    loadError = '';
    try {
      const info = await photoInspectArchive(archivePath);
      activeArchiveFolder = '__ALL__';
      archiveDecodeCache.clear();
      workspaceMode = 'viewer';
      await loadAndHydrateArchiveEntry(info, info.entries[0]?.index ?? 0);
      flashToast(
        `已直读打开图包「${info.archiveName}」（共 ${info.totalImages} 张，零临时文件残留）`
      );
    } catch (err) {
      loadingPhoto = false;
      if (isArchivePasswordRequiredError(err)) {
        pendingLockedArchivePath = archivePath;
        archiveGifInitialTab = 'archive';
        showArchiveGifModal = true;
        flashToast('该压缩包已加密，请输入密码在内存中安全解锁');
        return;
      }
      throw err;
    }
  }

  function exitArchiveMode(): void {
    activeArchive = null;
    activeArchiveEntryIndex = 0;
    activeArchiveFolder = '__ALL__';
    archiveDecodeCache.clear();
    flashToast('已退出压缩包直读模式');
  }

  async function stepArchivePage(delta: -1 | 1): Promise<void> {
    if (!activeArchive || filteredMainArchiveEntries.length <= 1) return;
    const curPos = activeArchiveFilteredPos >= 0 ? activeArchiveFilteredPos : 0;
    let nextPos = curPos + delta;
    if (nextPos < 0) {
      if (!prefs.loopNavigation) return;
      nextPos = filteredMainArchiveEntries.length - 1;
    } else if (nextPos >= filteredMainArchiveEntries.length) {
      if (!prefs.loopNavigation) return;
      nextPos = 0;
    }
    const target = filteredMainArchiveEntries[nextPos];
    if (target) {
      await loadAndHydrateArchiveEntry(activeArchive, target.index);
    }
  }

  async function openPathWithProFallback(targetPath: string): Promise<void> {
    if (isArchivePhotoPath(targetPath) || isExtendedArchivePathV18(targetPath)) {
      await openArchiveDirectly(targetPath);
      return;
    }
    loadingPhoto = true;
    try {
      const next = await openPhotoInEditor(targetPath);
      await hydrateSession(next);
    } catch (primaryErr) {
      if (!isTauriRuntime() && !isLongTailProPhotoPath(targetPath)) {
        throw primaryErr;
      }
      const pro = await photoDecodeProFormatPreview(targetPath, 3200);
      const parentDir = extractParentDir(targetPath);
      const keepSiblings =
        parentDir && session?.folderPath === parentDir ? session.siblings : [];
      const curSibIdx = keepSiblings.findIndex((s) => s.path === targetPath);
      const fallbackSession: PhotoEditorSession = {
        sessionId: `pro_${Date.now()}`,
        frameId: pro.frameId,
        sourcePath: targetPath,
        fileName: pro.fileName,
        formatLabel: pro.formatLabel,
        width: pro.width,
        height: pro.height,
        originalWidth: pro.originalWidth,
        originalHeight: pro.originalHeight,
        fileSizeBytes: pro.fileSizeBytes,
        exifOrientation: 1,
        canOverwriteOriginal: false,
        svgDataUrl: pro.pngDataUrl,
        siblings: keepSiblings,
        currentSiblingIndex: curSibIdx,
        openedAt: Date.now(),
        isAnimated: false,
        frameCount: 1,
        frameDelaysMs: [],
        rawMediaToken: null,
        exif: createBlankPhotoExif(),
        createdAtMs: Date.now(),
        modifiedAtMs: Date.now(),
        folderPath: parentDir,
      };
      await hydrateSession(fallbackSession);
      if (pro.psdLayers.length > 0) {
        showPsdLayersDrawer = true;
      }
    }
  }

  async function handlePsdCompositeUpdated(comp: PsdCompositeResponse): Promise<void> {
    try {
      const img = await loadImageElement(comp.pngDataUrl);
      sourceImage = img;
      srcWidth = comp.width || img.naturalWidth || srcWidth;
      srcHeight = comp.height || img.naturalHeight || srcHeight;
      if (session) {
        session = {
          ...session,
          frameId: comp.frameId,
          svgDataUrl: comp.pngDataUrl,
          width: srcWidth,
          height: srcHeight,
        };
      }
      schedulePreviewRender(false);
    } catch (err) {
      flashToast(`更新 PSD 图层画面失败：${errMsg(err)}`);
    }
  }

  async function handlePickPhoto(): Promise<void> {
    try {
      const picked = isTauriRuntime()
        ? await pickPhotoOrArchivePath('选择要查看的照片、专业图像、文档或漫画压缩包')
        : await pickLocalImagePath('选择要查看或编辑的照片');
      if (!picked) return;
      await openPathWithProFallback(picked);
    } catch (err) {
      loadingPhoto = false;
      flashToast(`打开照片失败：${errMsg(err)}`);
    }
  }

  async function handlePickFolder(): Promise<void> {
    try {
      const dir = await pickDirectoryPath('选择包含照片的相册文件夹');
      if (!dir) return;
      loadingPhoto = true;
      const next = await openPhotoFolderInViewer(dir);
      await hydrateSession(next);
      workspaceMode = 'gallery';
    } catch (err) {
      loadingPhoto = false;
      flashToast(`打开文件夹失败：${errMsg(err)}`);
    }
  }

  async function handleOpenPath(path: string): Promise<void> {
    try {
      await openPathWithProFallback(path);
    } catch (err) {
      loadingPhoto = false;
      flashToast(`切换照片失败：${errMsg(err)}`);
    }
  }

  async function handleStepSibling(delta: -1 | 1): Promise<void> {
    if (activeArchive) {
      await stepArchivePage(delta);
      return;
    }
    if (sortedSiblings.length <= 1 || activeSortedIndex < 0) return;
    let nextIdx = activeSortedIndex + delta;
    if (nextIdx < 0) {
      if (!prefs.loopNavigation) return;
      nextIdx = sortedSiblings.length - 1;
    } else if (nextIdx >= sortedSiblings.length) {
      if (!prefs.loopNavigation) return;
      nextIdx = 0;
    }
    await handleOpenPath(sortedSiblings[nextIdx].path);
  }

  // ---------- Slideshow Controller (5 Transitions + Local Audio BGM) ----------

  function updateSlideshowUltPrefs(patch: Partial<SlideshowUltimatePrefs>): void {
    slideshowUltPrefs = { ...slideshowUltPrefs, ...patch };
    saveSlideshowUltimatePrefs(slideshowUltPrefs);
    if (bgmAudioEl) {
      bgmAudioEl.volume = slideshowUltPrefs.bgmVolume;
      bgmAudioEl.muted = slideshowUltPrefs.bgmMuted;
    }
  }

  async function loadSlideshowBgmFromPath(audioPath: string, silent = false): Promise<void> {
    if (!audioPath || bgmLoading) return;
    bgmLoading = true;
    try {
      const res = await photoReadAudioDataUrl(audioPath);
      if (bgmObjectUrl) {
        URL.revokeObjectURL(bgmObjectUrl);
      }
      const objUrl = dataUrlToObjectUrl(res.dataUrl);
      bgmObjectUrl = objUrl;
      bgmTrackName = res.fileName;
      updateSlideshowUltPrefs({
        lastBgmPath: audioPath,
        lastBgmName: res.fileName,
      });
      await tick();
      if (bgmAudioEl) {
        bgmAudioEl.volume = slideshowUltPrefs.bgmVolume;
        bgmAudioEl.muted = slideshowUltPrefs.bgmMuted;
        if (slideshowActive) {
          void bgmAudioEl.play().catch(() => {});
        }
      }
      if (!silent) {
        flashToast(`已加载幻灯片配乐「${res.fileName}」`);
      }
    } catch (err) {
      if (!silent) {
        flashToast(`读取配乐音频失败：${errMsg(err)}`);
      }
    } finally {
      bgmLoading = false;
    }
  }

  async function handlePickSlideshowBgm(): Promise<void> {
    const picked = await pickSlideshowAudioPath('选择幻灯片本地背景音乐');
    if (!picked) return;
    await loadSlideshowBgmFromPath(picked, false);
  }

  function clearSlideshowBgm(): void {
    if (bgmAudioEl) {
      bgmAudioEl.pause();
      bgmAudioEl.currentTime = 0;
    }
    if (bgmObjectUrl) {
      URL.revokeObjectURL(bgmObjectUrl);
    }
    bgmObjectUrl = null;
    bgmTrackName = '';
    updateSlideshowUltPrefs({ lastBgmPath: '', lastBgmName: '' });
    flashToast('已移除幻灯片背景音乐');
  }

  function stopSlideshow(): void {
    slideshowActive = false;
    if (slideshowTimer) {
      clearInterval(slideshowTimer);
      slideshowTimer = null;
    }
    if (bgmAudioEl) {
      bgmAudioEl.pause();
    }
  }

  function startSlideshow(): void {
    const playableCount = activeArchive
      ? filteredMainArchiveEntries.length
      : sortedSiblings.length;
    if (playableCount <= 1) {
      flashToast('当前目录或图包仅有 1 张图片，打开多张图片的文件夹或压缩包即可放映幻灯片');
      return;
    }
    workspaceMode = 'viewer';
    eyedropperActive = false;
    showBackdropPopover = false;
    contextMenu = null;
    slideshowActive = true;
    restartSlideshowTimer();
    if (bgmObjectUrl && bgmAudioEl) {
      bgmAudioEl.volume = slideshowUltPrefs.bgmVolume;
      bgmAudioEl.muted = slideshowUltPrefs.bgmMuted;
      void bgmAudioEl.play().catch(() => {});
    } else if (slideshowUltPrefs.lastBgmPath && isTauriRuntime()) {
      void loadSlideshowBgmFromPath(slideshowUltPrefs.lastBgmPath, true);
    }
    flashToast(`已开始幻灯片放映（每 ${prefs.slideshowIntervalSec} 秒切换，按 Esc 退出）`);
  }

  function restartSlideshowTimer(): void {
    if (slideshowTimer) {
      clearInterval(slideshowTimer);
      slideshowTimer = null;
    }
    if (!slideshowActive) return;
    slideshowTimer = setInterval(() => {
      if (loadingPhoto) return;
      if (activeArchive) {
        if (filteredMainArchiveEntries.length <= 1) return;
        if (prefs.slideshowRandom) {
          let randIdx = Math.floor(Math.random() * filteredMainArchiveEntries.length);
          if (randIdx === activeArchiveFilteredPos && filteredMainArchiveEntries.length > 1) {
            randIdx = (randIdx + 1) % filteredMainArchiveEntries.length;
          }
          const entry = filteredMainArchiveEntries[randIdx];
          if (entry) void loadAndHydrateArchiveEntry(activeArchive, entry.index);
        } else {
          if (
            !prefs.loopNavigation &&
            activeArchiveFilteredPos >= filteredMainArchiveEntries.length - 1
          ) {
            stopSlideshow();
            flashToast('幻灯片放映已播放到最后一张');
            return;
          }
          void stepArchivePage(1);
        }
        return;
      }
      if (sortedSiblings.length <= 1) return;
      if (prefs.slideshowRandom) {
        let randIdx = Math.floor(Math.random() * sortedSiblings.length);
        if (randIdx === activeSortedIndex && sortedSiblings.length > 1) {
          randIdx = (randIdx + 1) % sortedSiblings.length;
        }
        void handleOpenPath(sortedSiblings[randIdx].path);
      } else {
        if (!prefs.loopNavigation && activeSortedIndex >= sortedSiblings.length - 1) {
          stopSlideshow();
          flashToast('幻灯片放映已播放到最后一张');
          return;
        }
        void handleStepSibling(1);
      }
    }, Math.max(1, prefs.slideshowIntervalSec) * 1000);
  }

  function toggleSlideshow(): void {
    if (slideshowActive) {
      stopSlideshow();
      flashToast('已暂停幻灯片放映');
    } else {
      startSlideshow();
    }
  }

  // ---------- Animated GIF / APNG / WebP Frame Stepper & Timeline Handler ----------

  async function handleAnimTimelineFrameDisplay(
    dataUrl: string | null,
    frameIndex: number,
    isPaused: boolean
  ): Promise<void> {
    animPaused = isPaused;
    animFrameIndex = frameIndex;
    if (!dataUrl) {
      animStepUrl = null;
      return;
    }
    try {
      const img = await loadImageElement(dataUrl);
      animStepUrl = dataUrl;
      sourceImage = img;
      srcWidth = img.naturalWidth || srcWidth;
      srcHeight = img.naturalHeight || srcHeight;
      schedulePreviewRender(false);
    } catch (err) {
      flashToast(`显示第 ${frameIndex + 1} 帧失败：${errMsg(err)}`);
    }
  }

  async function stepAnimationFrame(targetIndex: number): Promise<void> {
    if (animTimelineBarRef) {
      await animTimelineBarRef.stepToFrame(targetIndex);
      return;
    }
    if (!session?.sourcePath || !session.isAnimated || animStepping) return;
    const total = Math.max(1, session.frameCount);
    const wrapped = ((targetIndex % total) + total) % total;
    animPaused = true;
    animFrameIndex = wrapped;

    animStepping = true;
    try {
      const fid = await photoExtractAnimationFrame(session.sourcePath, wrapped);
      const url = frameUrl(fid);
      await handleAnimTimelineFrameDisplay(url, wrapped, true);
    } catch (err) {
      flashToast(`提取第 ${wrapped + 1} 帧失败：${errMsg(err)}`);
    } finally {
      animStepping = false;
    }
  }

  function toggleAnimationPlayPause(): void {
    if (!session?.isAnimated) return;
    if (animTimelineBarRef) {
      void animTimelineBarRef.togglePlayPause();
      return;
    }
    if (animPaused) {
      animPaused = false;
      animStepUrl = null;
      flashToast('继续播放动图');
    } else {
      void stepAnimationFrame(animFrameIndex);
    }
  }

  // ---------- OS Integration: Wallpaper, Rename, Trash, Reveal, Print, Pin-On-Top, Fullscreen ----------

  async function handleSetWallpaper(): Promise<void> {
    if (!session?.sourcePath || busyLabel) {
      flashToast('请先保存本地图片后再设为桌面壁纸');
      return;
    }
    busyLabel = '正在应用桌面壁纸…';
    try {
      const label = await photoSetWallpaper(session.sourcePath);
      flashToast(`已将 ${label} 设为系统桌面壁纸`);
    } catch (err) {
      flashToast(`设置壁纸失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  function openRenameModal(): void {
    if (!session?.sourcePath) {
      flashToast('仅支持重命名本地磁盘上的图片文件');
      return;
    }
    contextMenu = null;
    renameDraft = session.fileName;
    renameModalOpen = true;
    void tick().then(() => {
      if (renameInputEl) {
        renameInputEl.focus();
        const dot = renameDraft.lastIndexOf('.');
        renameInputEl.setSelectionRange(0, dot > 0 ? dot : renameDraft.length);
      }
    });
  }

  async function commitRename(): Promise<void> {
    if (!session?.sourcePath) return;
    const nextName = renameDraft.trim();
    if (!nextName || nextName === session.fileName) {
      renameModalOpen = false;
      return;
    }
    busyLabel = '正在重命名文件…';
    try {
      const updated = await photoRenameFile(session.sourcePath, nextName);
      renameModalOpen = false;
      await hydrateSession(updated);
      flashToast(`已重命名为 ${updated.fileName}`);
    } catch (err) {
      flashToast(`重命名失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleTrashCurrentPhoto(): Promise<void> {
    if (!session?.sourcePath || busyLabel) return;
    if (!trashArmed) {
      trashArmed = true;
      if (trashArmTimer) clearTimeout(trashArmTimer);
      trashArmTimer = setTimeout(() => {
        trashArmed = false;
      }, 4000);
      flashToast('再次点击「回收站」或按 Delete 确认移入系统回收站（可恢复）');
      return;
    }
    trashArmed = false;
    busyLabel = '正在安全移入回收站…';
    try {
      const next = await photoTrashFile(session.sourcePath);
      await hydrateSession(next);
      flashToast('已安全移入系统回收站');
    } catch (err) {
      flashToast(`移入回收站失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleRevealInFolder(): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      await photoRevealInFolder(session.sourcePath);
    } catch (err) {
      flashToast(`打开文件夹失败：${errMsg(err)}`);
    }
  }

  function handlePrintPhoto(): void {
    if (!session) return;
    openMultiUpPrintModal();
  }

  async function handleToggleAlwaysOnTop(): Promise<void> {
    const next = !alwaysOnTop;
    alwaysOnTop = next;
    if (isTauriRuntime()) {
      try {
        await getCurrentWindow().setAlwaysOnTop(next);
      } catch {
        alwaysOnTop = !next;
        return;
      }
    }
    flashToast(next ? '看图窗口已置顶' : '已取消窗口置顶');
  }

  async function handleToggleFullscreen(): Promise<void> {
    if (!isTauriRuntime()) {
      isFullscreen = !isFullscreen;
      return;
    }
    try {
      const win = getCurrentWindow();
      const cur = await win.isFullscreen();
      await win.setFullscreen(!cur);
      isFullscreen = !cur;
    } catch {
      // Ignore outside Tauri
    }
  }

  // ---------- Pixel Eyedropper Loupe (`K`) ----------

  function updateEyedropperAt(e: PointerEvent): void {
    if (!eyedropperActive || !previewCanvasEl || !stageEl) return;
    const rect = previewCanvasEl.getBoundingClientRect();
    const stageRect = stageEl.getBoundingClientRect();
    if (
      e.clientX < rect.left ||
      e.clientX > rect.right ||
      e.clientY < rect.top ||
      e.clientY > rect.bottom
    ) {
      eyedropperSample = null;
      return;
    }
    const ctx = previewCanvasEl.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;
    const cx = Math.min(
      previewCanvasEl.width - 1,
      Math.max(0, Math.floor(((e.clientX - rect.left) / rect.width) * previewCanvasEl.width))
    );
    const cy = Math.min(
      previewCanvasEl.height - 1,
      Math.max(0, Math.floor(((e.clientY - rect.top) / rect.height) * previewCanvasEl.height))
    );
    const px = ctx.getImageData(cx, cy, 1, 1).data;
    const hex = rgbToHex(px[0], px[1], px[2]);
    const rgb = `RGB(${px[0]}, ${px[1]}, ${px[2]})`;
    const hsl = rgbToHslText(px[0], px[1], px[2]);

    const imgX = Math.round((cx / Math.max(1, previewCanvasEl.width)) * displayCanvasNaturalW);
    const imgY = Math.round((cy / Math.max(1, previewCanvasNaturalHSafe())) * displayCanvasNaturalH);
    const localX = e.clientX - stageRect.left;
    const localY = e.clientY - stageRect.top;
    const screenX = localX + 180 > stageRect.width ? localX - 168 : localX + 18;
    const screenY = localY + 170 > stageRect.height ? localY - 162 : localY + 18;

    eyedropperSample = { screenX, screenY, imgX, imgY, hex, rgb, hsl };

    // Draw 11x11 crisp pixel grid on loupe canvas
    void tick().then(() => {
      if (!loupeCanvasEl || !previewCanvasEl) return;
      const lctx = loupeCanvasEl.getContext('2d');
      if (!lctx) return;
      lctx.imageSmoothingEnabled = false;
      lctx.fillStyle = '#0f172a';
      lctx.fillRect(0, 0, 110, 110);
      lctx.drawImage(previewCanvasEl, cx - 5, cy - 5, 11, 11, 0, 0, 110, 110);
      lctx.strokeStyle = 'rgba(255,255,255,0.22)';
      lctx.lineWidth = 1;
      for (let i = 1; i < 11; i++) {
        lctx.beginPath();
        lctx.moveTo(i * 10 + 0.5, 0);
        lctx.lineTo(i * 10 + 0.5, 110);
        lctx.moveTo(0, i * 10 + 0.5);
        lctx.lineTo(110, i * 10 + 0.5);
        lctx.stroke();
      }
      lctx.strokeStyle = '#ffffff';
      lctx.lineWidth = 2;
      lctx.strokeRect(50, 50, 10, 10);
    });
  }

  function previewCanvasNaturalHSafe(): number {
    return previewCanvasEl ? Math.max(1, previewCanvasEl.height) : 1;
  }

  async function handleEyedropperClick(): Promise<void> {
    if (!eyedropperActive || !eyedropperSample) return;
    await copyTextToClipboard(eyedropperSample.hex);
    flashToast(`已取色并复制 ${eyedropperSample.hex} · ${eyedropperSample.rgb}`);
  }

  // ---------- Stage Wheel, 2D Pan & Eagle-Eye Minimap Handlers ----------

  function onStageWheel(e: WheelEvent): void {
    if (!sourceImage || workspaceMode === 'gallery') return;
    const shouldZoom =
      workspaceMode === 'editor'
        ? e.ctrlKey || e.metaKey
        : prefs.wheelMode === 'zoom' || e.ctrlKey || e.metaKey;

    if (shouldZoom) {
      e.preventDefault();
      const stageRect = stageEl?.getBoundingClientRect();
      const offsetX = stageRect ? e.clientX - (stageRect.left + stageRect.width / 2) : 0;
      const offsetY = stageRect ? e.clientY - (stageRect.top + stageRect.height / 2) : 0;
      const factor = e.deltaY < 0 ? 1.15 : 0.87;
      setZoomAtAnchor(effectiveZoom * factor, offsetX, offsetY);
      return;
    }

    // Viewer mode with `wheelMode === 'navigate'` -> flip Prev/Next photo or archive page
    if (
      workspaceMode === 'viewer' &&
      (activeArchive ? filteredMainArchiveEntries.length > 1 : sortedSiblings.length > 1)
    ) {
      e.preventDefault();
      if (!loadingPhoto) {
        void handleStepSibling(e.deltaY > 0 ? 1 : -1);
      }
    }
  }

  function onStagePointerDown(e: PointerEvent): void {
    contextMenu = null;
    showBackdropPopover = false;
    if (e.button !== 0 || workspaceMode !== 'viewer' || !sourceImage) return;
    if (eyedropperActive) {
      void handleEyedropperClick();
      return;
    }
    if (!canPanCanvas) return;
    e.preventDefault();
    panning = true;
    panStartClient = { x: e.clientX, y: e.clientY };
    panStartOffset = { x: panX, y: panY };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onStagePointerMove(e: PointerEvent): void {
    if (eyedropperActive && workspaceMode === 'viewer') {
      updateEyedropperAt(e);
      return;
    }
    if (!panning) return;
    const dx = e.clientX - panStartClient.x;
    const dy = e.clientY - panStartClient.y;
    const clamped = clampPanOffset(
      panStartOffset.x + dx,
      panStartOffset.y + dy,
      displayCssW,
      displayCssH,
      stageWidth,
      stageHeight
    );
    panX = clamped.panX;
    panY = clamped.panY;
  }

  function onStagePointerUp(): void {
    panning = false;
  }

  function onStageContextMenu(e: MouseEvent): void {
    if (!sourceImage || workspaceMode === 'gallery') return;
    e.preventDefault();
    const menuW = 216;
    const menuH = 440;
    const x = Math.min(window.innerWidth - menuW - 10, Math.max(8, e.clientX));
    const y = Math.min(window.innerHeight - menuH - 10, Math.max(8, e.clientY));
    contextMenu = { x, y };
  }

  function applyMinimapPointer(e: PointerEvent): void {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = (e.clientX - rect.left) / rect.width;
    const ny = (e.clientY - rect.top) / rect.height;
    const next = minimapNormToPan(nx, ny, displayCssW, displayCssH, stageWidth, stageHeight);
    panX = next.panX;
    panY = next.panY;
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
    const nextRot = ((((editState.transform.rotate90 + delta) % 360) + 360) % 360) as
      | 0
      | 90
      | 180
      | 270;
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
    if (
      e.button !== 0 ||
      workspaceMode !== 'editor' ||
      activeTab !== 'annotate' ||
      showOriginal ||
      !sourceImage
    ) {
      return;
    }
    e.stopPropagation();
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
    applyBeautyAndOutfitToCanvas(offscreen);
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

  function baseStemFromSession(suffix = '_edited'): string {
    const raw = session?.fileName || 'PinShot_Photo';
    const dot = raw.lastIndexOf('.');
    const stem = dot > 0 ? raw.slice(0, dot) : raw;
    return `${stem}${suffix}`;
  }

  async function handleSaveAs(customSuffix = '_edited'): Promise<void> {
    if (!sourceImage || busyLabel) return;
    const spec = selectedExportSpec;
    const picked = await pickSaveFilePath(
      `${baseStemFromSession(customSuffix)}.${spec.ext}`,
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
      flashToast('已将当前图片置顶贴图到桌面');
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
      workspaceMode = 'editor';
      activeTab = 'annotate';
      flashToast(`已自动打码 ${added.length} 处敏感信息（可随时撤销或微调）`);
    } catch (err) {
      flashToast(`智能打码失败：${errMsg(err)}`);
    } finally {
      busyLabel = '';
    }
  }

  async function handleOpenSplitCompare(rightPath?: string): Promise<void> {
    if (!session) return;
    try {
      const fallbackRight =
        rightPath ??
        (sortedSiblings.length > 1 && activeSortedIndex >= 0
          ? sortedSiblings[(activeSortedIndex + 1) % sortedSiblings.length]?.path
          : undefined);
      await openSplitCompare({
        leftSourceKind: session.sourcePath ? 'file' : 'frame',
        leftSourceId: session.sourcePath ?? session.frameId,
        rightSourceKind: fallbackRight ? 'file' : undefined,
        rightSourceId: fallbackRight,
        mode: 'curtain',
      });
    } catch (err) {
      flashToast(`打开双图对比失败：${errMsg(err)}`);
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

  function openBatchToolkit(paths?: string[]): void {
    contextMenu = null;
    batchInitialPaths =
      paths && paths.length > 0
        ? paths
        : session?.sourcePath
          ? [session.sourcePath]
          : [];
    showBatchModal = true;
  }

  function enterEditTab(tab: InspectorTab): void {
    stopSlideshow();
    eyedropperActive = false;
    contextMenu = null;
    workspaceMode = 'editor';
    activeTab = tab;
    resetPanAndFit();
  }

  // ---------- Keyboard Shortcuts ----------

  function handleApplyAiImageResult(res: PhotoAiAppliedPayload): void {
    const img = new Image();
    img.onload = () => {
      sourceImage = img;
      srcWidth = res.width || img.naturalWidth;
      srcHeight = res.height || img.naturalHeight;
      editState = createDefaultPhotoEditState(srcWidth, srcHeight);
      portraitBeauty = createDefaultPortraitBeautyConfig();
      spotHealStrokes = [];
      dirty = true;
      flashToast(`已应用「${res.actionLabel}」（${srcWidth}×${srcHeight}）`);
    };
    img.onerror = () => {
      flashToast('载入增强后的图片失败，请重试');
    };
    img.src = res.pngDataUrl;
  }

  async function handleSelectTiffPage(pageIndex: number): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      const dataUrl = await photoExtractTiffPage(session.sourcePath, pageIndex);
      const img = new Image();
      img.onload = () => {
        sourceImage = img;
        srcWidth = img.naturalWidth;
        srcHeight = img.naturalHeight;
        activeTiffPage = pageIndex;
        flashToast(`已切换到第 ${pageIndex + 1} 页 TIFF 画面`);
      };
      img.src = dataUrl;
    } catch (err) {
      flashToast(`切换 TIFF 分页失败：${String(err)}`);
    }
  }

  function toggleExportIcoSize(sz: number): void {
    if (exportIcoSizes.includes(sz)) {
      if (exportIcoSizes.length <= 1) return;
      exportIcoSizes = exportIcoSizes.filter((v) => v !== sz);
    } else {
      exportIcoSizes = normalizeIcoSizesV18([...exportIcoSizes, sz]);
    }
  }

  async function handleExportMultiSizeIcoFromEditor(): Promise<void> {
    if (!session || exportIcoBusy) return;
    const picked = await pickIcoSavePathV18(`${baseStemFromSession('_icon')}.ico`);
    if (!picked) return;
    exportIcoBusy = true;
    try {
      const res = await exportPhotoMultiSizeIco({
        sourcePath: session.sourcePath,
        frameId: session.frameId,
        sizes: exportIcoSizes,
        targetPath: picked,
      });
      flashToast(
        `已生成 ${res.layerCount} 层多尺寸 ICO (${res.sizes.join('/')} px)：${res.savedPath}`
      );
    } catch (err) {
      flashToast(`打包多尺寸 ICO 失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      exportIcoBusy = false;
    }
  }

  async function handleLosslessRotateJpeg(clockwiseDegrees: number): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      await photoLosslessRotateJpeg(session.sourcePath, clockwiseDegrees);
      flashToast(`已完成原图无损旋转 ${clockwiseDegrees > 0 ? '+90°' : '-90°'}`);
      await handleOpenPath(session.sourcePath);
    } catch (err) {
      flashToast(`无损旋转失败：${String(err)}`);
    }
  }

  async function handleLosslessStripPrivacy(overwrite: boolean): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      const res = await photoStripExifPrivacy(session.sourcePath, overwrite);
      flashToast(
        overwrite
          ? `已原文件无损清除 GPS 与隐私信息（减少 ${formatFileSize(res.bytesStripped)}）`
          : `已另存纯净隐私副本：${res.savedPath}`
      );
      if (overwrite) {
        await handleOpenPath(session.sourcePath);
      }
    } catch (err) {
      flashToast(`清除隐私信息失败：${String(err)}`);
    }
  }

  async function handleUpdateExifDatetime(datetimeText: string): Promise<void> {
    if (!session?.sourcePath) return;
    try {
      const saved = await photoUpdateExifDatetime(session.sourcePath, datetimeText);
      flashToast(`已无损修改拍摄时间为 ${saved}`);
      await handleOpenPath(session.sourcePath);
    } catch (err) {
      flashToast(`修改拍摄时间失败：${String(err)}`);
    }
  }

  function onWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (
      showBatchModal ||
      showCollageModal ||
      showFileAssocModal ||
      showDuplicateModal ||
      showGalleryWallModal ||
      showArchiveGifModal ||
      showQuadCompareModal ||
      printSheetOpen ||
      renameModalOpen ||
      showShortcutModal
    ) {
      return;
    }

    if (e.key === 'Escape') {
      if (minimalMode) {
        e.preventDefault();
        minimalMode = false;
        return;
      }
      if (contextMenu) {
        e.preventDefault();
        contextMenu = null;
        return;
      }
      if (showBackdropPopover) {
        e.preventDefault();
        showBackdropPopover = false;
        return;
      }
      if (slideshowActive) {
        e.preventDefault();
        stopSlideshow();
        flashToast('已退出幻灯片放映');
        return;
      }
      if (eyedropperActive) {
        e.preventDefault();
        eyedropperActive = false;
        eyedropperSample = null;
        return;
      }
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
      if (isFullscreen) {
        e.preventDefault();
        void handleToggleFullscreen();
        return;
      }
      if (workspaceMode === 'gallery') {
        e.preventDefault();
        workspaceMode = 'viewer';
        return;
      }
    }

    const tag = (e.target as HTMLElement | null)?.tagName;
    const isInput = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
    if (isInput) return;

    const mod = e.ctrlKey || e.metaKey;
    const keyLower = e.key.toLowerCase();

    if (e.key === 'F11') {
      e.preventDefault();
      void handleToggleFullscreen();
      return;
    }
    if (e.key === 'F5') {
      e.preventDefault();
      toggleSlideshow();
      return;
    }
    if (e.key === 'F2' && session?.sourcePath) {
      e.preventDefault();
      openRenameModal();
      return;
    }
    if (mod && keyLower === 'z') {
      e.preventDefault();
      if (e.shiftKey) handleRedo();
      else handleUndo();
      return;
    }
    if (mod && keyLower === 'y') {
      e.preventDefault();
      handleRedo();
      return;
    }
    if (mod && keyLower === 's') {
      e.preventDefault();
      void handleSaveAs();
      return;
    }
    if (mod && keyLower === 'c') {
      e.preventDefault();
      void handleCopyPhoto();
      return;
    }
    if (mod && keyLower === 'o') {
      e.preventDefault();
      void handlePickPhoto();
      return;
    }
    if (mod && keyLower === 'p') {
      e.preventDefault();
      handlePrintPhoto();
      return;
    }
    if (mod && e.key === '0') {
      e.preventDefault();
      resetPanAndFit();
      return;
    }
    if (mod && e.key === '1') {
      e.preventDefault();
      fitMode = false;
      manualZoom = 1.0;
      panX = 0;
      panY = 0;
      return;
    }
    if (e.key === '\\' && sourceImage) {
      e.preventDefault();
      showOriginal = !showOriginal;
      return;
    }
    if (e.key === '?' || (e.shiftKey && e.key === '/')) {
      e.preventDefault();
      showShortcutModal = true;
      return;
    }

    if (workspaceMode === 'editor' && activeTab === 'annotate' && selectedAnnotId) {
      if (e.key === 'Delete' || e.key === 'Backspace') {
        e.preventDefault();
        deleteSelectedAnnotation();
        return;
      }
    }

    if (workspaceMode !== 'gallery') {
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
      if (e.key === '+' || e.key === '=') {
        e.preventDefault();
        setZoomAtAnchor(effectiveZoom * 1.18);
        return;
      }
      if (e.key === '-' || e.key === '_') {
        e.preventDefault();
        setZoomAtAnchor(effectiveZoom * 0.85);
        return;
      }
      if (e.key === ' ' && session?.isAnimated && workspaceMode === 'viewer') {
        e.preventDefault();
        toggleAnimationPlayPause();
        return;
      }
      if (e.key === ' ' && slideshowActive) {
        e.preventDefault();
        toggleSlideshow();
        return;
      }
      if (e.key === ',' && session?.isAnimated && workspaceMode === 'viewer') {
        e.preventDefault();
        void stepAnimationFrame(animFrameIndex - 1);
        return;
      }
      if (e.key === '.' && session?.isAnimated && workspaceMode === 'viewer') {
        e.preventDefault();
        void stepAnimationFrame(animFrameIndex + 1);
        return;
      }
      if (!mod && keyLower === 'l' && sourceImage) {
        e.preventDefault();
        handleRotate90(-90);
        return;
      }
      if (!mod && keyLower === 'r' && sourceImage) {
        e.preventDefault();
        handleRotate90(90);
        return;
      }
      if (!mod && keyLower === 'i' && session) {
        e.preventDefault();
        showInfoDrawer = !showInfoDrawer;
        return;
      }
      if (!mod && keyLower === 'b' && siblingCount > 1) {
        e.preventDefault();
        updatePrefs({ showFilmstrip: !prefs.showFilmstrip });
        return;
      }
      if (!mod && keyLower === 'k' && sourceImage && workspaceMode === 'viewer') {
        e.preventDefault();
        eyedropperActive = !eyedropperActive;
        if (!eyedropperActive) eyedropperSample = null;
        flashToast(eyedropperActive ? '已开启像素取色放大镜（悬停查看，点击复制 HEX）' : '已关闭像素取色放大镜');
        return;
      }
      if (!mod && keyLower === 'm' && sourceImage && workspaceMode === 'viewer') {
        e.preventDefault();
        minimalMode = !minimalMode;
        flashToast(minimalMode ? '已进入极简无框纯图模式（按 M 或 Esc 恢复工具栏）' : '已退出极简纯图模式');
        return;
      }
      if (!mod && keyLower === 'e' && sourceImage) {
        e.preventDefault();
        workspaceMode = workspaceMode === 'editor' ? 'viewer' : 'editor';
        if (workspaceMode === 'editor') {
          stopSlideshow();
          eyedropperActive = false;
        }
        resetPanAndFit();
        return;
      }
      if (!mod && keyLower === 'g' && siblingCount > 0) {
        e.preventDefault();
        stopSlideshow();
        workspaceMode = 'gallery';
        return;
      }
      if (!mod && keyLower === 'c' && (sourceImage || siblingCount > 0)) {
        e.preventDefault();
        stopSlideshow();
        showQuadCompareModal = true;
        return;
      }
      if (e.key === 'Delete' && workspaceMode === 'viewer' && session?.sourcePath) {
        e.preventDefault();
        void handleTrashCurrentPhoto();
      }
    }
  }

  function handleToggleFavoritePath(path: string | null | undefined): void {
    if (!path) return;
    const next = toggleFavoritePath(favoritePaths, path);
    favoritePaths = next;
    savePhotoFavorites(next);
    flashToast(next.includes(path) ? '已加入看图收藏夹' : '已移出看图收藏夹');
  }

  async function handleSelectViewerTab(tab: PhotoViewerTab): Promise<void> {
    if (tab.id === activeTabId) return;
    if (tab.path) {
      workspaceMode = 'viewer';
      await handleOpenPath(tab.path);
    }
  }

  async function handleCloseViewerTab(tabId: string, e?: MouseEvent): Promise<void> {
    e?.stopPropagation();
    const res = removeViewerTab(openTabs, tabId, activeTabId);
    openTabs = res.tabs;
    if (tabId === activeTabId) {
      if (res.nextActiveTab?.path) {
        await handleOpenPath(res.nextActiveTab.path);
      } else {
        activeTabId = '';
        await hydrateSession(null);
      }
    }
  }

  async function handleCreateDesktopShortcut(): Promise<void> {
    showBackdropPopover = false;
    try {
      const msg = await createPhotoViewerShortcut();
      flashToast(`独立极速看图入口已创建：${msg}`);
    } catch (err) {
      flashToast(`创建快捷方式失败：${errMsg(err)}`);
    }
  }

  async function handleSwitchAppTheme(mode: ThemePreference): Promise<void> {
    appThemeMode = mode;
    applyThemePreference(mode);
    try {
      const current = await getAppSettings();
      if (current.themeMode !== mode) {
        await saveAppSettings({ ...current, themeMode: mode });
      }
    } catch {
      // Keep local theme applied even outside Tauri runtime
    }
    flashToast(
      mode === 'light'
        ? '已切换晴空浅色外观'
        : mode === 'dark'
          ? '已切换静谧深色外观'
          : '外观已跟随系统'
    );
  }

  let pdfRenderReqSeq = 0;

  async function renderNativePdfPage(targetPageIdx: number): Promise<void> {
    if (!session || session.documentKind !== 'pdf' || !session.sourcePath) return;
    const totalPages = Math.max(1, session.multiPageCount ?? session.pdfSummary?.pageCount ?? 1);
    const clampedIdx = Math.max(0, Math.min(totalPages - 1, targetPageIdx));
    pdfPageIndex = clampedIdx;
    if (!isTauriRuntime()) {
      pdfNativeIframeMode = true;
      return;
    }
    const reqSeq = ++pdfRenderReqSeq;
    pdfRendering = true;
    try {
      const res = await invoke<{
        frameId: string;
        pngDataUrl: string;
        width: number;
        height: number;
        pageIndex: number;
      }>('photo_render_pdf_page', {
        filePath: session.sourcePath,
        pageIndex: clampedIdx,
        maxDim: 2200,
      });
      if (reqSeq !== pdfRenderReqSeq) return;
      pdfRenderedUrl = res.pngDataUrl;
      pdfRenderedW = res.width;
      pdfRenderedH = res.height;
      pdfNativeIframeMode = false;
    } catch {
      if (reqSeq !== pdfRenderReqSeq) return;
      pdfNativeIframeMode = true;
    } finally {
      if (reqSeq === pdfRenderReqSeq) {
        pdfRendering = false;
      }
    }
  }

  async function handleExtractPdfImages(): Promise<void> {
    if (!session?.sourcePath || pdfExtracting) return;
    const dir = await pickDirectoryPath('选择 PDF 提取图片输出文件夹');
    if (!dir) return;
    pdfExtracting = true;
    try {
      const count = await photoExtractPdfImages(session.sourcePath, dir);
      flashToast(`已从 PDF 成功提取 ${count} 张原图至 ${dir}`);
    } catch (err) {
      flashToast(`提取失败：${errMsg(err)}`);
    } finally {
      pdfExtracting = false;
    }
  }

  async function handleSwitchIcoLayer(nextIdx: number): Promise<void> {
    if (!session?.sourcePath || !session.multiPageCount || session.multiPageCount <= 1) return;
    const clamped = ((nextIdx % session.multiPageCount) + session.multiPageCount) % session.multiPageCount;
    try {
      const fid = await photoExtractIcoEntry(session.sourcePath, clamped);
      const img = await loadImageElement(frameUrl(fid));
      icoLayerIndex = clamped;
      sourceImage = img;
      srcWidth = img.naturalWidth || 256;
      srcHeight = img.naturalHeight || 256;
      schedulePreviewRender(false);
      flashToast(`已切换至 ICO 第 ${clamped + 1}/${session.multiPageCount} 尺寸层 (${srcWidth}×${srcHeight})`);
    } catch (err) {
      flashToast(`切换图标层失败：${errMsg(err)}`);
    }
  }

  function applyIdPhotoPreset(preset: IdPhotoSizePreset): void {
    if (!sourceImage) return;
    pushUndoSnapshot();
    const ratio = preset.widthPx / preset.heightPx;
    const curRatio = baseDims.width / Math.max(1, baseDims.height);
    let crop: NormalizedCropRect;
    if (curRatio > ratio) {
      const w = Math.max(0.08, Math.min(1, ratio / curRatio));
      crop = { x: (1 - w) / 2, y: 0, w, h: 1 };
    } else {
      const h = Math.max(0.08, Math.min(1, curRatio / ratio));
      crop = { x: 0, y: (1 - h) / 2, w: 1, h };
    }
    const prevCutout = editState.cutout ?? createDefaultCutoutStyle();
    editState = {
      ...editState,
      cutout: {
        ...prevCutout,
        enabled: true,
        backdropMode: prevCutout.backdropMode === 'transparent' ? 'id_blue' : prevCutout.backdropMode,
      },
      transform: {
        ...editState.transform,
        crop,
        aspectPreset: 'free',
        resizeEnabled: true,
        resizeWidth: preset.widthPx,
        resizeHeight: preset.heightPx,
        lockAspect: true,
      },
    };
    flashToast(`已套用「${preset.label}」(${preset.widthPx}×${preset.heightPx} px)`);
  }

  function updateCutoutPatch(patch: Partial<NonNullable<PhotoEditState['cutout']>>): void {
    const prev = editState.cutout ?? createDefaultCutoutStyle();
    editState = {
      ...editState,
      cutout: { ...prev, ...patch },
    };
  }

  function openMultiUpPrintModal(initialPaths?: string[]): void {
    contextMenu = null;
    const paths =
      initialPaths && initialPaths.length > 0
        ? initialPaths
        : session?.sourcePath
          ? [session.sourcePath]
          : [];
    printSheetPaths = paths;
    printSheetOpen = true;
  }

  function triggerDedicatedSheetPrint(sheetPngDataUrl: string): void {
    dedicatedPrintSheetUrl = sheetPngDataUrl;
    printSheetOpen = false;
    setTimeout(() => {
      window.print();
    }, 100);
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    let ro: ResizeObserver | null = null;
    void isPhotoViewerStandalone().then((v) => {
      if (!disposed) standaloneMode = v;
    });

    if (stageEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          stageWidth = Math.max(240, Math.round(entry.contentRect.width));
          stageHeight = Math.max(200, Math.round(entry.contentRect.height));
        }
      });
      ro.observe(stageEl);
    }

    const dismissFloating = () => {
      contextMenu = null;
    };
    const onStorageSync = (ev: StorageEvent) => {
      if (ev.key === 'pinshot.theme.v1') {
        const saved = getSavedThemePreference();
        if (saved) appThemeMode = saved;
      }
    };
    window.addEventListener('click', dismissFloating);
    window.addEventListener('storage', onStorageSync);
    unlisteners.push(() => window.removeEventListener('click', dismissFloating));
    unlisteners.push(() => window.removeEventListener('storage', onStorageSync));

    void getAppSettings()
      .then((st) => {
        if (!disposed && st?.themeMode) {
          appThemeMode = st.themeMode;
        }
      })
      .catch(() => {});

    void (async () => {
      const initial = await getActivePhotoEditorSession().catch(() => null);
      if (!disposed && initial) {
        await hydrateSession(initial);
      }
      const unUpdate = await subscribeEvent<PhotoEditorSession | null>(
        'photo-editor-updated',
        (next) => {
          if (!disposed) {
            void hydrateSession(next);
          }
        }
      );
      if (disposed) unUpdate();
      else unlisteners.push(unUpdate);

      const unSettings = await subscribeEvent<AppSettings | boolean>(
        'settings-updated',
        (payload) => {
          if (disposed) return;
          if (payload && typeof payload === 'object' && 'themeMode' in payload) {
            appThemeMode = payload.themeMode;
          } else {
            void getAppSettings()
              .then((st) => {
                if (!disposed && st?.themeMode) appThemeMode = st.themeMode;
              })
              .catch(() => {});
          }
        }
      );
      if (disposed) unSettings();
      else unlisteners.push(unSettings);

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
      stopSlideshow();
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
    stopSlideshow();
    if (bgmObjectUrl) {
      URL.revokeObjectURL(bgmObjectUrl);
      bgmObjectUrl = null;
    }
    if (renderRafId !== null) cancelAnimationFrame(renderRafId);
    if (toastTimer) clearTimeout(toastTimer);
    if (overwriteArmTimer) clearTimeout(overwriteArmTimer);
    if (trashArmTimer) clearTimeout(trashArmTimer);
  });
</script>

<svelte:window onkeydown={onWindowKeyDown} />

<div
  class="pe-shell"
  class:is-fullscreen={isFullscreen}
  class:is-slideshow={slideshowActive}
  class:is-minimal={minimalMode && workspaceMode === 'viewer'}
>
  {#if minimalMode && workspaceMode === 'viewer'}
    <div class="pe-minimal-pill no-print">
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="退出极简无框纯图模式"
        onclick={() => (minimalMode = false)}
      >
        <Icon name="minimize" size={13} />
        退出极简模式 (M)
      </button>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭极速看图窗口"
        onclick={() => void closePhotoEditor()}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/if}
  <!-- Top Unified Viewer & Studio Bar -->
  {#if !(minimalMode && workspaceMode === 'viewer')}
  <header class="pe-topbar no-print">
    <div class="pe-top-left">
      {#if standaloneMode}
        <button
          type="button"
          class="btn btn-sm btn-soft"
          title="切换到瞬贴 PinShot 主工作台（截图 / 贴图 / 录屏 / 全能影音）"
          aria-label="打开瞬贴主工作台"
          onclick={() => void openMainDashboardFromViewer()}
        >
          <Icon name="zap" size={13} />
          主工作台
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="打开本地照片、专业设计图、漫画图片压缩包或 PDF/OFD 发票 (Ctrl+O)"
        aria-label="打开本地照片、文档或漫画图片压缩包"
        onclick={handlePickPhoto}
      >
        <Icon name="image" size={14} />
        打开图片/图包
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="打开整个相册文件夹"
        aria-label="打开本地图片文件夹浏览图库"
        onclick={handlePickFolder}
      >
        <Icon name="folder" size={14} />
        相册文件夹
      </button>

      <button
        type="button"
        class="btn btn-sm btn-soft"
        title="60 帧虚拟滚动万张大图照片墙（星级打分 / 颜色标签 / 拍摄地点聚合）"
        aria-label="打开万张照片墙与星级地点管理"
        onclick={() => (showGalleryWallModal = true)}
      >
        <Icon name="grid" size={14} />
        万图照片墙
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="压缩包零解压直读看图（ZIP/CBZ/7Z/RAR/CBR）、多图合动图与九宫格杂志画报"
        aria-label="打开压缩包直读看图、多图合成动图与九宫格杂志拼图工作室"
        onclick={() =>
          openArchiveGifStudio(activeArchive ? 'archive' : sourceImage ? 'slicer' : 'archive')}
      >
        <Icon name="film" size={14} />
        图包/动图/九宫格
      </button>

      {#if session}
        <div class="pe-file-meta">
          <strong class="pe-file-name" title={session.sourcePath ?? session.fileName}>
            {session.fileName}
          </strong>
          <span class="pe-pill mono">{session.formatLabel}</span>
          {#if session.isAnimated}
            <span class="pe-pill pe-pill-anim mono">动图 · {session.frameCount}帧</span>
          {/if}
          <span class="pe-pill mono">{outputDims.width}×{outputDims.height}</span>
          {#if session.fileSizeBytes > 0}
            <span class="pe-pill mono">{formatFileSize(session.fileSizeBytes)}</span>
          {/if}
          {#if siblingCount > 1 && activeSortedIndex >= 0}
            <span class="pe-pill mono">{activeSortedIndex + 1} / {siblingCount}</span>
          {/if}
          {#if dirty}
            <span class="pe-pill pe-pill-dirty">已修改</span>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Center Mode Switcher: Viewer | Gallery | Editor -->
    <div class="pe-top-center">
      <div class="pe-mode-switch" role="tablist" aria-label="看图与编辑模式切换">
        <button
          type="button"
          role="tab"
          aria-selected={workspaceMode === 'viewer'}
          class="pe-mode-pill"
          class:active={workspaceMode === 'viewer'}
          aria-label="切换到纯净极速看图模式"
          onclick={() => {
            workspaceMode = 'viewer';
            resetPanAndFit();
          }}
        >
          <Icon name="eye" size={13} />
          极速看图
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={workspaceMode === 'gallery'}
          class="pe-mode-pill"
          class:active={workspaceMode === 'gallery'}
          disabled={siblingCount === 0}
          title="查看当前文件夹全部照片缩略图墙 (G)"
          aria-label="切换到相册图库网格视图"
          onclick={() => {
            stopSlideshow();
            workspaceMode = 'gallery';
          }}
        >
          <Icon name="grid" size={13} />
          图库{siblingCount > 0 ? ` (${siblingCount})` : ''}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={workspaceMode === 'editor'}
          class="pe-mode-pill"
          class:active={workspaceMode === 'editor'}
          disabled={!sourceImage}
          title="展开裁剪、调色、滤镜与标注工具 (E)"
          aria-label="切换到专业照片精修编辑模式"
          onclick={() => enterEditTab(activeTab)}
        >
          <Icon name="edit" size={13} />
          精修编辑
        </button>
      </div>
    </div>

    <!-- Right Quick Actions -->
    <div class="pe-top-right">
      {#if workspaceMode === 'viewer'}
        <div class="pe-backdrop-anchor">
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            title="切换全局外观与看图画布背景（随主界面 / 暗夜 / 灰 / 亮白 / 棋盘格）"
            aria-label="切换全局外观与看图画布背景配色"
            onclick={(e) => {
              e.stopPropagation();
              showBackdropPopover = !showBackdropPopover;
            }}
          >
            <Icon name="palette" size={13} />
            背景
          </button>
          {#if showBackdropPopover}
            <div
              class="pe-backdrop-pop card"
              role="menu"
              aria-label="选择全局外观、看图背景与滚轮习惯"
              onclick={(e) => e.stopPropagation()}
              onkeydown={(e) => {
                if (e.key === 'Escape') showBackdropPopover = false;
              }}
              tabindex="-1"
            >
              <div class="pe-pop-label">全局外观</div>
              <div class="pe-theme-grid" role="radiogroup" aria-label="切换软件全局明暗外观">
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={appThemeMode === 'system'}
                  aria-label="全局外观跟随系统"
                  onclick={() => void handleSwitchAppTheme('system')}
                >
                  跟随系统
                </button>
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={appThemeMode === 'light'}
                  aria-label="切换全局晴空浅色外观"
                  onclick={() => void handleSwitchAppTheme('light')}
                >
                  晴空浅色
                </button>
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={appThemeMode === 'dark'}
                  aria-label="切换全局静谧深色外观"
                  onclick={() => void handleSwitchAppTheme('dark')}
                >
                  静谧深色
                </button>
              </div>

              <div class="pe-pop-label">画布背景</div>
              <div class="pe-bd-grid">
                {#each VIEWER_BACKDROP_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    class="pe-bd-chip"
                    class:active={prefs.backdrop === opt.id}
                    aria-label={`将看图背景设为${opt.label}`}
                    onclick={() => updatePrefs({ backdrop: opt.id as ViewerBackdropId })}
                  >
                    <span class="pe-bd-swatch" style:background={opt.swatch}></span>
                    <span>{opt.label}</span>
                  </button>
                {/each}
              </div>

              <div class="pe-pop-label">滚轮行为</div>
              <div class="pe-bd-grid">
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={prefs.wheelMode === 'zoom'}
                  aria-label="鼠标滚轮默认缩放图片"
                  onclick={() => updatePrefs({ wheelMode: 'zoom' })}
                >
                  滚轮缩放
                </button>
                <button
                  type="button"
                  class="pe-chip-btn"
                  class:active={prefs.wheelMode === 'navigate'}
                  aria-label="鼠标滚轮默认切换上下张图片"
                  onclick={() => updatePrefs({ wheelMode: 'navigate' })}
                >
                  滚轮翻页
                </button>
              </div>

              <label class="pe-pop-check">
                <input
                  type="checkbox"
                  checked={prefs.loopNavigation}
                  aria-label="首尾循环浏览目录图片"
                  onchange={(e) =>
                    updatePrefs({ loopNavigation: (e.currentTarget as HTMLInputElement).checked })}
                />
                <span>首尾循环翻页</span>
              </label>

              <label class="pe-pop-check">
                <input
                  type="checkbox"
                  checked={prefs.showMinimap}
                  aria-label="大图放大后显示右下角鹰眼导航图"
                  onchange={(e) =>
                    updatePrefs({ showMinimap: (e.currentTarget as HTMLInputElement).checked })}
                />
                <span>显示鹰眼导航图</span>
              </label>

              <div class="pe-pop-sep"></div>
              <button
                type="button"
                class="btn btn-sm btn-soft full"
                aria-label="在桌面创建独立极速看图快捷方式"
                onclick={() => void handleCreateDesktopShortcut()}
              >
                <Icon name="external-link" size={12} />
                创建桌面独立看图快捷方式
              </button>
            </div>
          {/if}
        </div>
      {/if}

      {#if isPsdSession && session?.sourcePath}
        <button
          type="button"
          class="btn btn-sm"
          class:btn-soft={showPsdLayersDrawer}
          class:btn-secondary={!showPsdLayersDrawer}
          title="查看 PSD 独立图层树、逐层开关显隐实时重绘与单图层透明 PNG 导出"
          aria-label="打开或关闭 PSD 图层显隐与单层透明切图导出抽屉"
          onclick={() => (showPsdLayersDrawer = !showPsdLayersDrawer)}
        >
          <Icon name="layers" size={13} />
          PSD 分层切图
        </button>
      {/if}

      {#if isCadDrawing && workspaceMode === 'viewer'}
        <button
          type="button"
          class="btn btn-sm"
          class:btn-soft={cadOverlayOpen}
          class:btn-secondary={!cadOverlayOpen}
          title="切换工程图纸矢量图层控制、两点测距标尺与图纸文字定位"
          aria-label="切换工程图纸交互矢量视图"
          onclick={() => (cadOverlayOpen = !cadOverlayOpen)}
        >
          <Icon name="layers" size={13} />
          {cadOverlayOpen ? '退出矢量视图' : '图纸矢量交互'}
        </button>
      {/if}

      {#if session?.sourcePath && !isDocumentSession}
        <button
          type="button"
          class="btn btn-sm"
          class:btn-soft={isCurrentFavorited}
          class:btn-secondary={!isCurrentFavorited}
          title={isCurrentFavorited ? '取消收藏当前照片' : '收藏当前照片'}
          aria-label={isCurrentFavorited ? '取消收藏当前照片' : '收藏当前照片'}
          onclick={() => handleToggleFavoritePath(session?.sourcePath)}
        >
          <Icon name="star" size={13} />
        </button>
      {/if}

      {#if session?.folderPath && siblingCount > 1}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          title="扫描当前文件夹完全相同与视觉相似重复照片"
          aria-label="打开相似重复图片清理工具"
          onclick={() => (showDuplicateModal = true)}
        >
          <Icon name="search" size={13} />
          去重
        </button>
      {/if}

      {#if session && !isDocumentSession}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          title="支持单页打印或一页 2 / 4 / 9 张拼版打印（电子发票与照片适用）(Ctrl+P)"
          aria-label="打开单图或一页多张拼版打印设置"
          onclick={() => openMultiUpPrintModal()}
        >
          <Icon name="file-text" size={13} />
          打印
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sm"
        class:btn-soft={showInfoDrawer}
        class:btn-secondary={!showInfoDrawer}
        disabled={!session}
        title="查看图片属性、EXIF 参数与色彩直方图 (I)"
        aria-label="打开或关闭图片属性与 EXIF 信息面板"
        onclick={() => (showInfoDrawer = !showInfoDrawer)}
      >
        <Icon name="info" size={13} />
        属性
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!session && siblingCount === 0}
        title="2/3/4 图同屏联动缩放平移对比、星级打分与颜色标签选片 (C)"
        aria-label="打开二至四图同步缩放平移选片对比工作台"
        onclick={() => (showQuadCompareModal = true)}
      >
        <Icon name="compare" size={13} />
        多图选片
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!session}
        title="海报拼图与多模板画廊（8 套经典版式）"
        aria-label="打开海报拼图模板工作室"
        onclick={() => {
          batchInitialPaths = session?.sourcePath ? [session.sourcePath] : [];
          showCollageModal = true;
        }}
      >
        <Icon name="grid" size={13} />
        海报拼图
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        disabled={!session}
        title="批量转格式、批量改尺寸、批量重命名、拼图与合 PDF"
        aria-label="打开批量图片处理工具箱"
        onclick={() => openBatchToolkit()}
      >
        <Icon name="layers" size={13} />
        批量处理
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="设为默认看图软件与系统右键菜单关联"
        aria-label="打开默认看图软件关联设置"
        onclick={() => (showFileAssocModal = true)}
      >
        <Icon name="shield-check" size={13} />
        默认看图
      </button>

      {#if workspaceMode === 'viewer' && sourceImage}
        <button
          type="button"
          class="btn btn-sm"
          class:btn-soft={minimalMode}
          class:btn-secondary={!minimalMode}
          title="切换极简无框纯图模式 (M)"
          aria-label="切换极简无框纯图模式"
          onclick={() => (minimalMode = !minimalMode)}
        >
          <Icon name="eye" size={13} />
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sm"
        class:btn-soft={alwaysOnTop}
        class:btn-secondary={!alwaysOnTop}
        title={alwaysOnTop ? '取消窗口置顶' : '将看图窗口置顶到最前'}
        aria-label="切换看图窗口始终置顶"
        onclick={handleToggleAlwaysOnTop}
      >
        <Icon name="pin" size={13} />
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="全屏沉浸看图 (F11)"
        aria-label="切换全屏沉浸看图"
        onclick={handleToggleFullscreen}
      >
        <Icon name={isFullscreen ? 'minimize' : 'maximize'} size={13} />
      </button>

      <button
        type="button"
        class="btn btn-sm btn-secondary"
        title="看图快捷键速查 (?)"
        aria-label="查看极速看图全部快捷键"
        onclick={() => (showShortcutModal = true)}
      >
        <Icon name="keyboard" size={13} />
      </button>

      {#if workspaceMode === 'editor'}
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={!sourceImage || Boolean(busyLabel)}
          title="另存为新文件 (Ctrl+S)"
          aria-label="保存或导出当前编辑后的照片"
          onclick={() => void handleSaveAs()}
        >
          <Icon name="save" size={13} />
          导出保存
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="关闭极速看图工作台"
        onclick={() => void closePhotoEditor()}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  </header>
  {/if}

  <!-- Browser-Style Multi-Tab Strip (Independent Multi-Photo / PDF / OFD Viewing) -->
  {#if openTabs.length > 0 && !slideshowActive && !isFullscreen && !(minimalMode && workspaceMode === 'viewer')}
    <div class="pe-tabbar no-print">
      <div class="pe-tablist" role="tablist" aria-label="已打开的图片与文档标签页">
        {#each openTabs as tab (tab.id)}
          {@const selected = tab.id === activeTabId}
          <div
            class="pe-tab-item"
            class:active={selected}
            role="tab"
            tabindex={selected ? 0 : -1}
            aria-selected={selected}
            title={tab.path ?? tab.title}
            onclick={() => void handleSelectViewerTab(tab)}
            onauxclick={(e) => {
              if (e.button === 1) void handleCloseViewerTab(tab.id, e);
            }}
            onkeydown={(e) => {
              if (e.isComposing || e.keyCode === 229) return;
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                void handleSelectViewerTab(tab);
              }
            }}
          >
            <span class="pe-tab-badge mono">{tab.formatLabel}</span>
            <span class="pe-tab-title">{tab.title}</span>
            {#if selected && dirty}
              <span class="pe-tab-dirty" aria-label="未保存修改"></span>
            {/if}
            <button
              type="button"
              class="pe-tab-close"
              aria-label={`关闭标签页 ${tab.title}`}
              onclick={(e) => void handleCloseViewerTab(tab.id, e)}
            >
              ×
            </button>
          </div>
        {/each}
      </div>
      <button
        type="button"
        class="pe-tab-add"
        title="在新标签页打开图片、PDF 或 OFD 文档"
        aria-label="打开新标签页"
        onclick={handlePickPhoto}
      >
        <Icon name="plus" size={13} />
      </button>
    </div>
  {/if}

  <!-- Main Workspace Body -->
  <div class="pe-body">
    {#if workspaceMode === 'gallery' && session}
      <PhotoGalleryGrid
        siblings={session.siblings}
        activePath={session.sourcePath}
        folderPath={session.folderPath}
        sortField={prefs.sortField}
        sortAsc={prefs.sortAsc}
        {favoritePaths}
        onSortChange={(field: ViewerSortField, asc: boolean) =>
          updatePrefs({ sortField: field, sortAsc: asc })}
        onOpenPhoto={async (p) => {
          workspaceMode = 'viewer';
          await handleOpenPath(p);
        }}
        onOpenBatchWithPaths={(paths) => openBatchToolkit(paths)}
        onComparePair={(leftP, rightP) => {
          void openSplitCompare({
            leftSourceKind: 'file',
            leftSourceId: leftP,
            rightSourceKind: 'file',
            rightSourceId: rightP,
            mode: 'curtain',
          });
        }}
        onToggleFavorite={(p) => handleToggleFavoritePath(p)}
        onOpenDuplicateFinder={() => (showDuplicateModal = true)}
        onPrintSelected={(paths) => openMultiUpPrintModal(paths)}
        onCloseGallery={() => (workspaceMode = 'viewer')}
      />
    {:else}
      <!-- Left Compact Mode Rail (Editor Mode Only) -->
      {#if workspaceMode === 'editor'}
        <nav class="pe-rail no-print" aria-label="照片编辑模块切换">
          {#each MODE_TABS as tab (tab.id)}
            <button
              type="button"
              class="pe-rail-btn"
              class:active={activeTab === tab.id}
              aria-label={`切换到${tab.label}面板`}
              onclick={() => {
                activeTab = tab.id;
                if (tab.id !== 'annotate') textDraftOpen = false;
                if (tab.id !== 'raw') rawPreviewDataUrl = null;
              }}
            >
              <Icon name={tab.icon} size={18} />
              <span>{tab.label}</span>
            </button>
          {/each}
        </nav>
      {/if}

      <!-- Center Interactive Viewer & Canvas Stage -->
      <div
        class="pe-stage"
        class:drop-active={dropActive}
        class:bd-obsidian={workspaceMode === 'viewer' && prefs.backdrop === 'obsidian'}
        class:bd-neutral={workspaceMode === 'viewer' && prefs.backdrop === 'neutral'}
        class:bd-light={workspaceMode === 'viewer' && prefs.backdrop === 'light'}
        class:bd-checker={workspaceMode === 'viewer' && prefs.backdrop === 'checker'}
        class:can-pan={canPanCanvas}
        class:is-panning={panning}
        class:eyedropper-cursor={eyedropperActive && workspaceMode === 'viewer'}
        bind:this={stageEl}
        role="region"
        aria-label="照片展示与交互画布"
        onwheel={onStageWheel}
        onpointerdown={onStagePointerDown}
        onpointermove={onStagePointerMove}
        onpointerup={onStagePointerUp}
        onpointercancel={onStagePointerUp}
        onpointerleave={() => {
          eyedropperSample = null;
        }}
        ondblclick={() => {
          if (workspaceMode === 'viewer' && sourceImage && !eyedropperActive) {
            toggleFitOrActualSize();
          }
        }}
        oncontextmenu={onStageContextMenu}
      >
        {#if loadingPhoto}
          <div class="pe-empty-card card">
            <Icon name="loader" size={26} />
            <strong>正在高速解码照片并读取 EXIF 信息…</strong>
            <span class="subtitle">支持 JPG / PNG / GIF / HEIC / WebP / AVIF / BMP / TIFF / RAW / PSD / SVG</span>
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
        {:else if session?.documentKind === 'pdf' && session.rawMediaToken}
          {@const totalPdfPages = Math.max(1, session.multiPageCount ?? session.pdfSummary?.pageCount ?? 1)}
          <div class="pe-doc-shell">
            <div class="pe-doc-bar no-print" role="toolbar" tabindex="-1" aria-label="PDF 文档查看器工具栏">
              <div class="pe-doc-meta">
                <span class="pe-pill pe-pill-anim mono">PDF {session.pdfSummary?.pdfVersion ?? '1.4'}</span>
                <strong>{session.pdfSummary?.title || session.fileName}</strong>
                <span class="pe-pill mono">共 {totalPdfPages} 页</span>
                {#if pdfRenderedW > 0 && pdfRenderedH > 0 && !pdfNativeIframeMode}
                  <span class="pe-pill mono">高清矢量页 {pdfRenderedW}×{pdfRenderedH}</span>
                {/if}
                {#if session.pdfSummary && session.pdfSummary.embeddedImageCount > 0}
                  <span class="pe-pill mono">含 {session.pdfSummary.embeddedImageCount} 张内嵌图</span>
                {/if}
              </div>
              <div class="pe-doc-acts">
                {#if !pdfNativeIframeMode && session.sourcePath}
                  <div class="pe-pdf-pager" role="group" aria-label="PDF 分页与缩放控制">
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      disabled={pdfPageIndex <= 0 || pdfRendering}
                      aria-label="上一页 PDF"
                      onclick={() => void renderNativePdfPage(pdfPageIndex - 1)}
                    >
                      ‹ 上一页
                    </button>
                    <span class="mono pe-pdf-page-ind">
                      {pdfPageIndex + 1} / {totalPdfPages}
                    </span>
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      disabled={pdfPageIndex >= totalPdfPages - 1 || pdfRendering}
                      aria-label="下一页 PDF"
                      onclick={() => void renderNativePdfPage(pdfPageIndex + 1)}
                    >
                      下一页 ›
                    </button>
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      aria-label="缩小 PDF 页面"
                      onclick={() => (pdfZoom = Math.max(0.4, Number((pdfZoom - 0.15).toFixed(2))))}
                    >
                      −
                    </button>
                    <button
                      type="button"
                      class="btn btn-sm btn-ghost mono"
                      aria-label="重置 PDF 页面为 100% 缩放"
                      onclick={() => (pdfZoom = 1.0)}
                    >
                      {Math.round(pdfZoom * 100)}%
                    </button>
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      aria-label="放大 PDF 页面"
                      onclick={() => (pdfZoom = Math.min(3.0, Number((pdfZoom + 0.15).toFixed(2))))}
                    >
                      +
                    </button>
                  </div>
                {/if}
                {#if session.sourcePath}
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary"
                    aria-label="在高清单页矢量渲染与连续滚动视图之间切换"
                    onclick={() => {
                      if (pdfNativeIframeMode) {
                        pdfNativeIframeMode = false;
                        if (!pdfRenderedUrl) void renderNativePdfPage(pdfPageIndex);
                      } else {
                        pdfNativeIframeMode = true;
                      }
                    }}
                  >
                    {pdfNativeIframeMode ? '切换高清矢量单页' : '连续滚动视图'}
                  </button>
                {/if}
                <button
                  type="button"
                  class="btn btn-sm btn-soft"
                  disabled={pdfExtracting}
                  aria-label="提取当前 PDF 文档中的全部高清原图"
                  onclick={() => void handleExtractPdfImages()}
                >
                  <Icon name="download" size={13} />
                  {pdfExtracting ? '正在提图…' : '提取内嵌原图'}
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="在系统文件夹定位该 PDF 文件"
                  onclick={() => void handleRevealInFolder()}
                >
                  <Icon name="folder" size={13} />
                  所在目录
                </button>
              </div>
            </div>
            {#if !pdfNativeIframeMode && (pdfRenderedUrl || pdfRendering)}
              <div class="pe-pdf-native-stage">
                {#if pdfRendering && !pdfRenderedUrl}
                  <div class="pe-empty-card card">
                    <Icon name="loader" size={22} />
                    <strong>正在以系统高清矢量引擎渲染第 {pdfPageIndex + 1} 页…</strong>
                  </div>
                {:else if pdfRenderedUrl}
                  <div class="pe-pdf-page-card" style:width={`${Math.round(860 * pdfZoom)}px`}>
                    <img
                      src={pdfRenderedUrl}
                      alt={`${session.fileName} 第 ${pdfPageIndex + 1} 页`}
                      class="pe-pdf-page-img"
                      draggable="false"
                    />
                  </div>
                {/if}
              </div>
            {:else}
              <iframe
                class="pe-pdf-frame"
                title={`PDF 预览：${session.fileName}`}
                src={photoRawUrl(session.rawMediaToken)}
              ></iframe>
            {/if}
          </div>
        {:else if session?.documentKind === 'ofd' && session.ofdDocument}
          <PhotoOfdCanvas
            documentData={session.ofdDocument}
            fileName={session.fileName}
            onNotify={flashToast}
          />
        {:else if !sourceImage}
          <div class="pe-empty-card card">
            <Icon name="image" size={34} />
            <strong>瞬贴极速看图 · 独立看图与精修工作台</strong>
            <p class="subtitle">
              可脱离主窗口单独使用！拖入本地照片、相册文件夹或 PDF / OFD 电子发票即可秒开：支持多标签页看图、60+ 照片与 RAW 格式、动图逐帧播放与多图合 GIF、抠图换底证件照、魔法消除笔去水印、相似图清理、一页多张拼版打印与批量处理。
            </p>
            <div class="pe-empty-acts">
              <button
                type="button"
                class="btn btn-primary"
                aria-label="选择本地照片或 PDF/OFD 文档立即查看"
                onclick={handlePickPhoto}
              >
                <Icon name="image" size={14} />
                打开图片 / PDF / OFD
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="选择本地文件夹打开图库"
                onclick={handlePickFolder}
              >
                <Icon name="folder" size={14} />
                打开相册文件夹
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="打开万张照片虚拟滚动照片墙"
                onclick={() => (showGalleryWallModal = true)}
              >
                <Icon name="grid" size={14} />
                万图照片墙（星级/地点）
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="不解压直读浏览压缩包内照片与漫画"
                onclick={() => openArchiveGifStudio('archive')}
              >
                <Icon name="folder" size={14} />
                压缩包直读看图 (ZIP/7Z/RAR)
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="打开多图合成动图与九宫格切图杂志画报工作室"
                onclick={() => openArchiveGifStudio('gif')}
              >
                <Icon name="film" size={14} />
                多图合 GIF / 九宫格画报
              </button>
              <button
                type="button"
                class="btn btn-soft"
                aria-label="在桌面创建独立极速看图快捷方式"
                onclick={() => void handleCreateDesktopShortcut()}
              >
                <Icon name="external-link" size={14} />
                创建桌面独立看图图标
              </button>
            </div>
          </div>
        {:else if isCadDrawing && cadOverlayOpen && workspaceMode === 'viewer' && session?.sourcePath}
          <PhotoCadViewerOverlay
            filePath={session.sourcePath}
            fileName={session.fileName}
            onNotify={flashToast}
            onClose={() => (cadOverlayOpen = false)}
          />
        {:else}
          <!-- Archive Direct Photo/Comic Viewer Floating Chapter & Page Bar -->
          {#if activeArchive && workspaceMode === 'viewer' && !slideshowActive}
            <div
              class="pe-archive-bar no-print"
              role="toolbar"
              tabindex="-1"
              aria-label="压缩包直读看图章节与翻页控制栏"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <span class="pe-pill pe-pill-anim mono">
                {activeArchive.archiveFormat} 直读
              </span>
              <strong class="pe-archive-title" title={activeArchive.archivePath}>
                {activeArchive.archiveName}
              </strong>
              {#if activeArchive.folders.length > 1}
                <select
                  class="pe-ss-select"
                  value={activeArchiveFolder}
                  aria-label="按压缩包内子目录筛选图片章节"
                  onchange={(e) => {
                    const nextFolder = (e.currentTarget as HTMLSelectElement).value;
                    activeArchiveFolder = nextFolder;
                    const list =
                      nextFolder === '__ALL__'
                        ? activeArchive?.entries ?? []
                        : (activeArchive?.entries ?? []).filter(
                            (it) => it.folderPath === nextFolder
                          );
                    if (activeArchive && list.length > 0) {
                      void loadAndHydrateArchiveEntry(activeArchive, list[0].index);
                    }
                  }}
                >
                  <option value="__ALL__">全部目录 ({activeArchive.totalImages})</option>
                  {#each activeArchive.folders as folder (folder)}
                    <option value={folder}>{folder || '根目录'}</option>
                  {/each}
                </select>
              {/if}
              <button
                type="button"
                class="pe-hud-btn"
                disabled={!canStepPrev || loadingPhoto}
                aria-label="压缩包上一页"
                onclick={() => void stepArchivePage(-1)}
              >
                ‹ 上一页
              </button>
              <span class="mono pe-anim-count">
                {Math.max(1, activeArchiveFilteredPos + 1)} / {filteredMainArchiveEntries.length}
              </span>
              <button
                type="button"
                class="pe-hud-btn"
                disabled={!canStepNext || loadingPhoto}
                aria-label="压缩包下一页"
                onclick={() => void stepArchivePage(1)}
              >
                下一页 ›
              </button>
              <button
                type="button"
                class="pe-hud-btn"
                aria-label="打开压缩包完整目录树与九宫格切图工作室"
                onclick={() => openArchiveGifStudio('archive')}
              >
                目录树
              </button>
              <button
                type="button"
                class="pe-hud-btn danger"
                aria-label="退出压缩包直读浏览模式"
                onclick={exitArchiveMode}
              >
                退出图包
              </button>
            </div>
          {/if}

          <!-- Multi-Size ICO Layer Switcher Pill -->
          {#if workspaceMode === 'viewer' && !activeArchive && session?.formatLabel === 'ICO' && (session.multiPageCount ?? 1) > 1}
            <div
              class="pe-ico-bar no-print"
              role="toolbar"
              tabindex="-1"
              aria-label="多尺寸 ICO 图标层切换"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <span>ICO 多尺寸层</span>
              <button
                type="button"
                class="pe-hud-btn"
                aria-label="切换到上一个 ICO 尺寸层"
                onclick={() => void handleSwitchIcoLayer(icoLayerIndex - 1)}
              >
                ‹
              </button>
              <span class="mono">{icoLayerIndex + 1} / {session.multiPageCount} ({srcWidth}×{srcHeight})</span>
              <button
                type="button"
                class="pe-hud-btn"
                aria-label="切换到下一个 ICO 尺寸层"
                onclick={() => void handleSwitchIcoLayer(icoLayerIndex + 1)}
              >
                ›
              </button>
            </div>
          {/if}
          <!-- Left / Right Edge Navigation Arrows (Viewer Mode) -->
          {#if workspaceMode === 'viewer' && (activeArchive ? filteredMainArchiveEntries.length > 1 : siblingCount > 1)}
            <button
              type="button"
              class="pe-edge-nav prev no-print"
              disabled={!canStepPrev || loadingPhoto}
              title="上一张 (←)"
              aria-label="切换到上一张照片"
              onpointerdown={(e) => e.stopPropagation()}
              onclick={(e) => {
                e.stopPropagation();
                void handleStepSibling(-1);
              }}
            >
              ‹
            </button>
            <button
              type="button"
              class="pe-edge-nav next no-print"
              disabled={!canStepNext || loadingPhoto}
              title="下一张 (→)"
              aria-label="切换到下一张照片"
              onpointerdown={(e) => e.stopPropagation()}
              onclick={(e) => {
                e.stopPropagation();
                void handleStepSibling(1);
              }}
            >
              ›
            </button>
          {/if}

          <!-- Main Rendered Image / Animated Media Surface -->
          {#key `${session?.sessionId ?? 'none'}_${slideshowActive ? slideAnimNonce : 0}`}
            <div
              class="pe-canvas-wrap"
              class:slide-fade={slideshowActive && slideshowUltPrefs.transition === 'fade'}
              class:slide-push={slideshowActive && slideshowUltPrefs.transition === 'slide'}
              class:slide-zoom={slideshowActive && slideshowUltPrefs.transition === 'zoom'}
              class:slide-blinds={slideshowActive && slideshowUltPrefs.transition === 'blinds'}
              class:slide-flip3d={slideshowActive && slideshowUltPrefs.transition === 'flip3d'}
              class:no-checker={prefs.backdrop !== 'checker' &&
                !(
                  workspaceMode === 'editor' &&
                  editState.cutout?.enabled &&
                  editState.cutout?.backdropMode === 'transparent'
                )}
              style:width={`${displayCssW}px`}
              style:height={`${displayCssH}px`}
              style:transform={`translate3d(${Math.round(panX)}px, ${Math.round(panY)}px, 0)`}
            >
              {#if showAnimatedLiveLayer && session?.rawMediaToken}
                <img
                  src={photoRawUrl(session.rawMediaToken)}
                  alt={session.fileName}
                  class="pe-anim-img"
                  draggable="false"
                  style:width={`${displayCssW}px`}
                  style:height={`${displayCssH}px`}
                  style:transform={animCssTransform}
                />
              {/if}

              <canvas
                bind:this={previewCanvasEl}
                class="pe-canvas"
                class:hidden-under-anim={showAnimatedLiveLayer}
                class:annot-cursor={workspaceMode === 'editor' && activeTab === 'annotate' && !showOriginal}
                width={1}
                height={1}
                style:width={`${displayCssW}px`}
                style:height={`${displayCssH}px`}
                aria-label="照片实时渲染画布"
                onpointerdown={onCanvasPointerDown}
                onpointermove={onCanvasPointerMove}
                onpointerup={onCanvasPointerUp}
                onpointercancel={onCanvasPointerUp}
              ></canvas>

              {#if workspaceMode === 'editor' && activeTab === 'raw' && rawPreviewDataUrl && !showOriginal}
                <img
                  src={rawPreviewDataUrl}
                  alt="16 位深度显影实时预览"
                  class="pe-raw-live-img no-print"
                  draggable="false"
                  style:width={`${displayCssW}px`}
                  style:height={`${displayCssH}px`}
                />
              {/if}

              <!-- Interactive 8-Handle Crop Box Overlay (Editor Crop Tab) -->
              {#if workspaceMode === 'editor' && activeTab === 'crop' && !showOriginal}
                {@const c = editState.transform.crop}
                <div class="pe-crop-layer no-print">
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
          {/key}

          <!-- Slideshow Floating Control Strip (5 Transitions + Local Audio BGM) -->
          {#if slideshowActive}
            <div
              class="pe-slideshow-bar no-print"
              role="toolbar"
              tabindex="-1"
              aria-label="幻灯片放映与背景音乐控制栏"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <span class="pe-ss-dot"></span>
              <strong>幻灯片放映中</strong>
              <select
                class="pe-ss-select"
                value={prefs.slideshowIntervalSec}
                aria-label="切换幻灯片自动播放间隔秒数"
                onchange={(e) => {
                  updatePrefs({
                    slideshowIntervalSec: Number((e.currentTarget as HTMLSelectElement).value),
                  });
                  restartSlideshowTimer();
                }}
              >
                {#each SLIDESHOW_INTERVAL_OPTIONS as sec (sec)}
                  <option value={sec}>{sec} 秒 / 张</option>
                {/each}
              </select>
              <select
                class="pe-ss-select"
                value={slideshowUltPrefs.transition}
                aria-label="切换幻灯片五种转场动效"
                onchange={(e) =>
                  updateSlideshowUltPrefs({
                    transition: (e.currentTarget as HTMLSelectElement)
                      .value as SlideshowUltimateTransitionId,
                  })}
              >
                {#each SLIDESHOW_ULTIMATE_TRANSITIONS as tr (tr.id)}
                  <option value={tr.id}>{tr.label}</option>
                {/each}
              </select>
              <button
                type="button"
                class="pe-hud-btn"
                class:active={prefs.slideshowRandom}
                aria-label="切换顺序或随机播放"
                onclick={() => updatePrefs({ slideshowRandom: !prefs.slideshowRandom })}
              >
                {prefs.slideshowRandom ? '随机' : '顺序'}
              </button>

              <span class="pe-dock-sep"></span>

              <button
                type="button"
                class="pe-hud-btn"
                class:active={Boolean(bgmObjectUrl)}
                disabled={bgmLoading}
                title={bgmTrackName ? `当前配乐：${bgmTrackName}（点击更换）` : '选择本地音频作为幻灯片背景音乐'}
                aria-label="选择幻灯片本地背景音乐音频文件"
                onclick={() => void handlePickSlideshowBgm()}
              >
                ♪ {bgmLoading ? '加载中…' : bgmTrackName ? bgmTrackName : '本地配乐'}
              </button>

              {#if bgmObjectUrl}
                <button
                  type="button"
                  class="pe-hud-btn"
                  class:active={!slideshowUltPrefs.bgmMuted}
                  aria-label={slideshowUltPrefs.bgmMuted ? '取消幻灯片配乐静音' : '将幻灯片配乐静音'}
                  onclick={() =>
                    updateSlideshowUltPrefs({ bgmMuted: !slideshowUltPrefs.bgmMuted })}
                >
                  {slideshowUltPrefs.bgmMuted ? '已静音' : `${Math.round(slideshowUltPrefs.bgmVolume * 100)}%`}
                </button>
                <input
                  type="range"
                  class="pe-ss-bgm-range"
                  min="0"
                  max="100"
                  step="1"
                  value={Math.round(slideshowUltPrefs.bgmVolume * 100)}
                  aria-label="调整幻灯片背景音乐音量"
                  oninput={(e) =>
                    updateSlideshowUltPrefs({
                      bgmMuted: false,
                      bgmVolume: Number((e.currentTarget as HTMLInputElement).value) / 100,
                    })}
                />
                <button
                  type="button"
                  class="pe-hud-btn"
                  title="移除当前配乐"
                  aria-label="移除幻灯片背景音乐"
                  onclick={clearSlideshowBgm}
                >
                  ×
                </button>
              {/if}

              <button
                type="button"
                class="pe-hud-btn danger"
                aria-label="停止幻灯片放映"
                onclick={stopSlideshow}
              >
                停止 (Esc)
              </button>
            </div>
          {/if}

          <!-- Quick Save Prompt Banner when user rotated/flipped directly in Viewer Mode -->
          {#if workspaceMode === 'viewer' && dirty && session?.canOverwriteOriginal && !slideshowActive}
            <div
              class="pe-dirty-banner no-print"
              role="toolbar"
              tabindex="-1"
              aria-label="保存当前图片旋转或翻转修改"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <span>方向或画面已调整，是否保存修改？</span>
              <button
                type="button"
                class="pe-hud-btn primary"
                aria-label="覆盖保存旋转或翻转修改到原文件"
                onclick={handleOverwriteOriginal}
              >
                {overwriteArmed ? '确认覆盖原图' : '保存原图'}
              </button>
              <button
                type="button"
                class="pe-hud-btn"
                aria-label="另存为新图片文件"
                onclick={() => void handleSaveAs()}
              >
                另存为
              </button>
              <button
                type="button"
                class="pe-hud-btn"
                aria-label="撤销旋转或翻转修改"
                onclick={handleUndo}
              >
                撤销
              </button>
            </div>
          {/if}

          <!-- Animated GIF / APNG / Animated WebP Frame-by-Frame Player & 1-Click Unpacker Bar -->
          {#if workspaceMode === 'viewer' && session?.isAnimated && !slideshowActive}
            <PhotoAnimTimelineBar
              bind:this={animTimelineBarRef}
              sourcePath={session.sourcePath}
              formatLabel={session.formatLabel}
              frameCount={session.frameCount}
              frameDelaysMs={session.frameDelaysMs}
              paused={animPaused}
              currentFrameIndex={animFrameIndex}
              onFrameDisplay={(url, idx, isPaused) =>
                void handleAnimTimelineFrameDisplay(url, idx, isPaused)}
              onSaveCurrentFrame={(idx) => void handleSaveAs(`_frame_${idx + 1}`)}
              onNotify={flashToast}
            />
          {/if}

          <!-- Eagle-Eye Navigator Minimap (auto-appears when zoomed larger than viewport) -->
          {#if workspaceMode === 'viewer' && prefs.showMinimap && minimapRect.visible && !slideshowActive}
            <div
              class="pe-minimap no-print"
              role="application"
              aria-label="大图鹰眼导航缩略图，可点击或拖动快速定位视野"
              onpointerdown={(e) => {
                e.stopPropagation();
                minimapDragging = true;
                (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
                applyMinimapPointer(e);
              }}
              onpointermove={(e) => {
                if (minimapDragging) applyMinimapPointer(e);
              }}
              onpointerup={() => (minimapDragging = false)}
              onpointercancel={() => (minimapDragging = false)}
            >
              <img
                src={session?.svgDataUrl || frameUrl(session?.frameId ?? '')}
                alt="鹰眼导航缩略图"
                draggable="false"
                class="pe-minimap-img"
                style:transform={animCssTransform}
              />
              <div
                class="pe-minimap-box"
                style:left={`${minimapRect.x * 100}%`}
                style:top={`${minimapRect.y * 100}%`}
                style:width={`${minimapRect.w * 100}%`}
                style:height={`${minimapRect.h * 100}%`}
              ></div>
              <span class="pe-minimap-zoom mono">{Math.round(effectiveZoom * 100)}%</span>
            </div>
          {/if}

          <!-- Live Pixel Eyedropper Magnifier Loupe (`K`) -->
          {#if eyedropperActive && eyedropperSample && workspaceMode === 'viewer'}
            <div
              class="pe-loupe no-print"
              style:left={`${eyedropperSample.screenX}px`}
              style:top={`${eyedropperSample.screenY}px`}
            >
              <canvas bind:this={loupeCanvasEl} width={110} height={110} class="pe-loupe-canvas"></canvas>
              <div class="pe-loupe-meta">
                <span class="pe-loupe-swatch" style:background={eyedropperSample.hex}></span>
                <div class="pe-loupe-vals mono">
                  <strong>{eyedropperSample.hex}</strong>
                  <span>{eyedropperSample.rgb}</span>
                  <span>({eyedropperSample.imgX}, {eyedropperSample.imgY}) 点击复制</span>
                </div>
              </div>
            </div>
          {/if}

          <!-- Classic Floating Viewer Action Bar (Bottom Center in Viewer Mode) -->
          {#if workspaceMode === 'viewer' && !slideshowActive}
            <div
              class="pe-viewer-dock no-print"
              role="toolbar"
              tabindex="-1"
              aria-label="极速看图快捷控制栏"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                class="pe-dock-btn"
                disabled={!canStepPrev || loadingPhoto}
                title="上一张 (←)"
                aria-label="上一张照片"
                onclick={() => void handleStepSibling(-1)}
              >
                <Icon name="skip-back" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                disabled={!canStepNext || loadingPhoto}
                title="下一张 (→)"
                aria-label="下一张照片"
                onclick={() => void handleStepSibling(1)}
              >
                <Icon name="skip-forward" size={14} />
              </button>

              <span class="pe-dock-sep"></span>

              <button
                type="button"
                class="pe-dock-btn"
                title="缩小 (−)"
                aria-label="缩小显示比例"
                onclick={() => setZoomAtAnchor(effectiveZoom * 0.85)}
              >
                −
              </button>
              <button
                type="button"
                class="pe-dock-btn mono pe-dock-zoom"
                title="切换 1:1 实际尺寸 / 适应窗口 (双击画布)"
                aria-label="切换 1:1 实际尺寸或自适应窗口"
                onclick={toggleFitOrActualSize}
              >
                {fitMode ? '适应' : `${Math.round(effectiveZoom * 100)}%`}
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="放大 (+)"
                aria-label="放大显示比例"
                onclick={() => setZoomAtAnchor(effectiveZoom * 1.18)}
              >
                +
              </button>
              <button
                type="button"
                class="pe-dock-btn mono"
                class:active={!fitMode && Math.abs(effectiveZoom - 1.0) < 0.03}
                title="1:1 原始像素尺寸 (Ctrl+1)"
                aria-label="切换到 1:1 原始像素查看"
                onclick={() => {
                  fitMode = false;
                  manualZoom = 1.0;
                  panX = 0;
                  panY = 0;
                }}
              >
                1:1
              </button>

              <span class="pe-dock-sep"></span>

              <button
                type="button"
                class="pe-dock-btn"
                title="向左旋转 90° (L)"
                aria-label="逆时针旋转 90 度"
                onclick={() => handleRotate90(-90)}
              >
                ↺
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="向右旋转 90° (R)"
                aria-label="顺时针旋转 90 度"
                onclick={() => handleRotate90(90)}
              >
                ↻
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                class:active={editState.transform.flipH}
                title="水平镜像翻转"
                aria-label="水平镜像翻转当前图片"
                onclick={() => handleFlip('h')}
              >
                ⇄
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                class:active={editState.transform.flipV}
                title="垂直镜像翻转"
                aria-label="垂直镜像翻转当前图片"
                onclick={() => handleFlip('v')}
              >
                ⇅
              </button>

              <span class="pe-dock-sep"></span>

              <button
                type="button"
                class="pe-dock-btn"
                disabled={activeArchive ? filteredMainArchiveEntries.length <= 1 : siblingCount <= 1}
                title="配乐幻灯片自动放映 (F5)"
                aria-label="启动幻灯片自动放映"
                onclick={toggleSlideshow}
              >
                <Icon name="play" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                class:active={eyedropperActive}
                title="像素取色放大镜 (K)"
                aria-label="开启或关闭像素取色放大镜"
                onclick={() => {
                  eyedropperActive = !eyedropperActive;
                  if (!eyedropperActive) eyedropperSample = null;
                }}
              >
                <Icon name="palette" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="复制图片到剪贴板 (Ctrl+C)"
                aria-label="复制当前图片到剪贴板"
                onclick={handleCopyPhoto}
              >
                <Icon name="copy" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="置顶贴图悬浮到桌面"
                aria-label="将当前图片生成桌面置顶贴图"
                onclick={handlePinPhoto}
              >
                <Icon name="pin" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="双图卷帘对比"
                aria-label="打开双图分屏卷帘对比"
                onclick={() => void handleOpenSplitCompare()}
              >
                <Icon name="compare" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="2/3/4 图同屏同步缩放选片对比 (C)"
                aria-label="打开二至四图同步缩放选片对比"
                onclick={() => (showQuadCompareModal = true)}
              >
                <Icon name="grid" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="九宫格切图、多图合 GIF 动图与杂志画报"
                aria-label="打开九宫格切图、多图合动图与画报拼图工作室"
                onclick={() => openArchiveGifStudio('slicer')}
              >
                <Icon name="scissors" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="离线 OCR 识字提取文本"
                aria-label="识别当前图片中的文字"
                onclick={handleRunOcr}
              >
                <Icon name="scan-text" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                disabled={!session?.sourcePath}
                title="设为系统桌面壁纸"
                aria-label="将当前图片设为系统桌面壁纸"
                onclick={handleSetWallpaper}
              >
                <Icon name="monitor" size={14} />
              </button>
              <button
                type="button"
                class="pe-dock-btn"
                title="打印当前图片 (Ctrl+P)"
                aria-label="打印当前图片"
                onclick={handlePrintPhoto}
              >
                <Icon name="file-text" size={14} />
              </button>

              {#if session?.sourcePath}
                <button
                  type="button"
                  class="pe-dock-btn"
                  class:danger={trashArmed}
                  title={trashArmed ? '再次点击确认移入回收站' : '移入系统回收站 (Delete)'}
                  aria-label="将当前图片安全移入系统回收站"
                  onclick={handleTrashCurrentPhoto}
                >
                  <Icon name="trash" size={14} />
                </button>
              {/if}

              {#if siblingCount > 1}
                <span class="pe-dock-sep"></span>
                <button
                  type="button"
                  class="pe-dock-btn"
                  class:active={prefs.showFilmstrip}
                  title="显示 / 隐藏底部缩略图胶片栏 (B)"
                  aria-label="显示或隐藏底部缩略图胶片栏"
                  onclick={() => updatePrefs({ showFilmstrip: !prefs.showFilmstrip })}
                >
                  <Icon name="film" size={14} />
                </button>
              {/if}
            </div>
          {/if}

          {#if showOriginal}
            <div class="pe-stage-badge no-print">原图预览（按 \ 返回编辑效果）</div>
          {/if}

          <!-- Floating Inline Text Annotation Input -->
          {#if textDraftOpen}
            <div
              class="pe-text-popover card no-print"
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
          <div class="pe-drop-overlay no-print">
            <strong>松开鼠标立即打开查看该照片</strong>
          </div>
        {/if}

        {#if busyLabel}
          <div class="pe-busy-pill no-print">
            <Icon name="loader" size={14} />
            <span>{busyLabel}</span>
          </div>
        {/if}

        {#if statusToast}
          <div class="pe-toast no-print" role="status">{statusToast}</div>
        {/if}
      </div>

      <!-- Right Inspector Sidebar (Editor Mode) -->
      {#if workspaceMode === 'editor'}
        <aside class="pe-inspector no-print" aria-label="照片编辑属性面板">
          <div class="pe-editor-bar">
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
              title="原图对比 (\)"
              aria-label="切换原图对比预览"
              onclick={() => (showOriginal = !showOriginal)}
            >
              原图对比
            </button>
          </div>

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
                        onpointercancel={endSliderGesture}
                        onchange={endSliderGesture}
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
                        oninput={(e) =>
                          handleResizeWidthInput(Number((e.currentTarget as HTMLInputElement).value))}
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
                        oninput={(e) =>
                          handleResizeHeightInput(Number((e.currentTarget as HTMLInputElement).value))}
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
          {:else if activeTab === 'cutout'}
            {@const cu = editState.cutout ?? createDefaultCutoutStyle()}
            <div class="pe-panel">
              <div class="pe-panel-head">
                <h3>智能抠图与证件照换底</h3>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  disabled={!sourceImage}
                  aria-label="重置抠图与换底设置"
                  onclick={() => {
                    pushUndoSnapshot();
                    editState = { ...editState, cutout: createDefaultCutoutStyle() };
                  }}
                >
                  重置
                </button>
              </div>

              <section class="pe-section">
                <label class="pe-check-row">
                  <input
                    type="checkbox"
                    checked={cu.enabled}
                    disabled={!sourceImage}
                    aria-label="启用智能主体抠图去除背景"
                    onchange={(e) => {
                      pushUndoSnapshot();
                      updateCutoutPatch({ enabled: (e.currentTarget as HTMLInputElement).checked });
                    }}
                  />
                  <span>启用智能边界抠图（去除纯色 / 证件照 / 印章背景）</span>
                </label>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>背景识别容差</span>
                    <span class="mono">{cu.tolerance}</span>
                  </div>
                  <input
                    type="range"
                    min="8"
                    max="140"
                    step="2"
                    disabled={!sourceImage || !cu.enabled}
                    value={cu.tolerance}
                    aria-label="调整抠图颜色容差"
                    onpointerdown={beginSliderGesture}
                    oninput={(e) => updateCutoutPatch({ tolerance: Number((e.currentTarget as HTMLInputElement).value) })}
                    onpointerup={endSliderGesture}
                  />
                </label>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>边缘羽化过渡</span>
                    <span class="mono">{cu.feather}</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="60"
                    step="2"
                    disabled={!sourceImage || !cu.enabled}
                    value={cu.feather}
                    aria-label="调整抠图边缘柔化羽化度"
                    onpointerdown={beginSliderGesture}
                    oninput={(e) => updateCutoutPatch({ feather: Number((e.currentTarget as HTMLInputElement).value) })}
                    onpointerup={endSliderGesture}
                  />
                </label>
              </section>

              <section class="pe-section">
                <div class="pe-sec-label">一键替换证件照底色 / 透明 PNG</div>
                <div class="pe-filter-grid">
                  {#each [
                    { id: 'transparent', name: '透明底 PNG', swatch: 'repeating-conic-gradient(#cbd5e1 0% 25%, #fff 0% 50%) 50% / 10px 10px' },
                    { id: 'white', name: '证件纯白', swatch: '#ffffff' },
                    { id: 'id_blue', name: '经典证件蓝', swatch: '#438edb' },
                    { id: 'id_red', name: '标准证件红', swatch: '#d92d20' },
                    { id: 'id_grad_blue', name: '渐变商务蓝', swatch: 'linear-gradient(180deg,#2672cc,#54b6f2)' },
                    { id: 'custom', name: '自定义底色', swatch: cu.customColor },
                  ] as bg (bg.id)}
                    <button
                      type="button"
                      class="pe-filter-chip"
                      class:active={cu.enabled && cu.backdropMode === bg.id}
                      disabled={!sourceImage}
                      aria-label={`将抠图背景设为${bg.name}`}
                      onclick={() => {
                        pushUndoSnapshot();
                        updateCutoutPatch({ enabled: true, backdropMode: bg.id as CutoutBackdropMode });
                      }}
                    >
                      <span class="pe-filter-swatch" style:background={bg.swatch}></span>
                      <span>{bg.name}</span>
                    </button>
                  {/each}
                </div>

                {#if cu.backdropMode === 'custom'}
                  <label class="pe-field">
                    <span>自定义背景颜色</span>
                    <input
                      type="color"
                      value={cu.customColor}
                      aria-label="选择自定义换底颜色"
                      oninput={(e) => updateCutoutPatch({ enabled: true, customColor: (e.currentTarget as HTMLInputElement).value })}
                    />
                  </label>
                {/if}
              </section>

              <section class="pe-section">
                <div class="pe-sec-label">标准证件照尺寸一键排版裁切</div>
                <div class="pe-stack-btns">
                  {#each ID_PHOTO_SIZE_PRESETS as preset (preset.id)}
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary full"
                      disabled={!sourceImage}
                      aria-label={`套用${preset.label}标准尺寸`}
                      onclick={() => applyIdPhotoPreset(preset)}
                    >
                      <span>{preset.label}</span>
                      <span class="mono" style:margin-left="auto" style:opacity="0.78">{preset.widthPx}×{preset.heightPx}</span>
                    </button>
                  {/each}
                </div>
              </section>

              <section class="pe-section">
                <div class="pe-panel-head" style="margin-bottom: 6px;">
                  <div class="pe-sec-label" style="margin: 0;">人像自然美颜与证件照换正装</div>
                  <button
                    type="button"
                    class="btn btn-xs btn-ghost"
                    disabled={!hasActivePortraitBeauty()}
                    aria-label="重置人像美颜与换装参数"
                    onclick={() => {
                      portraitBeauty = createDefaultPortraitBeautyConfig();
                      spotHealStrokes = [];
                    }}
                  >
                    重置美颜
                  </button>
                </div>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>智能磨皮（保留发丝与五官）</span>
                    <span class="mono">{portraitBeauty.smooth}</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="2"
                    disabled={!sourceImage}
                    bind:value={portraitBeauty.smooth}
                    aria-label="调整人像智能磨皮强度"
                  />
                </label>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>自然美白提亮</span>
                    <span class="mono">{portraitBeauty.whiten}</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="2"
                    disabled={!sourceImage}
                    bind:value={portraitBeauty.whiten}
                    aria-label="调整人像自然美白强度"
                  />
                </label>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>红润气色</span>
                    <span class="mono">{portraitBeauty.rosy}</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="2"
                    disabled={!sourceImage}
                    bind:value={portraitBeauty.rosy}
                    aria-label="调整人像红润气色强度"
                  />
                </label>

                <label class="pe-slider-row">
                  <div class="pe-slider-meta">
                    <span>眼部提神</span>
                    <span class="mono">{portraitBeauty.eyeBrighten}</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="2"
                    disabled={!sourceImage}
                    bind:value={portraitBeauty.eyeBrighten}
                    aria-label="调整眼部提神强度"
                  />
                </label>

                <div class="pe-sec-label" style="margin-top: 8px;">证件照一键换正装</div>
                <div class="pe-filter-grid">
                  {#each ID_PHOTO_OUTFIT_OPTIONS as outfit (outfit.id)}
                    <button
                      type="button"
                      class="pe-filter-chip"
                      class:active={portraitBeauty.outfitPreset === outfit.id}
                      disabled={!sourceImage}
                      aria-label={`证件照服装：${outfit.label}`}
                      onclick={() => {
                        portraitBeauty = {
                          ...portraitBeauty,
                          outfitPreset: outfit.id as IdPhotoOutfitPreset,
                        };
                        dirty = true;
                      }}
                    >
                      <span
                        class="pe-filter-swatch"
                        style:background={outfit.swatch === 'transparent'
                          ? 'repeating-conic-gradient(#cbd5e1 0% 25%, #fff 0% 50%) 50% / 10px 10px'
                          : outfit.swatch}
                      ></span>
                      <span>{outfit.label}</span>
                    </button>
                  {/each}
                </div>
              </section>
            </div>
          {:else if activeTab === 'raw'}
            <PhotoRawDevelopPanel
              filePath={session?.sourcePath ?? null}
              frameId={session?.frameId ?? null}
              formatLabel={session?.formatLabel ?? ''}
              onPreviewDataUrl={(url) => {
                rawPreviewDataUrl = url;
              }}
              onApplyDeveloped={(res) => {
                rawPreviewDataUrl = null;
                handleApplyAiImageResult({
                  ...res,
                  usedAiPack: false,
                  actionLabel: '16 位深度相机显影',
                  elapsedMs: 0,
                });
              }}
              onNotify={flashToast}
            />
          {:else if activeTab === 'ai'}
            <PhotoAiPanel
              getCurrentRgba={async () => (sourceImage ? renderFullResRgba(false) : null)}
              currentWidth={srcWidth}
              currentHeight={srcHeight}
              onApplyResult={handleApplyAiImageResult}
              onActivateInpaintTool={() => {
                activeTab = 'annotate';
                activeAnnotTool = 'eraser';
                flashToast('已切换至魔法消除笔，涂抹杂物即可智能填补背景');
              }}
              onNotify={flashToast}
            />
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

                {#if exportFormat === 'ico'}
                  <div class="pe-ico-multi-box">
                    <div class="pe-ico-multi-label">多尺寸 ICO 图标层（可选 16–256px）</div>
                    <div class="pe-ico-multi-grid">
                      {#each ICO_SIZE_PRESETS as sz (sz)}
                        <label class="pe-ico-multi-chk">
                          <input
                            type="checkbox"
                            checked={exportIcoSizes.includes(sz)}
                            aria-label={`勾选打包 ${sz}×${sz} ICO 图标尺寸层`}
                            onchange={() => toggleExportIcoSize(sz)}
                          />
                          <span class="mono">{sz}px</span>
                        </label>
                      {/each}
                    </div>
                    <button
                      type="button"
                      class="btn btn-sm btn-primary full"
                      disabled={!sourceImage || exportIcoBusy || Boolean(busyLabel)}
                      aria-label="打包导出包含所选多尺寸层的 ICO 图标文件"
                      onclick={() => void handleExportMultiSizeIcoFromEditor()}
                    >
                      <Icon name="download" size={13} />
                      {exportIcoBusy
                        ? '正在打包多尺寸 ICO…'
                        : `打包导出多尺寸 ICO (${exportIcoSizes.length} 层)…`}
                    </button>
                  </div>
                {/if}

                <label class="pe-check-row">
                  <input
                    type="checkbox"
                    bind:checked={saveToHistory}
                    aria-label="保存后同步记录到 PinShot 历史记录"
                  />
                  <span>保存后同步加入历史记录</span>
                </label>
              </section>

              <section class="pe-section">
                <div class="pe-stack-btns">
                  <button
                    type="button"
                    class="btn btn-primary full"
                    disabled={!sourceImage || Boolean(busyLabel)}
                    aria-label="选择保存路径另存为新照片文件"
                    onclick={() => void handleSaveAs()}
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
                    onclick={() => void handleOpenSplitCompare()}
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
      {/if}

      <!-- Right PSD Per-Layer Visibility & Single-Layer PNG Export Drawer -->
      {#if showPsdLayersDrawer && isPsdSession && session?.sourcePath}
        <div class="no-print pe-info-host">
          <PhotoPsdLayersDrawer
            filePath={session.sourcePath}
            fileName={session.fileName}
            onCompositeUpdated={(comp) => void handlePsdCompositeUpdated(comp)}
            onNotify={flashToast}
            onClose={() => (showPsdLayersDrawer = false)}
          />
        </div>
      {/if}

      <!-- Right EXIF Info & Histogram Drawer (`I`) -->
      {#if showInfoDrawer && session}
        <div class="no-print pe-info-host">
          <PhotoInfoDrawer
            {session}
            {sourceImage}
            currentWidth={outputDims.width}
            currentHeight={outputDims.height}
            {activeTiffPage}
            onClose={() => (showInfoDrawer = false)}
            onRevealInFolder={handleRevealInFolder}
            onExportCleanNoExif={() => void handleSaveAs('_clean')}
            onNotify={flashToast}
            onSelectTiffPage={handleSelectTiffPage}
            onLosslessRotateJpeg={handleLosslessRotateJpeg}
            onLosslessStripPrivacy={handleLosslessStripPrivacy}
            onUpdateExifDatetime={handleUpdateExifDatetime}
          />
        </div>
      {/if}
    {/if}
  </div>

  <!-- Bottom High-Speed Thumbnail Filmstrip (Toggleable via `B`) -->
  {#if workspaceMode !== 'gallery' && session && siblingCount > 1 && prefs.showFilmstrip && !slideshowActive && !(minimalMode && workspaceMode === 'viewer')}
    <footer class="pe-filmstrip no-print" aria-label="同目录照片高清缩略图胶片栏">
      <div class="pe-film-meta">
        <span class="mono">{activeSortedIndex + 1}/{siblingCount}</span>
        <select
          class="pe-film-sort"
          value={prefs.sortField}
          aria-label="切换同目录照片排序方式"
          onchange={(e) =>
            updatePrefs({
              sortField: (e.currentTarget as HTMLSelectElement).value as ViewerSortField,
            })}
        >
          <option value="name">名称</option>
          <option value="modified">时间</option>
          <option value="size">大小</option>
          <option value="format">格式</option>
        </select>
      </div>
      <div class="pe-film-scroll" bind:this={filmstripScrollEl}>
        {#each sortedSiblings as sib (sib.path)}
          {@const isCur = sib.path === session.sourcePath}
          <button
            type="button"
            class="pe-thumb-item"
            class:active={isCur}
            title={`${sib.fileName}${sib.fileSizeBytes > 0 ? ` · ${formatFileSize(sib.fileSizeBytes)}` : ''}`}
            aria-label={`切换到同目录照片 ${sib.fileName}`}
            onclick={() => void handleOpenPath(sib.path)}
          >
            {#if sib.thumbToken}
              <img
                src={photoThumbUrl(sib.thumbToken)}
                alt={sib.fileName}
                class="pe-thumb-img"
                loading="lazy"
                decoding="async"
              />
            {:else}
              <span class="pe-thumb-text">{sib.fileName}</span>
            {/if}
          </button>
        {/each}
      </div>
    </footer>
  {/if}

  <!-- Right-Click Context Menu -->
  {#if contextMenu && sourceImage}
    <div
      class="pe-ctx-menu card no-print"
      role="menu"
      aria-label="看图右键快捷菜单"
      style:left={`${contextMenu.x}px`}
      style:top={`${contextMenu.y}px`}
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        if (e.key === 'Escape') contextMenu = null;
      }}
      tabindex="-1"
    >
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="复制图片到剪贴板" onclick={() => { contextMenu = null; void handleCopyPhoto(); }}>
        <span>复制图片</span><kbd>Ctrl+C</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="另存为新文件" onclick={() => { contextMenu = null; void handleSaveAs(); }}>
        <span>另存为…</span><kbd>Ctrl+S</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="进入裁剪与精修编辑" onclick={() => enterEditTab('crop')}>
        <span>裁剪 / 调色 / 标注</span><kbd>E</kbd>
      </button>
      <div class="pe-ctx-sep"></div>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="向左旋转 90 度" onclick={() => { contextMenu = null; handleRotate90(-90); }}>
        <span>向左旋转 90°</span><kbd>L</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="向右旋转 90 度" onclick={() => { contextMenu = null; handleRotate90(90); }}>
        <span>向右旋转 90°</span><kbd>R</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="切换 1:1 实际尺寸与适应窗口" onclick={() => { contextMenu = null; toggleFitOrActualSize(); }}>
        <span>实际尺寸 / 适应窗口</span><kbd>Ctrl+1</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="启动幻灯片放映" onclick={() => { contextMenu = null; toggleSlideshow(); }}>
        <span>幻灯片放映</span><kbd>F5</kbd>
      </button>
      <div class="pe-ctx-sep"></div>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="开启像素取色放大镜" onclick={() => { contextMenu = null; eyedropperActive = !eyedropperActive; }}>
        <span>像素取色放大镜</span><kbd>K</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="识别图中文字 OCR" onclick={() => { contextMenu = null; void handleRunOcr(); }}>
        <span>离线 OCR 识字 / 表格</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="识别图中二维码" onclick={() => { contextMenu = null; void handleScanQr(); }}>
        <span>离线识别二维码</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开双图卷帘对比" onclick={() => { contextMenu = null; void handleOpenSplitCompare(); }}>
        <span>双图分屏对比</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开二至四图同步缩放选片对比" onclick={() => { contextMenu = null; showQuadCompareModal = true; }}>
        <span>2/3/4 图同屏选片对比</span><kbd>C</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开多图合成 GIF 动图工具" onclick={() => openArchiveGifStudio('gif')}>
        <span>多图合成 GIF 动图</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开九宫格切图与杂志画报拼图" onclick={() => openArchiveGifStudio('slicer')}>
        <span>九宫格切图与杂志画报</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开压缩包直读看图工具" onclick={() => openArchiveGifStudio('archive')}>
        <span>压缩包直读看图</span>
      </button>
      {#if isPsdSession && session?.sourcePath}
        <button type="button" role="menuitem" class="pe-ctx-item" aria-label="切换 PSD 图层显隐与单层导出抽屉" onclick={() => { contextMenu = null; showPsdLayersDrawer = !showPsdLayersDrawer; }}>
          <span>PSD 分层显隐与切图</span>
        </button>
      {/if}
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="置顶贴图到桌面" onclick={() => { contextMenu = null; void handlePinPhoto(); }}>
        <span>置顶贴图到桌面</span>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打开批量图片工具箱" onclick={() => openBatchToolkit()}>
        <span>批量转格式 / 改尺寸 / 拼图</span>
      </button>
      <div class="pe-ctx-sep"></div>
      {#if session?.sourcePath}
        <button type="button" role="menuitem" class="pe-ctx-item" aria-label="设为系统桌面壁纸" onclick={() => { contextMenu = null; void handleSetWallpaper(); }}>
          <span>设为桌面壁纸</span>
        </button>
        <button type="button" role="menuitem" class="pe-ctx-item" aria-label="重命名当前图片文件" onclick={openRenameModal}>
          <span>重命名文件</span><kbd>F2</kbd>
        </button>
        <button type="button" role="menuitem" class="pe-ctx-item" aria-label="在系统文件夹中显示" onclick={() => { contextMenu = null; void handleRevealInFolder(); }}>
          <span>打开所在文件夹</span>
        </button>
      {/if}
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="打印当前图片" onclick={handlePrintPhoto}>
        <span>打印图片</span><kbd>Ctrl+P</kbd>
      </button>
      <button type="button" role="menuitem" class="pe-ctx-item" aria-label="查看图片属性与 EXIF" onclick={() => { contextMenu = null; showInfoDrawer = true; }}>
        <span>图片属性与 EXIF</span><kbd>I</kbd>
      </button>
      {#if session?.sourcePath}
        <div class="pe-ctx-sep"></div>
        <button type="button" role="menuitem" class="pe-ctx-item danger" aria-label="安全移入系统回收站" onclick={() => { contextMenu = null; void handleTrashCurrentPhoto(); }}>
          <span>移入回收站</span><kbd>Del</kbd>
        </button>
      {/if}
    </div>
  {/if}

  <!-- Inline Rename Modal (`F2`) -->
  {#if renameModalOpen && session}
    <div
      class="pe-modal-scrim no-print"
      role="dialog"
      aria-modal="true"
      aria-label="重命名图片文件"
      tabindex="-1"
      use:modalFocus
      onclick={(e) => {
        if (e.target === e.currentTarget) renameModalOpen = false;
      }}
      onkeydown={(e) => {
        if (e.key === 'Escape') renameModalOpen = false;
      }}
    >
      <div class="pe-small-modal card">
        <h3>重命名图片文件</h3>
        <input
          bind:this={renameInputEl}
          type="text"
          bind:value={renameDraft}
          class="pe-rename-input"
          aria-label="输入新的图片文件名"
          onkeydown={(e) => {
            if (e.isComposing || e.keyCode === 229) return;
            if (e.key === 'Enter') {
              e.preventDefault();
              void commitRename();
            }
          }}
        />
        <div class="pe-modal-acts">
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="取消重命名"
            onclick={() => (renameModalOpen = false)}
          >
            取消
          </button>
          <button
            type="button"
            class="btn btn-sm btn-primary"
            aria-label="确认重命名文件"
            onclick={() => void commitRename()}
          >
            确认重命名
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Shortcut Cheat Sheet Modal (`?`) -->
  {#if showShortcutModal}
    <div
      class="pe-modal-scrim no-print"
      role="dialog"
      aria-modal="true"
      aria-label="极速看图快捷键列表"
      tabindex="-1"
      use:modalFocus
      onclick={(e) => {
        if (e.target === e.currentTarget) showShortcutModal = false;
      }}
      onkeydown={(e) => {
        if (e.key === 'Escape') showShortcutModal = false;
      }}
    >
      <div class="pe-shortcut-modal card">
        <div class="pe-panel-head">
          <h3>极速看图快捷键速查</h3>
          <button
            type="button"
            class="btn btn-sm btn-ghost"
            aria-label="关闭快捷键速查窗口"
            onclick={() => (showShortcutModal = false)}
          >
            <Icon name="x" size={14} />
          </button>
        </div>
        <div class="pe-sc-list">
          {#each SHORTCUT_ITEMS as sc (sc.keys)}
            <div class="pe-sc-row">
              <span>{sc.label}</span>
              <kbd class="mono">{sc.keys}</kbd>
            </div>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  <!-- Batch Image Processing Toolkit Modal -->
  {#if showBatchModal && session}
    <div class="no-print">
      <PhotoBatchModal
        initialPaths={batchInitialPaths}
        siblings={sortedSiblings}
        defaultTargetDir={session.folderPath ?? ''}
        onClose={() => (showBatchModal = false)}
        onNotify={flashToast}
        onStripPrivacyBatch={(paths, dir) => photoStripExifPrivacyBatch(paths, dir)}
      />
    </div>
  {/if}

  <!-- Poster & Collage Template Studio Modal -->
  {#if showCollageModal && session}
    <div class="no-print">
      <PhotoCollageModal
        initialPaths={batchInitialPaths}
        siblings={sortedSiblings}
        defaultTargetDir={session.folderPath ?? ''}
        onClose={() => (showCollageModal = false)}
        onNotify={flashToast}
      />
    </div>
  {/if}

  <!-- Default Photo Viewer & Context Menu Association Modal -->
  {#if showFileAssocModal}
    <div class="no-print">
      <PhotoFileAssocModal
        onClose={() => (showFileAssocModal = false)}
        onNotify={flashToast}
      />
    </div>
  {/if}

  <!-- Similar / Duplicate Image Cleanup Modal -->
  {#if showDuplicateModal && session?.folderPath}
    <div class="no-print">
      <PhotoDuplicateModal
        folderPath={session.folderPath}
        onClose={() => (showDuplicateModal = false)}
        onOpenPhoto={(p) => {
          workspaceMode = 'viewer';
          void handleOpenPath(p);
        }}
        onCleaned={(removed) => {
          flashToast(`已将 ${removed} 张重复图片安全移入回收站`);
          if (session?.sourcePath) {
            void handleOpenPath(session.sourcePath);
          }
        }}
      />
    </div>
  {/if}

  <!-- 300 DPI Multi-Size Photo & ID Print Studio Modal -->
  {#if printSheetOpen}
    <div class="no-print">
      <PhotoPrintModal
        sourcePaths={printSheetPaths}
        activeFrameId={session?.frameId ?? null}
        defaultStem={baseStemFromSession('_300dpi_print')}
        onClose={() => (printSheetOpen = false)}
        onTriggerSystemPrint={triggerDedicatedSheetPrint}
        onNotify={flashToast}
      />
    </div>
  {/if}

  <!-- 10,000+ Virtualized Photo Gallery Wall Modal (Stars / Color Tags / GPS Clustering) -->
  {#if showGalleryWallModal}
    <div class="no-print">
      <PhotoGalleryWallModal
        initialFolderPath={session?.folderPath ?? null}
        activePath={session?.sourcePath ?? null}
        onOpenPhoto={(p) => {
          showGalleryWallModal = false;
          workspaceMode = 'viewer';
          void handleOpenPath(p);
        }}
        onOpenBatchWithPaths={(paths) => {
          showGalleryWallModal = false;
          openBatchToolkit(paths);
        }}
        onPrintSelected={(paths) => {
          showGalleryWallModal = false;
          openMultiUpPrintModal(paths);
        }}
        onNotify={flashToast}
        onClose={() => (showGalleryWallModal = false)}
      />
    </div>
  {/if}

  <!-- Archive Direct Comic/Photo Viewer + Multi-Photo GIF + 4/6/9 Grid & Magazine Collage Modal -->
  {#if showArchiveGifModal}
    <div class="no-print">
      <PhotoArchiveAndGifModal
        initialTab={archiveGifInitialTab}
        activeSourcePath={session?.sourcePath ?? null}
        activeFrameId={session?.frameId ?? null}
        siblings={sortedSiblings}
        defaultTargetDir={session?.folderPath ?? ''}
        {activeArchive}
        {activeArchiveEntryIndex}
        initialArchivePath={pendingLockedArchivePath}
        onOpenArchiveInViewer={(archive, entryIndex, decoded) => {
          showArchiveGifModal = false;
          pendingLockedArchivePath = null;
          workspaceMode = 'viewer';
          activeArchiveFolder = '__ALL__';
          void loadAndHydrateArchiveEntry(archive, entryIndex, decoded);
        }}
        onNotify={flashToast}
        onClose={() => {
          showArchiveGifModal = false;
          pendingLockedArchivePath = null;
        }}
      />
    </div>
  {/if}

  <!-- 2/3/4-Up Synchronized Zoom & Pan Cull/Compare Modal -->
  {#if showQuadCompareModal}
    <div class="no-print">
      <PhotoQuadCompareModal
        activePath={session?.sourcePath ?? null}
        folderPath={session?.folderPath ?? null}
        siblings={sortedSiblings}
        onSelectWinner={(winnerPath) => {
          showQuadCompareModal = false;
          workspaceMode = 'viewer';
          void handleOpenPath(winnerPath);
        }}
        onNotify={flashToast}
        onClose={() => (showQuadCompareModal = false)}
      />
    </div>
  {/if}

  <!-- Hidden Local Audio Element for Slideshow Background Music -->
  <audio
    bind:this={bgmAudioEl}
    src={bgmObjectUrl ?? undefined}
    loop
    preload="auto"
    class="no-print"
    style="display: none;"
  ></audio>

  <!-- Dedicated 300 DPI Composed A4 Print Sheet (Visible Only During @media print) -->
  {#if dedicatedPrintSheetUrl}
    <div class="pe-dedicated-a4-print print-only">
      <img src={dedicatedPrintSheetUrl} alt="300 DPI A4 打印排版成品页" />
    </div>
  {/if}
</div>

<style>
  .pe-shell {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100vw;
    height: 100vh;
    background: var(--bg-canvas);
    color: var(--text-primary);
    overflow: hidden;
  }

  .pe-minimal-pill {
    position: fixed;
    top: 12px;
    right: 12px;
    z-index: 60;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--bg-card) 82%, transparent);
    border: 1px solid var(--border-subtle);
    backdrop-filter: blur(10px);
    opacity: 0.25;
    transition: opacity 160ms ease;
  }

  .pe-minimal-pill:hover,
  .pe-minimal-pill:focus-within {
    opacity: 1;
  }

  .pe-topbar {
    min-height: 46px;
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
    z-index: 40;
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
    max-width: 220px;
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

  .pe-pill-anim {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: color-mix(in srgb, var(--brand-primary) 30%, transparent);
  }

  .pe-pill-dirty {
    background: var(--status-warning-bg);
    color: var(--status-warning);
    border-color: color-mix(in srgb, var(--status-warning) 30%, transparent);
  }

  .pe-mode-switch {
    display: inline-flex;
    padding: 2px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    gap: 2px;
  }

  .pe-mode-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    transition: background 120ms ease, color 120ms ease;
  }

  .pe-mode-pill:hover:not(:disabled) {
    color: var(--text-primary);
  }

  .pe-mode-pill.active {
    background: var(--brand-primary);
    color: #fff;
  }

  .pe-backdrop-anchor {
    position: relative;
  }

  .pe-backdrop-pop {
    position: fixed;
    top: 52px;
    right: 16px;
    width: 268px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 95;
    box-shadow: var(--shadow-lg);
  }

  .pe-theme-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .pe-pop-label {
    font-size: 11px;
    font-weight: 700;
    color: var(--text-muted);
  }

  .pe-bd-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .pe-bd-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 11.5px;
    cursor: pointer;
  }

  .pe-bd-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .pe-bd-swatch {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    border: 1px solid rgba(148, 163, 184, 0.45);
    flex-shrink: 0;
  }

  .pe-pop-check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    cursor: pointer;
  }

  .pe-body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .pe-info-host {
    display: flex;
    min-height: 0;
  }

  .pe-rail {
    width: 68px;
    flex-shrink: 0;
    background: var(--bg-sidebar);
    border-inline-end: 1px solid var(--border-subtle);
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
    overflow: hidden;
    user-select: none;
  }

  .pe-stage.bd-obsidian {
    background: #0d1017;
  }

  .pe-stage.bd-neutral {
    background: #2b303b;
  }

  .pe-stage.bd-light {
    background: #f3f5f8;
  }

  .pe-stage.bd-checker {
    background-color: #e2e8f0;
    background-image:
      linear-gradient(45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(-45deg, #cbd5e1 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #cbd5e1 75%),
      linear-gradient(-45deg, transparent 75%, #cbd5e1 75%);
    background-size: 20px 20px;
    background-position: 0 0, 0 10px, 10px -10px, -10px 0;
  }

  .pe-stage.can-pan {
    cursor: grab;
  }

  .pe-stage.is-panning {
    cursor: grabbing;
  }

  .pe-stage.eyedropper-cursor {
    cursor: crosshair;
  }

  .pe-stage.drop-active {
    outline: 2px dashed var(--brand-primary);
    outline-offset: -8px;
  }

  .pe-edge-nav {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 44px;
    height: 76px;
    border-radius: 12px;
    background: rgba(15, 23, 42, 0.56);
    border: 1px solid rgba(255, 255, 255, 0.14);
    color: #f8fafc;
    font-size: 30px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    z-index: 25;
    opacity: 0.45;
    transition: opacity 140ms ease, background 140ms ease, transform 140ms ease;
  }

  .pe-edge-nav.prev {
    left: 14px;
  }

  .pe-edge-nav.next {
    right: 14px;
  }

  .pe-stage:hover .pe-edge-nav:not(:disabled),
  .pe-edge-nav:focus-visible {
    opacity: 0.92;
  }

  .pe-edge-nav:hover:not(:disabled) {
    background: rgba(15, 23, 42, 0.85);
    transform: translateY(-50%) scale(1.05);
  }

  .pe-edge-nav:disabled {
    opacity: 0.14;
    cursor: default;
  }

  .pe-canvas-wrap {
    position: relative;
    flex-shrink: 0;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.28);
    border-radius: 3px;
    will-change: transform;
    background-image:
      linear-gradient(45deg, rgba(148, 163, 184, 0.22) 25%, transparent 25%),
      linear-gradient(-45deg, rgba(148, 163, 184, 0.22) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, rgba(148, 163, 184, 0.22) 75%),
      linear-gradient(-45deg, transparent 75%, rgba(148, 163, 184, 0.22) 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0;
  }

  .pe-canvas-wrap.no-checker {
    background-image: none;
    background: transparent;
  }

  .pe-canvas-wrap.slide-fade {
    animation: slideFadeIn 340ms ease-out;
  }

  .pe-canvas-wrap.slide-push {
    animation: slidePushIn 380ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pe-canvas-wrap.slide-zoom {
    animation: slideZoomIn 380ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pe-canvas-wrap.slide-blinds {
    animation: slideBlindsIn 420ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pe-canvas-wrap.slide-flip3d {
    transform-style: preserve-3d;
    animation: slideFlip3dIn 460ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  @keyframes slideFadeIn {
    from {
      opacity: 0.18;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes slidePushIn {
    from {
      opacity: 0.22;
      translate: 64px 0;
    }
    to {
      opacity: 1;
      translate: 0 0;
    }
  }

  @keyframes slideZoomIn {
    from {
      opacity: 0.2;
      scale: 0.94;
    }
    to {
      opacity: 1;
      scale: 1;
    }
  }

  @keyframes slideBlindsIn {
    0% {
      opacity: 0.25;
      clip-path: inset(0 100% 0 0);
    }
    55% {
      opacity: 0.92;
    }
    100% {
      opacity: 1;
      clip-path: inset(0 0 0 0);
    }
  }

  @keyframes slideFlip3dIn {
    from {
      opacity: 0.2;
      rotate: 0 1 0 -68deg;
      scale: 0.95;
    }
    to {
      opacity: 1;
      rotate: 0 1 0 0deg;
      scale: 1;
    }
  }

  .pe-anim-img {
    position: absolute;
    inset: 0;
    display: block;
    object-fit: contain;
    pointer-events: none;
  }

  .pe-canvas {
    display: block;
    border-radius: 3px;
    touch-action: none;
  }

  .pe-canvas.hidden-under-anim {
    opacity: 0;
    pointer-events: none;
  }

  .pe-canvas.annot-cursor {
    cursor: crosshair;
  }

  /* Classic Floating Viewer Bottom Control Dock */
  .pe-viewer-dock {
    position: absolute;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 5px 8px;
    border-radius: 12px;
    background: rgba(17, 20, 30, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(12px);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.36);
    max-width: calc(100% - 28px);
    overflow-x: auto;
    scrollbar-width: none;
    z-index: 28;
  }

  .pe-viewer-dock::-webkit-scrollbar {
    display: none;
  }

  .pe-dock-btn {
    height: 30px;
    min-width: 30px;
    padding: 0 7px;
    border-radius: 7px;
    background: transparent;
    color: #eef2ff;
    font-size: 13px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 110ms ease, color 110ms ease;
  }

  .pe-dock-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.15);
  }

  .pe-dock-btn.active {
    background: var(--brand-primary);
    color: #fff;
  }

  .pe-dock-btn.danger {
    background: rgba(239, 68, 68, 0.3);
    color: #fca5a5;
  }

  .pe-dock-btn:disabled {
    opacity: 0.34;
    cursor: default;
  }

  .pe-dock-zoom {
    min-width: 50px;
    font-size: 11.5px;
  }

  .pe-dock-sep {
    width: 1px;
    height: 18px;
    background: rgba(255, 255, 255, 0.18);
    margin: 0 4px;
    flex-shrink: 0;
  }

  /* Slideshow, Archive Direct Comic Reader & Dirty Save Floating Banners */
  .pe-slideshow-bar,
  .pe-archive-bar,
  .pe-dirty-banner {
    position: absolute;
    top: 14px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 999px;
    background: rgba(17, 20, 30, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #f8fafc;
    font-size: 12px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.34);
    max-width: calc(100% - 28px);
    overflow-x: auto;
    scrollbar-width: none;
    z-index: 30;
  }

  .pe-slideshow-bar::-webkit-scrollbar,
  .pe-archive-bar::-webkit-scrollbar {
    display: none;
  }

  .pe-archive-title {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pe-ss-bgm-range {
    width: 72px;
    accent-color: #3b82f6;
    cursor: pointer;
  }

  .pe-ss-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #10b981;
  }

  .pe-ss-select {
    height: 24px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.22);
    background: rgba(255, 255, 255, 0.1);
    color: #f8fafc;
    font-size: 11.5px;
  }

  .pe-ss-select option {
    background: #191b24;
    color: #f8fafc;
  }

  .pe-hud-btn {
    padding: 3px 9px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.14);
    color: #f8fafc;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    white-space: nowrap;
  }

  .pe-hud-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }

  .pe-hud-btn.primary,
  .pe-hud-btn.active {
    background: var(--brand-primary);
    color: #fff;
  }

  .pe-hud-btn.danger {
    background: rgba(239, 68, 68, 0.32);
    color: #fecaca;
  }

  /* Eagle-Eye Navigator Minimap */
  .pe-minimap {
    position: absolute;
    right: 16px;
    bottom: 64px;
    width: 148px;
    height: 104px;
    border-radius: 9px;
    overflow: hidden;
    background: rgba(11, 14, 22, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.22);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);
    cursor: crosshair;
    z-index: 26;
    touch-action: none;
  }

  .pe-minimap-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
    opacity: 0.86;
  }

  .pe-minimap-box {
    position: absolute;
    border: 1.5px solid #60a5fa;
    background: rgba(59, 130, 246, 0.22);
    box-shadow: 0 0 0 999px rgba(0, 0, 0, 0.34);
    pointer-events: none;
  }

  .pe-minimap-zoom {
    position: absolute;
    right: 4px;
    bottom: 3px;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.85);
    color: #f8fafc;
    font-size: 10px;
    pointer-events: none;
  }

  /* Live Pixel Eyedropper Loupe */
  .pe-loupe {
    position: absolute;
    width: 146px;
    padding: 6px;
    border-radius: 10px;
    background: rgba(15, 20, 32, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.2);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.5);
    color: #f8fafc;
    pointer-events: none;
    z-index: 45;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pe-loupe-canvas {
    width: 132px;
    height: 110px;
    border-radius: 6px;
    display: block;
    image-rendering: pixelated;
  }

  .pe-loupe-meta {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .pe-loupe-swatch {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.35);
    flex-shrink: 0;
  }

  .pe-loupe-vals {
    display: flex;
    flex-direction: column;
    font-size: 10px;
    line-height: 1.3;
    color: #cbd5e1;
  }

  .pe-loupe-vals strong {
    color: #fff;
    font-size: 11px;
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

  .pe-grid-line.v1 { left: 33.333%; top: 0; bottom: 0; width: 1px; }
  .pe-grid-line.v2 { left: 66.666%; top: 0; bottom: 0; width: 1px; }
  .pe-grid-line.h1 { top: 33.333%; left: 0; right: 0; height: 1px; }
  .pe-grid-line.h2 { top: 66.666%; left: 0; right: 0; height: 1px; }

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
    max-width: 480px;
    padding: 30px 26px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
  }

  .pe-empty-acts {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 4px;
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
    bottom: 66px;
    left: 50%;
    transform: translateX(-50%);
    padding: 7px 14px;
    border-radius: 999px;
    background: var(--bg-hud);
    color: var(--text-on-hud);
    font-size: 12px;
    box-shadow: var(--shadow-hud);
    z-index: 42;
    max-width: 85%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Right Inspector Sidebar (Editor Mode) */
  .pe-inspector {
    width: 304px;
    flex-shrink: 0;
    background: var(--bg-card);
    border-inline-start: 1px solid var(--border-subtle);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }

  .pe-editor-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 14px 0;
  }

  .pe-panel {
    padding: 12px 14px 16px;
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

  /* Bottom High-Speed Thumbnail Filmstrip */
  .pe-filmstrip {
    height: 76px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
    background: var(--bg-card);
    border-top: 1px solid var(--border-subtle);
  }

  .pe-film-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .pe-film-sort {
    height: 22px;
    padding: 0 5px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 11px;
  }

  .pe-film-scroll {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: thin;
    padding-bottom: 2px;
  }

  .pe-thumb-item {
    width: 68px;
    height: 54px;
    flex-shrink: 0;
    border-radius: 7px;
    overflow: hidden;
    border: 2px solid transparent;
    background: #141821;
    padding: 0;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.72;
    transition: opacity 120ms ease, border-color 120ms ease, transform 120ms ease;
  }

  .pe-thumb-item:hover {
    opacity: 1;
    transform: translateY(-1px);
  }

  .pe-thumb-item.active {
    opacity: 1;
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-ring);
    scroll-initial-target: nearest;
  }

  .pe-thumb-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .pe-thumb-text {
    font-size: 10px;
    color: #cbd5e1;
    padding: 0 4px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Right-Click Context Menu */
  .pe-ctx-menu {
    position: fixed;
    width: 216px;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    z-index: 110;
    box-shadow: var(--shadow-lg);
  }

  .pe-ctx-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 6px 10px;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .pe-ctx-item:hover {
    background: var(--bg-surface-subtle);
  }

  .pe-ctx-item.danger {
    color: var(--status-danger);
  }

  .pe-ctx-item kbd {
    font-size: 10.5px;
    color: var(--text-muted);
    font-family: var(--font-mono);
  }

  .pe-ctx-sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border-subtle);
  }

  /* Rename & Shortcut Modals */
  .pe-modal-scrim {
    position: fixed;
    inset: 0;
    z-index: 115;
    background: var(--bg-modal-scrim);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }

  .pe-small-modal {
    width: min(380px, 100%);
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: var(--shadow-lg);
  }

  .pe-small-modal h3 {
    margin: 0;
    font-size: 14.5px;
  }

  .pe-rename-input {
    height: 34px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 13px;
  }

  .pe-modal-acts {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .pe-shortcut-modal {
    width: min(460px, 100%);
    max-height: 82vh;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
    box-shadow: var(--shadow-lg);
  }

  .pe-sc-list {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pe-sc-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 8px;
    border-radius: 7px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
  }

  .pe-sc-row kbd {
    padding: 2px 7px;
    border-radius: 5px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    font-size: 11px;
    color: var(--brand-text);
    white-space: nowrap;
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

  .pe-pop-sep {
    height: 1px;
    margin: 6px 0;
    background: var(--border-subtle);
  }

  /* Browser-style Multi-Tab Bar */
  .pe-tabbar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px 0;
    background: var(--bg-canvas);
    border-bottom: 1px solid var(--border-subtle);
    min-height: 34px;
    flex-shrink: 0;
  }

  .pe-tablist {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
    flex: 1 1 auto;
    min-width: 0;
  }

  .pe-tablist::-webkit-scrollbar {
    display: none;
  }

  .pe-tab-item {
    position: relative;
    flex: 0 1 auto;
    min-width: 112px;
    max-width: 210px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px 6px;
    border-radius: 7px 7px 0 0;
    border: 1px solid transparent;
    border-bottom: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12px;
    cursor: pointer;
    user-select: none;
  }

  .pe-tab-item:hover {
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
  }

  .pe-tab-item.active {
    background: var(--bg-card);
    border-color: var(--border-subtle);
    color: var(--text-primary);
    font-weight: 600;
  }

  .pe-tab-item.active::after {
    content: '';
    position: absolute;
    inset: auto 0 0;
    border-block-end: 2px solid var(--brand-primary, #3b82f6);
  }

  .pe-tab-badge {
    font-size: 9.5px;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-surface-subtle);
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .pe-tab-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
    min-width: 0;
  }

  .pe-tab-dirty {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: #f59e0b;
    flex-shrink: 0;
  }

  .pe-tab-close {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 14px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .pe-tab-close:hover {
    background: rgba(239, 68, 68, 0.16);
    color: #f87171;
  }

  .pe-tab-add {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    margin-bottom: 4px;
  }

  .pe-tab-add:hover {
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
  }

  /* PDF Document Reader */
  .pe-doc-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .pe-doc-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 8px 16px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border-subtle);
  }

  .pe-doc-meta,
  .pe-doc-acts {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }

  .pe-pdf-frame {
    flex: 1;
    width: 100%;
    min-height: 0;
    border: none;
    background: #1e293b;
  }

  .pe-pdf-pager {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .pe-pdf-page-ind {
    font-size: 12px;
    padding: 0 6px;
    color: var(--text-primary);
  }

  .pe-pdf-native-stage {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 20px;
    background: #1e293b;
  }

  .pe-pdf-page-card {
    max-width: 100%;
    background: #ffffff;
    border-radius: 4px;
    box-shadow: 0 18px 42px rgba(2, 6, 23, 0.45);
    overflow: hidden;
  }

  .pe-pdf-page-img {
    display: block;
    width: 100%;
    height: auto;
  }

  .pe-raw-live-img {
    position: absolute;
    inset: 0;
    pointer-events: none;
    object-fit: fill;
  }

  .pe-ico-bar {
    position: absolute;
    top: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 25;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.86);
    border: 1px solid rgba(148, 163, 184, 0.25);
    color: #f8fafc;
    font-size: 12px;
  }

  .print-only {
    display: none;
  }

  @media print {
    @page {
      size: A4 portrait;
      margin: 0;
    }
    .no-print {
      display: none !important;
    }
    .pe-dedicated-a4-print.print-only {
      display: flex !important;
      align-items: center;
      justify-content: center;
      width: 210mm;
      height: 297mm;
      margin: 0 auto;
      padding: 0;
      background: #ffffff !important;
      overflow: hidden;
    }
    .pe-dedicated-a4-print.print-only img {
      width: 100%;
      height: 100%;
      object-fit: contain;
      display: block;
    }
    .pe-dedicated-a4-print.print-only ~ * {
      display: none !important;
    }
    .pe-shell:has(.pe-dedicated-a4-print) .pe-body {
      display: none !important;
    }
    .pe-shell,
    .pe-body,
    .pe-stage {
      background: #ffffff !important;
      width: 100% !important;
      height: auto !important;
      overflow: visible !important;
    }
    .pe-canvas-wrap {
      transform: none !important;
      box-shadow: none !important;
      margin: 0 auto !important;
    }
    .pe-canvas,
    .pe-anim-img {
      max-width: 100% !important;
      height: auto !important;
    }
  }

  .pe-ico-multi-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 9px 10px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .pe-ico-multi-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .pe-ico-multi-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .pe-ico-multi-chk {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-primary);
    cursor: pointer;
  }
</style>
