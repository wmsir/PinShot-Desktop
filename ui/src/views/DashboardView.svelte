<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    createVaultEventPoller,
    docVaultGetClientSession,
    type VaultEventPoller,
  } from '../lib/apiVaultV17';
  import {
    acceptPrivacyConsent,
    activateLicenseKey,
    activateLicenseOnline,
    addItemToSplitDock,
    addManualClipboardSnippet,
    addToStagingShelf,
    assignPinToGroup,
    cancelFfmpegDownload,
    cancelFwptAccountLogin,
    checkForUpdates,
    claimLicenseCodeToAccount,
    clearAllHistory,
    exportHistoryItemsToFolder,
    renameHistoryItem,
    revealHistoryItemInFolder,
    toggleHistoryItemStarred,
    clearAllPinClickThrough,
    clearClipboardEntries,
    clearClipboardQueue,
    clearColorSwatches,
    clearStagingShelf,
    closeAllPins,
    closePinWindow,
    completeOnboarding,
    copyClipboardEntry,
    copyHistoryItem,
    copySupportDiagnostics,
    copyTextToClipboard,
    createInAppOrder,
    createPinGroup,
    deactivateDeviceLicense,
    deleteClipboardEntry,
    deleteColorSwatch,
    deleteHistoryItem,
    deleteHistoryItemsBatch,
    detectSystemFfmpeg,
    dismissRatingPrompt,
    downloadOfficialFfmpeg,
    downloadPpocrEngine,
    enableSystemFfmpeg,
    enqueueClipboardEntries,
    exitApplication,
    exportHistoryToPdf,
    exportOperationGuide,
    frameUrl,
    getActiveQrResult,
    getAppSettings,
    getClipboardQueue,
    getClipboardStatus,
    getColorSwatches,
    getDesktopIconsHidden,
    getDeviceRequestCode,
    getEntitlementStatus,
    getFfmpegDownloadGuide,
    getFfmpegPluginStatus,
    getFwptAccountProfile,
    getHotkeyStatuses,
    getLocalFunnelMetrics,
    getOcrEngineStatus,
    getPlatformPermissions,
    getPrivacyConsent,
    getStorageOverview,
    heartbeatRefreshLease,
    indexHistoryOcrBatch,
    installAppUpdate,
    installFfmpegPlugin,
    installPpocrEngineFromZip,
    isTauriRuntime,
    listAudioInputDevices,
    listClipboardEntries,
    listDisplays,
    listFwptFeedbacks,
    listHistory,
    listPinGroups,
    listPins,
    listStagingShelf,
    loginFwptAccount,
    loginFwptAccountDirect,
    logoutFwptAccount,
    registerFwptAccountDirect,
    mergeCopyClipboardEntries,
    openClipboardPopup,
    openExternalUrl,
    openHistoryItemInPhotoEditor,
    openOrToggleSplitDock,
    openPhotoFolderInViewer,
    openPhotoInEditor,
    openPhotoViewerEmpty,
    openSplitCompare,
    openStorageDirectory,
    openTeleprompterWithText,
    openVideoExportStudio,
    openCameraBubble,
    closeCameraBubble,
    getCameraBubbleConfig,
    pickDirectoryPath,
    pickLocalExecutablePath,
    pickLocalImagePath,
    pickLocalZipPath,
    pinClipboardEntry,
    pinFromClipboard,
    pinHistoryItem,
    pollInAppOrderStatus,
    popPasteStackNext,
    pullClipboardFromCloudNas,
    reAnnotateClipboardEntry,
    reAnnotatePin,
    reEditHistoryItem,
    rebindHotkeys,
    removeClipboardQueueItem,
    removeFromStagingShelf,
    repeatLastCapture,
    requestScreenCapturePermission,
    resetDefaultHotkeys,
    resolveSaveTargetPath,
    runOcrOnFrame,
    saveAppSettings,
    saveImageUploadConfig,
    saveTranslationConfig,
    searchHistory,
    setAutostartEnabled,
    setClipboardPaused,
    setClipboardQueueMode,
    setDesktopIconsHidden,
    setPinClickThrough,
    showCornerToast,
    startCapture,
    startDelayedCapture,
    startFreeTrial,
    startScreenRecording,
    startSopRecording,
    stitchHistoryItems,
    subscribeEvent,
    syncFwptAccountLicense,
    syncStorageToCloudNas,
    testImageUploadConfig,
    testTranslationConfig,
    thumbUrl,
    toggleAllPinsVisibility,
    toggleClipboardEntryPinned,
    togglePinGroupVisibility,
    transformAndCopyClipboardEntry,
    unbindAccountDevice,
    uninstallFfmpegPlugin,
    uninstallPpocrEngine,
    updateClipboardEntryNote,
    updateHotkeyBinding,
    updateStorageLocations,
    uploadHistoryItem,
    withdrawPrivacyConsent,
    type PlatformPermissions,
  } from '../lib/api';
  import {
    computeWcagContrast,
    formatColorValue,
    formatSwatchesAsCss,
    formatSwatchesAsJson,
    generateTintShadeScale,
    nearestTailwindColor,
    parseHexRgb,
  } from '../lib/colorUtils';
  import { formatShortcutForDisplay } from '../lib/hotkeyRecorder';
  import { playShutterClick } from '../lib/shutterSound';
  import { preferredScrollBehavior } from '../lib/uiUtils';
  import {
    canRepeatLastCapture,
    formatLastCaptureBadge,
    formatUpdateSummary,
    isEditableEventTarget,
  } from '../lib/studioHelpers';
  import { applyThemePreference } from '../lib/theme';
  import { mergeSettingsPreservingRefs } from '../lib/settingsMerge';
  import {
    APP_DISPLAY_NAME,
    APP_VERSION,
    DEFAULT_PIN_GROUP_ID,
    LANDING_PAGE_URL,
    PRIVACY_POLICY_VERSION,
    SUPPORT_EMAIL,
    TRIAL_DURATION_DAYS,
    createDefaultAppSettings,
    createDefaultEntitlementStatus,
    createDefaultFfmpegDownloadGuide,
    createDefaultFwptAccountProfile,
    createDefaultOcrEngineStatus,
    createDefaultStorageOverviewStatus,
    formatTrialRemainingText,
    previewFilenameTemplate,
    type AccountEntitlementsSnapshot,
    type AppSettings,
    type AudioInputDeviceInfo,
    type CaptureHistoryItem,
    type CaptureHistoryKind,
    type ClipboardEntry,
    type ClipboardMonitorStatus,
    type ClipboardTextTransform,
    type ColorCopyFormat,
    type ColorSwatchItem,
    type DisplayTargetInfo,
    type EntitlementStatus,
    type FfmpegDownloadGuide,
    type FfmpegDownloadProgress,
    type FfmpegPluginStatus,
    type FwptAccountProfile,
    type HistorySearchHit,
    type HotkeyAction,
    type HotkeyBinding,
    type HotkeyRegistrationReport,
    type ImageUploadConfig,
    type LocalFunnelMetrics,
    type MultiStitchDirection,
    type OcrEngineDownloadProgress,
    type OcrEngineStatus,
    type OperationGuideRequest,
    type PdfPageSizeMode,
    type PinGroupInfo,
    type PinWindowMeta,
    type PrivacyConsentState,
    type QrScanResultData,
    type RecordingConfig,
    type RecordingTargetKind,
    type SopRecorderState,
    type StagingShelfItem,
    type StorageLocationsConfig,
    type StorageOverviewStatus,
    type TranslationConfig,
    type UpdateCheckResult,
  } from '../lib/types';

  import Icon, { type IconName } from '../components/Icon.svelte';
  import AccountLoginModal from '../components/AccountLoginModal.svelte';
  import FeedbackModal from '../components/FeedbackModal.svelte';
  import LegalDocModal from '../components/LegalDocModal.svelte';
  import OnboardingModal from '../components/OnboardingModal.svelte';
  import PrivacyConsentModal from '../components/PrivacyConsentModal.svelte';
  import ShortcutSheetModal from '../components/ShortcutSheetModal.svelte';
  import type HistoryTabComponent from '../components/HistoryTab.svelte';
  import type MediaHubTabComponent from '../components/MediaHubTab.svelte';
  import type DocStudioTabComponent from '../components/DocStudioTab.svelte';
  import type ClipboardTabComponent from '../components/ClipboardTab.svelte';
  import type PinManagerTabComponent from '../components/PinManagerTab.svelte';
  import type SettingsTabComponent from '../components/SettingsTab.svelte';
  import type ProMembershipTabComponent from '../components/ProMembershipTab.svelte';
  import type StudioRecorderModalComponent from '../components/StudioRecorderModal.svelte';
  import type { LegalDocTab } from '../lib/legalDocs';

  interface Props {
    onInitialReady?: () => void;
  }

  let { onInitialReady }: Props = $props();

  let LoadedHistoryTab = $state<typeof HistoryTabComponent | null>(null);
  let LoadedMediaHubTab = $state<typeof MediaHubTabComponent | null>(null);
  let LoadedDocStudioTab = $state<typeof DocStudioTabComponent | null>(null);
  let LoadedClipboardTab = $state<typeof ClipboardTabComponent | null>(null);
  let LoadedPinManagerTab = $state<typeof PinManagerTabComponent | null>(null);
  let LoadedSettingsTab = $state<typeof SettingsTabComponent | null>(null);
  let LoadedProMembershipTab = $state<typeof ProMembershipTabComponent | null>(null);
  let LoadedStudioRecorderModal = $state<typeof StudioRecorderModalComponent | null>(null);
  let tabChunkErrors = $state<Partial<Record<NavTab | 'studioRecorder', string>>>({});
  let showQuickLoginModal = $state(false);
  let openingPhotoViewer = $state(false);
  let exitingApp = $state(false);

  type NavTab = 'launchpad' | 'docs' | 'media' | 'pins' | 'clipboard' | 'history' | 'settings' | 'pro';

  let activeTab = $state<NavTab>('launchpad');
  let contentEl = $state<HTMLElement | null>(null);
  let mediaPipActive = $state(false);
  let focusLicenseSignal = $state(0);
  let settings = $state<AppSettings>(createDefaultAppSettings());
  let entitlement = $state<EntitlementStatus>(createDefaultEntitlementStatus());
  let consent = $state<PrivacyConsentState>({ accepted: true, version: PRIVACY_POLICY_VERSION, acceptedAt: 0 });
  let consentLoaded = $state(false);
  let displays = $state<DisplayTargetInfo[]>([]);
  let pins = $state<PinWindowMeta[]>([]);
  let pinGroups = $state<PinGroupInfo[]>([
    { id: DEFAULT_PIN_GROUP_ID, name: '默认分组', visible: true, createdAt: 0 },
  ]);
  let history = $state<CaptureHistoryItem[]>([]);
  let clipboardEntries = $state<ClipboardEntry[]>([]);
  let clipboardQueue = $state<ClipboardEntry[]>([]);
  let stagingShelf = $state<StagingShelfItem[]>([]);
  let showStagingShelf = $state(false);
  let desktopIconsHidden = $state(false);
  let togglingDesktopIcons = $state(false);
  let showStudioRecorder = $state(false);
  let studioRecorderInitialTarget = $state<RecordingTargetKind>('display');
  let shelfUploading = $state(false);
  let clipboardStatus = $state<ClipboardMonitorStatus>({
    enabled: true,
    paused: false,
    totalItems: 0,
    pinnedItems: 0,
    maxItems: 200,
    queueMode: false,
    queueLength: 0,
    autoBurnSeconds: 300,
  });
  let swatches = $state<ColorSwatchItem[]>([]);
  let qrResult = $state<QrScanResultData | null>(null);
  let ffmpegStatus = $state<FfmpegPluginStatus>({
    installed: false,
    binaryPath: '',
    version: '',
    sha256: '',
    verified: false,
    capabilities: [],
    detectedSystemCandidates: [],
    sourceKind: 'none',
    meetsMinVersion: true,
    minVersionRequired: '5.0',
  });
  let ffmpegGuide = $state<FfmpegDownloadGuide>(createDefaultFfmpegDownloadGuide());
  let downloadingFfmpeg = $state(false);
  let ffmpegDownloadProgress = $state<FfmpegDownloadProgress | null>(null);
  let ocrEngineStatus = $state<OcrEngineStatus>(createDefaultOcrEngineStatus());
  let downloadingPpocr = $state(false);
  let ocrDownloadProgress = $state<OcrEngineDownloadProgress | null>(null);
  let permissions = $state<PlatformPermissions>({
    screenCaptureGranted: true,
    accessibilityGranted: true,
    nativeOcrAvailable: true,
    platformName: 'Desktop',
  });
  let funnelMetrics = $state<LocalFunnelMetrics>({
    paywallViews: 0,
    trialStarts: 0,
    trialConversions: 0,
    purchaseAttempts: 0,
    purchaseSuccesses: 0,
    featureGateHits: {},
    updatedAt: 0,
  });

  let swatchFormat = $state<ColorCopyFormat>('hex');
  let selectedSwatchId = $state<string | null>(null);
  let dropActive = $state(false);
  let showShortcutSheet = $state(false);
  let showFeedbackModal = $state(false);
  let feedbackUnreadCount = $state(0);
  let showOnboarding = $state(false);
  let activeLegalDoc = $state<LegalDocTab | null>(null);
  let stitching = $state(false);
  let exportingPdf = $state(false);
  let indexingOcr = $state(false);
  let exportingGuide = $state(false);
  let uploadingHistoryId = $state<string | null>(null);
  let savingUploadConfig = $state(false);
  let testingUploadConfig = $state(false);
  let storageOverview = $state<StorageOverviewStatus>(createDefaultStorageOverviewStatus());
  let savingStorageLocations = $state(false);
  let syncingCloudNas = $state(false);
  let pullingCloudClipboard = $state(false);
  let savingTranslationConfig = $state(false);
  let testingTranslationConfig = $state(false);
  let pendingSopGuide = $state<{ title: string; historyIds: string[]; nonce: number } | null>(null);
  let installingFfmpeg = $state(false);
  let detectingFfmpeg = $state(false);
  let hotkeyReports = $state<HotkeyRegistrationReport[]>([]);
  let audioInputDevices = $state<AudioInputDeviceInfo[]>([]);
  let refreshingAudioDevices = $state(false);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateResult = $state<UpdateCheckResult | null>(null);
  let startupUpdateNotice = $state<UpdateCheckResult | null>(null);
  let startupUpdateTimer: ReturnType<typeof setTimeout> | null = null;
  let startupUpdateRetryTimer: ReturnType<typeof setTimeout> | null = null;
  let startupUpdateScheduled = false;
  let activatingLicense = $state(false);
  let accountProfile = $state<FwptAccountProfile>(createDefaultFwptAccountProfile());
  let accountSnapshot = $state<AccountEntitlementsSnapshot | null>(null);
  let loginModalSignal = $state(0);
  let syncingAccount = $state(false);
  let loggingInAccount = $state(false);
  let refreshingLease = $state(false);
  let toastMessage = $state('');
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let clearSwatchesArmed = $state(false);
  let clearSwatchesTimer: ReturnType<typeof setTimeout> | null = null;
  let clearShelfArmed = $state(false);
  let clearShelfTimer: ReturnType<typeof setTimeout> | null = null;

  function disarmClearSwatches(): void {
    clearSwatchesArmed = false;
    if (clearSwatchesTimer) {
      clearTimeout(clearSwatchesTimer);
      clearSwatchesTimer = null;
    }
  }

  function armClearSwatches(): void {
    clearSwatchesArmed = true;
    if (clearSwatchesTimer) clearTimeout(clearSwatchesTimer);
    clearSwatchesTimer = setTimeout(() => {
      clearSwatchesArmed = false;
      clearSwatchesTimer = null;
    }, 4000);
  }

  function disarmClearShelf(): void {
    clearShelfArmed = false;
    if (clearShelfTimer) {
      clearTimeout(clearShelfTimer);
      clearShelfTimer = null;
    }
  }

  function armClearShelf(): void {
    clearShelfArmed = true;
    if (clearShelfTimer) clearTimeout(clearShelfTimer);
    clearShelfTimer = setTimeout(() => {
      clearShelfArmed = false;
      clearShelfTimer = null;
    }, 4000);
  }

  const hasSavedRegion = $derived(canRepeatLastCapture(settings.lastCaptureRegion));
  const lastRegionBadge = $derived(formatLastCaptureBadge(settings.lastCaptureRegion));
  const trialEligible = $derived(
    !entitlement.isPro && !entitlement.trial.used && !entitlement.trial.clockTampered
  );
  const trialRemainingText = $derived(
    formatTrialRemainingText(entitlement.trial?.remainingMs ?? 0)
  );
  const selectedSwatch = $derived(
    swatches.find((s) => s.id === selectedSwatchId) ?? swatches[0] ?? null
  );
  const selectedSwatchInsights = $derived.by(() => {
    if (!selectedSwatch) return null;
    const [r, g, b] = parseHexRgb(selectedSwatch.hex);
    return {
      wcag: computeWcagContrast(r, g, b),
      scale: generateTintShadeScale(r, g, b),
      tailwind: nearestTailwindColor(r, g, b).token,
    };
  });
  const SWATCH_FORMAT_OPTS: Array<{ id: ColorCopyFormat; label: string }> = [
    { id: 'hex', label: 'HEX' },
    { id: 'hex_no_hash', label: '无#' },
    { id: 'rgb', label: 'RGB' },
    { id: 'hsl', label: 'HSL' },
    { id: 'tailwind', label: 'TW' },
  ];

  const showRatingBanner = $derived(
    settings.completedCaptureCount >= 5 && !settings.ratingPromptDismissed
  );

  function notify(msg: string): void {
    toastMessage = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastMessage = '';
    }, 3200);
  }

  function errText(err: unknown): string {
    return typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
  }

  let historyLoaded = false;
  let clipboardListLoaded = false;
  let settingsDetailsLoaded = false;
  let proMetricsLoaded = false;
  let audioDevicesLoaded = false;

  const dirtyFlags = {
    pins: false,
    pinGroups: false,
    history: false,
    swatches: false,
    clipboard: false,
    stagingShelf: false,
  };

  async function ensureHistoryLoaded(force = false): Promise<void> {
    if (historyLoaded && !force) return;
    historyLoaded = true;
    try {
      history = await listHistory();
    } catch {
      // Non-fatal
    }
  }

  async function ensureClipboardLoaded(force = false): Promise<void> {
    if (clipboardListLoaded && !force) return;
    clipboardListLoaded = true;
    const [entries, st, q] = await Promise.all([
      listClipboardEntries().catch(() => clipboardEntries),
      getClipboardStatus().catch(() => clipboardStatus),
      getClipboardQueue().catch(() => clipboardQueue),
    ]);
    clipboardEntries = entries;
    clipboardStatus = st;
    clipboardQueue = q;
  }

  async function ensureAudioDevicesLoaded(force = false): Promise<void> {
    if (audioDevicesLoaded && !force) return;
    audioDevicesLoaded = true;
    audioInputDevices = await listAudioInputDevices().catch(() => [] as AudioInputDeviceInfo[]);
  }

  async function ensureSettingsDetailsLoaded(force = false): Promise<void> {
    if (settingsDetailsLoaded && !force) return;
    settingsDetailsLoaded = true;
    const [ff, ffGuide, ocrStatus, storageOv, audioDevs] = await Promise.all([
      getFfmpegPluginStatus().catch(() => ffmpegStatus),
      getFfmpegDownloadGuide().catch(() => ffmpegGuide),
      getOcrEngineStatus().catch(() => createDefaultOcrEngineStatus()),
      getStorageOverview().catch(() => createDefaultStorageOverviewStatus()),
      listAudioInputDevices().catch(() => [] as AudioInputDeviceInfo[]),
    ]);
    ffmpegStatus = ff;
    ffmpegGuide = ffGuide;
    ocrEngineStatus = ocrStatus;
    storageOverview = storageOv;
    audioInputDevices = audioDevs;
    audioDevicesLoaded = true;
  }

  async function ensureProMetricsLoaded(force = false): Promise<void> {
    if (proMetricsLoaded && !force) return;
    proMetricsLoaded = true;
    funnelMetrics = await getLocalFunnelMetrics().catch(() => funnelMetrics);
  }

  async function flushDirtyWhenVisible(): Promise<void> {
    if (typeof document !== 'undefined' && document.hidden) return;
    const tasks: Array<Promise<unknown>> = [];
    if (dirtyFlags.pins) {
      dirtyFlags.pins = false;
      tasks.push(listPins().then((v) => (pins = v)).catch(() => {}));
    }
    if (dirtyFlags.pinGroups) {
      dirtyFlags.pinGroups = false;
      tasks.push(listPinGroups().then((v) => (pinGroups = v)).catch(() => {}));
    }
    if (dirtyFlags.history && (activeTab === 'history' || historyLoaded)) {
      dirtyFlags.history = false;
      tasks.push(
        Promise.all([listHistory(), getAppSettings()])
          .then(([h, fresh]) => {
            history = h;
            settings = mergeSettingsPreservingRefs(settings, fresh);
          })
          .catch(() => {})
      );
    }
    if (dirtyFlags.swatches) {
      dirtyFlags.swatches = false;
      tasks.push(getColorSwatches().then((v) => (swatches = v)).catch(() => {}));
    }
    if (dirtyFlags.clipboard) {
      dirtyFlags.clipboard = false;
      if (activeTab === 'clipboard' || clipboardListLoaded) {
        tasks.push(ensureClipboardLoaded(true));
      } else {
        tasks.push(getClipboardStatus().then((st) => (clipboardStatus = st)).catch(() => {}));
      }
    }
    if (dirtyFlags.stagingShelf) {
      dirtyFlags.stagingShelf = false;
      tasks.push(listStagingShelf().then((v) => (stagingShelf = v)).catch(() => {}));
    }
    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  function clearChunkError(key: NavTab | 'studioRecorder'): void {
    if (tabChunkErrors[key]) {
      const next = { ...tabChunkErrors };
      delete next[key];
      tabChunkErrors = next;
    }
  }

  function recordChunkError(key: NavTab | 'studioRecorder', label: string, err: unknown): void {
    const msg = `${label}模块加载失败：${errText(err)}`;
    tabChunkErrors = { ...tabChunkErrors, [key]: msg };
    notify(msg);
  }

  function loadHeavyTabChunk(tab: NavTab): void {
    clearChunkError(tab);
    if (tab === 'docs' && !LoadedDocStudioTab) {
      void import('../components/DocStudioTab.svelte')
        .then((m) => (LoadedDocStudioTab = m.default))
        .catch((err) => recordChunkError('docs', '文档扫描', err));
    } else if (tab === 'media' && !LoadedMediaHubTab) {
      void import('../components/MediaHubTab.svelte')
        .then((m) => (LoadedMediaHubTab = m.default))
        .catch((err) => recordChunkError('media', '全能影音', err));
    } else if (tab === 'pins' && !LoadedPinManagerTab) {
      void import('../components/PinManagerTab.svelte')
        .then((m) => (LoadedPinManagerTab = m.default))
        .catch((err) => recordChunkError('pins', '贴图管理', err));
    } else if (tab === 'clipboard' && !LoadedClipboardTab) {
      void import('../components/ClipboardTab.svelte')
        .then((m) => (LoadedClipboardTab = m.default))
        .catch((err) => recordChunkError('clipboard', '剪贴板管理', err));
    } else if (tab === 'history' && !LoadedHistoryTab) {
      void import('../components/HistoryTab.svelte')
        .then((m) => (LoadedHistoryTab = m.default))
        .catch((err) => recordChunkError('history', '历史记录', err));
    } else if (tab === 'settings' && !LoadedSettingsTab) {
      void import('../components/SettingsTab.svelte')
        .then((m) => (LoadedSettingsTab = m.default))
        .catch((err) => recordChunkError('settings', '设置中心', err));
    } else if (tab === 'pro' && !LoadedProMembershipTab) {
      void import('../components/ProMembershipTab.svelte')
        .then((m) => (LoadedProMembershipTab = m.default))
        .catch((err) => recordChunkError('pro', '专业版 Pro', err));
    }
  }

  function ensureStudioRecorderChunkLoaded(): void {
    if (LoadedStudioRecorderModal) return;
    clearChunkError('studioRecorder');
    void import('../components/StudioRecorderModal.svelte')
      .then((m) => (LoadedStudioRecorderModal = m.default))
      .catch((err) => {
        recordChunkError('studioRecorder', '演播室录屏', err);
        showStudioRecorder = false;
      });
  }

  // Lazy-load heavy tab chunks and their Tier-2 IPC payloads strictly on demand with error recovery.
  $effect(() => {
    const tab = activeTab;
    loadHeavyTabChunk(tab);
    if (tab === 'clipboard') {
      void ensureClipboardLoaded(dirtyFlags.clipboard);
      dirtyFlags.clipboard = false;
    } else if (tab === 'history') {
      void ensureHistoryLoaded(dirtyFlags.history);
      dirtyFlags.history = false;
    } else if (tab === 'settings') {
      void ensureSettingsDetailsLoaded();
    } else if (tab === 'pro') {
      void ensureProMetricsLoaded();
    }
  });

  // Heavy recorder modal chunk loads on demand with error recovery; core modals are statically bundled.
  $effect(() => {
    if (showStudioRecorder) {
      ensureStudioRecorderChunkLoaded();
      void ensureAudioDevicesLoaded();
    }
  });

  /** Phase-0 ultra-fast RAM-only hydration (<5ms): theme + consent only so sidebar & tabs paint immediately. */
  async function refreshFirstPaintCritical(): Promise<void> {
    const [st, pc] = await Promise.all([getAppSettings(), getPrivacyConsent()]);
    settings = st;
    swatchFormat = st.eyedropperDefaultFormat ?? 'hex';
    applyThemePreference(st.themeMode);
    consent = pc;
    consentLoaded = true;
    showOnboarding = pc.accepted && !st.onboardingCompleted;
  }

  /** Tier-1 secondary hydration (OS displays, keyring entitlement/account, pins, hotkeys) run right after first paint. */
  async function refreshSecondaryCore(): Promise<void> {
    const [
      ent,
      disp,
      pinList,
      grpList,
      sw,
      qr,
      hkReports,
      acctProf,
      cbStatus,
      shelfItems,
      iconsHidden,
    ] = await Promise.all([
      getEntitlementStatus(),
      listDisplays(),
      listPins(),
      listPinGroups(),
      getColorSwatches(),
      getActiveQrResult(),
      getHotkeyStatuses(),
      getFwptAccountProfile().catch(() => createDefaultFwptAccountProfile()),
      getClipboardStatus().catch(
        () =>
          ({
            enabled: true,
            paused: false,
            totalItems: 0,
            pinnedItems: 0,
            maxItems: 200,
            queueMode: false,
            queueLength: 0,
            autoBurnSeconds: 300,
          }) as ClipboardMonitorStatus
      ),
      listStagingShelf().catch(() => [] as StagingShelfItem[]),
      getDesktopIconsHidden().catch(() => false),
    ]);

    entitlement = ent;
    displays = disp;
    pins = pinList;
    pinGroups = grpList;
    swatches = sw;
    qrResult = qr;
    hotkeyReports = hkReports;
    accountProfile = acctProf;
    clipboardStatus = cbStatus;
    stagingShelf = shelfItems;
    desktopIconsHidden = iconsHidden;
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const register = (fn: () => void): void => {
      if (disposed) {
        fn();
      } else {
        unlisteners.push(fn);
      }
    };

    const handleVisibilityChange = () => {
      if (!disposed && !document.hidden) {
        void flushDirtyWhenVisible();
      }
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', handleVisibilityChange);
      register(() => document.removeEventListener('visibilitychange', handleVisibilityChange));
    }

    void (async () => {
      try {
        await refreshFirstPaintCritical();
      } catch (err) {
        consentLoaded = true;
        if (!disposed) notify(`初始化状态失败：${errText(err)}`);
      }
      if (disposed) return;

      // Flush Svelte DOM updates (sidebar, tabs, launchpad, theme) BEFORE signaling native uncloak.
      await tick();
      if (disposed) return;
      onInitialReady?.();

      // Hydrate displays, keyring entitlement/account, badges & permissions right after first paint.
      void refreshSecondaryCore()
        .then(() => {
          if (disposed) return;
          if (accountProfile.loggedIn || entitlement.accountLoggedIn) {
            void syncFwptAccountLicense()
              .then((snap) => {
                if (disposed) return;
                accountSnapshot = snap;
                accountProfile = snap.profile;
                entitlement = snap.entitlement;
              })
              .catch(() => {
                // Offline startup falls back cleanly to local 30-day signed protection
              });
          }
        })
        .catch(() => {});

      void Promise.all([
        getPlatformPermissions()
          .then((p) => {
            if (!disposed) permissions = p;
          })
          .catch(() => {}),
        ensureHistoryLoaded(),
      ]);

      if (consent.accepted && settings.autoCheckUpdates !== false) {
        scheduleStartupUpdateCheck(() => disposed);
      }

      const subs = await Promise.all([
        subscribeEvent('pins-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.pins = true;
            return;
          }
          pins = await listPins();
        }),
        subscribeEvent('pin-groups-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.pinGroups = true;
            return;
          }
          pinGroups = await listPinGroups();
        }),
        subscribeEvent('history-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.history = true;
            return;
          }
          history = await listHistory();
          historyLoaded = true;
          if (disposed) return;
          // Keep unchanged sub-objects so open settings drafts are not wiped after each capture.
          const fresh = await getAppSettings();
          if (!disposed) settings = mergeSettingsPreservingRefs(settings, fresh);
        }),
        subscribeEvent('swatches-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.swatches = true;
            return;
          }
          swatches = await getColorSwatches();
        }),
        subscribeEvent('qr-result-updated', async () => {
          if (!disposed) qrResult = await getActiveQrResult();
        }),
        subscribeEvent('entitlement-updated', async () => {
          if (disposed) return;
          entitlement = await getEntitlementStatus();
          if (!disposed) {
            if (activeTab === 'pro' || proMetricsLoaded) {
              funnelMetrics = await getLocalFunnelMetrics();
            }
            accountProfile = await getFwptAccountProfile().catch(() => createDefaultFwptAccountProfile());
          }
        }),
        subscribeEvent<AppSettings | boolean>('settings-updated', async (payload) => {
          if (disposed) return;
          if (payload && typeof payload === 'object' && 'themeMode' in payload) {
            settings = mergeSettingsPreservingRefs(settings, payload);
            applyThemePreference(settings.themeMode);
            return;
          }
          const nextSettings = await getAppSettings();
          if (disposed) return;
          settings = mergeSettingsPreservingRefs(settings, nextSettings);
          applyThemePreference(settings.themeMode);
        }),
        subscribeEvent('ffmpeg-status-updated', async () => {
          if (!disposed && settingsDetailsLoaded) {
            ffmpegStatus = await getFfmpegPluginStatus().catch(() => ffmpegStatus);
          }
        }),
        subscribeEvent<FfmpegDownloadProgress>('ffmpeg-download-progress', (payload) => {
          if (!disposed && payload) {
            ffmpegDownloadProgress = payload;
          }
        }),
        subscribeEvent('hotkeys-updated', async () => {
          if (!disposed) hotkeyReports = await getHotkeyStatuses();
        }),
        subscribeEvent('privacy-consent-updated', async () => {
          if (!disposed) consent = await getPrivacyConsent();
        }),
        subscribeEvent('clipboard-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.clipboard = true;
            return;
          }
          if (activeTab === 'clipboard' || clipboardListLoaded) {
            const [entries, st, q] = await Promise.all([
              listClipboardEntries().catch(() => clipboardEntries),
              getClipboardStatus().catch(() => clipboardStatus),
              getClipboardQueue().catch(() => clipboardQueue),
            ]);
            if (!disposed) {
              clipboardEntries = entries;
              clipboardStatus = st;
              clipboardQueue = q;
              clipboardListLoaded = true;
            }
          } else {
            const st = await getClipboardStatus().catch(() => clipboardStatus);
            if (!disposed) clipboardStatus = st;
          }
        }),
        subscribeEvent('staging-shelf-updated', async () => {
          if (disposed) return;
          if (document.hidden) {
            dirtyFlags.stagingShelf = true;
            return;
          }
          stagingShelf = await listStagingShelf().catch(() => stagingShelf);
        }),
        subscribeEvent<OcrEngineStatus>('ocr-engine-updated', (st) => {
          if (!disposed && st) {
            ocrEngineStatus = st;
          }
        }),
        subscribeEvent<OcrEngineDownloadProgress>('ocr-engine-progress', (prog) => {
          if (!disposed && prog) {
            ocrDownloadProgress = prog;
          }
        }),
        subscribeEvent<{ targetKind?: RecordingTargetKind }>('open-studio-recorder', (payload) => {
          if (disposed) return;
          const tk = payload?.targetKind;
          studioRecorderInitialTarget =
            tk === 'window' || tk === 'region' || tk === 'display' ? tk : 'display';
          showStudioRecorder = true;
        }),
        subscribeEvent<boolean>('desktop-icons-updated', (hidden) => {
          if (!disposed && typeof hidden === 'boolean') {
            desktopIconsHidden = hidden;
          }
        }),
        subscribeEvent<SopRecorderState>('sop-recording-finished', async (sopRes) => {
          if (disposed || !sopRes) return;
          history = await listHistory();
          historyLoaded = true;
          if (disposed) return;
          if (sopRes.capturedHistoryIds && sopRes.capturedHistoryIds.length > 0) {
            activeTab = 'history';
            pendingSopGuide = {
              title: sopRes.title || '操作步骤手册',
              historyIds: sopRes.capturedHistoryIds,
              nonce: Date.now(),
            };
            notify(`已捕获 ${sopRes.capturedHistoryIds.length} 个点击步骤，请确认后一键导出 SOP 手册`);
          } else {
            notify('本次 SOP 录制未捕获到步骤截图');
          }
        }),
      ]);
      for (const fn of subs) register(fn);

      // Native Tauri v2 OS file drag-and-drop listener + reuse already-loaded accountProfile.
      let vaultPoller: VaultEventPoller | null = null;
      register(() => {
        if (vaultPoller) {
          vaultPoller.stop();
          vaultPoller = null;
        }
      });
      if (!disposed && isTauriRuntime()) {
        if (accountProfile.loggedIn) {
          void listFwptFeedbacks()
            .then((res) => {
              if (!disposed && res) feedbackUnreadCount = res.unread_count || 0;
            })
            .catch(() => {});
          void docVaultGetClientSession()
            .then((sess) => {
              if (disposed || !sess.loggedIn || !sess.accessToken) return;
              vaultPoller = createVaultEventPoller(
                { serverUrl: sess.serverUrl, accessToken: sess.accessToken },
                {
                  intervalMs: 25_000,
                  onEvents: (events) => {
                    if (disposed) return;
                    const incoming = events.filter(
                      (ev) =>
                        ev.type === 'upload' &&
                        ev.fileName &&
                        ev.sourceDevice &&
                        ev.sourceDevice !== 'PinShot Desktop'
                    );
                    if (incoming.length > 0) {
                      const latest = incoming[incoming.length - 1];
                      const msg = `收到新同步文档《${latest.fileName}》，前往「文档工作台 → 证件与网盘」即可查看`;
                      notify(msg);
                      void showCornerToast({
                        title: '跨端新文档已同步',
                        subtitle: msg,
                        kind: 'info',
                      }).catch(() => {});
                    }
                  },
                }
              );
              vaultPoller.start();
            })
            .catch(() => {});
        }
        try {
          const unDrop = await getCurrentWindow().onDragDropEvent((event) => {
            if (disposed) return;
            // Let MediaHubTab own drag-and-drop (video/audio/subtitles/wallpaper/fonts) while active
            if (activeTab === 'media') {
              dropActive = false;
              return;
            }
            if (event.payload.type === 'enter' || event.payload.type === 'over') {
              dropActive = true;
            } else if (event.payload.type === 'leave') {
              dropActive = false;
            } else if (event.payload.type === 'drop') {
              dropActive = false;
              const paths = event.payload.paths;
              if (paths && paths.length > 0) {
                void handleOpenDroppedImage(paths[0]);
              }
            }
          });
          register(unDrop);
        } catch {
          // Non-fatal in headless env
        }
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
      if (toastTimer) clearTimeout(toastTimer);
      if (clearSwatchesTimer) clearTimeout(clearSwatchesTimer);
      if (clearShelfTimer) clearTimeout(clearShelfTimer);
      if (startupUpdateTimer) clearTimeout(startupUpdateTimer);
      if (startupUpdateRetryTimer) clearTimeout(startupUpdateRetryTimer);
    };
  });

  function handleWindowKeyDown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && showStagingShelf && !isEditableEventTarget(e.target)) {
      if (
        !showStudioRecorder &&
        !showShortcutSheet &&
        !showFeedbackModal &&
        !activeLegalDoc &&
        consent.accepted
      ) {
        e.preventDefault();
        showStagingShelf = false;
      }
    }
  }

  function selectedDisplayArg(): number | undefined {
    return settings.selectedDisplayId >= 0 ? settings.selectedDisplayId : undefined;
  }

  async function runQuickAction(actionId: string): Promise<void> {
    try {
      const disp = selectedDisplayArg();
      if (actionId === 'capture') {
        await startCapture('standard', disp);
      } else if (actionId === 'capture_window') {
        await startCapture('window_pick', disp);
      } else if (actionId === 'ocr_silent') {
        await startCapture('ocr_silent', disp);
      } else if (actionId === 'doc_studio') {
        switchTab('docs');
      } else if (actionId === 'delay_capture') {
        await startDelayedCapture(settings.defaultDelaySeconds, 'standard', disp);
      } else if (actionId === 'toggle_desktop_icons') {
        await handleToggleDesktopIcons();
      } else if (actionId === 'clipboard_popup') {
        await openClipboardPopup();
      } else if (actionId === 'teleprompter') {
        await openTeleprompterWithText(null);
      } else if (actionId === 'paste_stack_next') {
        const popped = await popPasteStackNext();
        clipboardQueue = await getClipboardQueue();
        clipboardStatus = await getClipboardStatus();
        notify(
          popped
            ? `已将队列下一条写入剪贴板（剩余 ${clipboardQueue.length} 条）`
            : '粘贴队列为空，请先在剪贴板管理加入条目'
        );
      } else if (actionId === 'repeat_last') {
        if (!hasSavedRegion) {
          notify('尚未记录上次截图选区，请先完成一次区域截图');
          return;
        }
        const res = await repeatLastCapture(true);
        if (res.success) {
          playShutterClick(settings.playShutterSound);
        }
        notify(res.message || '已完成重复选区截图并复制到剪贴板');
        history = await listHistory();
      } else if (actionId === 'open_image') {
        await handlePickLocalImage();
      } else if (actionId === 'pin_clipboard') {
        await pinFromClipboard();
        pins = await listPins();
        notify('已将剪贴板内容置顶贴图');
      } else if (actionId === 'scroll') {
        await startCapture('scroll', disp);
      } else if (actionId === 'studio_recorder') {
        studioRecorderInitialTarget = 'display';
        showStudioRecorder = true;
      } else if (actionId === 'camera_bubble') {
        const curCam = await getCameraBubbleConfig();
        if (curCam.enabled) {
          await closeCameraBubble();
          notify('已关闭悬浮摄像头画中画');
        } else {
          await openCameraBubble();
          notify('已开启悬浮摄像头画中画（悬停可切换形状、尺寸与停靠角）');
        }
      } else if (actionId === 'record_full' || actionId === 'record') {
        studioRecorderInitialTarget = 'display';
        showStudioRecorder = true;
      } else if (actionId === 'record_region') {
        await startCapture('record_region', disp);
      } else if (actionId === 'gif') {
        await startCapture('gif_region', disp);
      } else if (actionId === 'ocr') {
        await startCapture('ocr', disp);
      } else if (actionId === 'eyedropper') {
        await startCapture('eyedropper', disp);
      } else if (actionId === 'qr') {
        await startCapture('qr_scan', disp);
      } else if (actionId === 'sop_record') {
        await handleStartSopRecording();
      } else if (actionId === 'split_dock') {
        await openOrToggleSplitDock({ displayId: disp });
      } else if (actionId === 'split_compare') {
        await openSplitCompare({ mode: 'curtain' });
      }
    } catch (err) {
      notify(errText(err));
    }
  }

  async function handleToggleDesktopIcons(): Promise<void> {
    if (togglingDesktopIcons) return;
    togglingDesktopIcons = true;
    try {
      const next = await setDesktopIconsHidden(!desktopIconsHidden);
      desktopIconsHidden = next;
      notify(
        next
          ? '已隐藏桌面图标，截屏与录屏更清爽（退出软件时会自动恢复）'
          : '已恢复显示桌面图标'
      );
    } catch (err) {
      notify(`切换桌面图标显示失败：${errText(err)}`);
    } finally {
      togglingDesktopIcons = false;
    }
  }

  async function handleExitApplication(): Promise<void> {
    if (exitingApp) return;
    exitingApp = true;
    try {
      await exitApplication();
    } catch (err) {
      exitingApp = false;
      notify(`退出软件失败：${errText(err)}`);
    }
  }

  async function handlePickLocalImage(): Promise<void> {
    try {
      const path = await pickLocalImagePath('选择要打开查看或精修的照片');
      if (!path) return;
      await openPhotoInEditor(path);
    } catch (err) {
      notify(`打开照片失败：${errText(err)}`);
    }
  }

  async function handlePickLocalPhotoFolder(): Promise<void> {
    try {
      const dir = await pickDirectoryPath('选择要浏览的相册文件夹');
      if (!dir) return;
      await openPhotoFolderInViewer(dir);
    } catch (err) {
      notify(`打开相册文件夹失败：${errText(err)}`);
    }
  }

  async function handleOpenPhotoViewerWindow(): Promise<void> {
    if (openingPhotoViewer) return;
    openingPhotoViewer = true;
    try {
      await openPhotoViewerEmpty();
    } catch (err) {
      notify(`打开极速看图窗口失败：${errText(err)}`);
    } finally {
      openingPhotoViewer = false;
    }
  }

  async function handleOpenDroppedImage(filePath: string): Promise<void> {
    try {
      await openPhotoInEditor(filePath);
    } catch (err) {
      notify(`载入拖入照片失败：${errText(err)}`);
    }
  }

  async function handleSelectDisplay(displayId: number): Promise<void> {
    try {
      const next = { ...settings, selectedDisplayId: displayId };
      settings = await saveAppSettings(next);
      notify(displayId < 0 ? '已切换为自动（跟随鼠标所在显示器）' : `已锁定目标屏幕 #${displayId}`);
    } catch (err) {
      notify(errText(err));
    }
  }

  async function handleRefreshDisplays(): Promise<void> {
    try {
      displays = await listDisplays();
      notify(`已检测到 ${displays.length} 台显示器`);
    } catch (err) {
      notify(`刷新显示器失败：${errText(err)}`);
    }
  }

  // Settings saves are serialized and coalesced: the UI updates at once (so a second quick change
  // builds on the first instead of reverting it), only the newest pending snapshot is sent after
  // the in-flight save returns, and a stale response never overwrites a newer local change.
  let settingsSaveRunning = false;
  let queuedSettingsSave: AppSettings | null = null;
  let lastSavedSettings: AppSettings | null = null;

  async function handleUpdateSettings(next: AppSettings): Promise<void> {
    if (!lastSavedSettings) lastSavedSettings = settings;
    settings = next;
    queuedSettingsSave = next;
    if (settingsSaveRunning) return;
    settingsSaveRunning = true;
    try {
      while (queuedSettingsSave) {
        let target: AppSettings = queuedSettingsSave;
        queuedSettingsSave = null;
        const before: AppSettings = lastSavedSettings ?? target;
        try {
          if (target.launchAtStartup !== before.launchAtStartup) {
            const actualAutostart = await setAutostartEnabled(target.launchAtStartup);
            target = { ...target, launchAtStartup: actualAutostart };
          }
          const saved = await saveAppSettings(target);
          lastSavedSettings = saved;
          if (!queuedSettingsSave) {
            settings = saved;
            applyThemePreference(saved.themeMode);
            notify('设置已保存');
          }
        } catch (err) {
          const fresh = await getAppSettings().catch(() => before);
          lastSavedSettings = fresh;
          if (!queuedSettingsSave) settings = fresh;
          notify(`保存设置失败：${errText(err)}`);
        }
      }
    } finally {
      settingsSaveRunning = false;
      lastSavedSettings = null;
    }
  }

  async function handleUpdateHotkey(
    action: HotkeyAction,
    shortcut: string,
    enabled: boolean
  ): Promise<void> {
    try {
      const updated = await updateHotkeyBinding(action, shortcut, enabled);
      settings = { ...settings, hotkeys: updated };
      hotkeyReports = await getHotkeyStatuses();
      notify('全局快捷键已更新');
    } catch (err) {
      notify(`快捷键更新失败：${errText(err)}`);
    }
  }

  async function handleRebindHotkeys(bindings: HotkeyBinding[]): Promise<void> {
    try {
      const reports = await rebindHotkeys(bindings);
      hotkeyReports = reports;
      settings = await getAppSettings();
      const conflicts = reports.filter((r) => r.conflictMessage).length;
      notify(conflicts > 0 ? `快捷键已保存（有 ${conflicts} 项冲突请检查）` : '全局快捷键已实时生效');
    } catch (err) {
      notify(`重绑快捷键失败：${errText(err)}`);
    }
  }

  async function handleResetHotkeys(): Promise<void> {
    try {
      hotkeyReports = await resetDefaultHotkeys();
      settings = await getAppSettings();
      notify('已恢复并重新注册默认全局快捷键');
    } catch (err) {
      notify(errText(err));
    }
  }

  async function handleCopySwatch(sw: ColorSwatchItem): Promise<void> {
    selectedSwatchId = sw.id;
    const text = formatColorValue(sw, swatchFormat);
    await copyTextToClipboard(text);
    notify(`已复制色值 ${text}`);
  }

  async function handleDeleteSwatch(swatchId: string): Promise<void> {
    try {
      swatches = await deleteColorSwatch(swatchId);
      if (selectedSwatchId === swatchId) {
        selectedSwatchId = swatches[0]?.id ?? null;
      }
      notify('已删除色板记录');
    } catch (err) {
      notify(`删除色板失败：${errText(err)}`);
    }
  }

  async function handleMultiStitch(
    itemIds: string[],
    direction: MultiStitchDirection,
    gapPx: number
  ): Promise<void> {
    stitching = true;
    try {
      const ext = settings.exportFormat === 'jpeg' ? 'jpg' : settings.exportFormat;
      const baseName = previewFilenameTemplate(settings.filenameTemplate, 'stitch');
      const targetPath = await resolveSaveTargetPath(
        settings.autoSaveToDownloadDir,
        baseName,
        ext,
        `${ext.toUpperCase()} 拼图`
      );
      if (targetPath === null) {
        stitching = false;
        return;
      }
      const res = await stitchHistoryItems({
        historyIds: itemIds,
        options: {
          direction,
          gapPx,
          paddingPx: 16,
          cornerRadiusPx: 10,
          backgroundColor: '#F8FAFC',
        },
        action: 'save',
        targetPath,
      });
      notify(res.message || '多图拼图已生成');
      history = await listHistory();
    } catch (err) {
      notify(errText(err));
    } finally {
      stitching = false;
    }
  }

  async function handleExportPdf(
    itemIds: string[],
    pageSizeMode: PdfPageSizeMode
  ): Promise<void> {
    exportingPdf = true;
    try {
      const baseName = previewFilenameTemplate(settings.filenameTemplate, 'export');
      const targetPath = await resolveSaveTargetPath(
        settings.autoSaveToDownloadDir,
        baseName,
        'pdf',
        'PDF 文档'
      );
      if (targetPath === null) {
        exportingPdf = false;
        return;
      }
      const savedPath = await exportHistoryToPdf({
        historyIds: itemIds,
        pageSizeMode,
        targetPath,
      });
      notify(`已合并导出 ${itemIds.length} 页 PDF 至 ${savedPath}`);
    } catch (err) {
      notify(`导出 PDF 失败：${errText(err)}`);
    } finally {
      exportingPdf = false;
    }
  }

  async function handleSearchHistory(
    query: string,
    kind: CaptureHistoryKind | null
  ): Promise<HistorySearchHit[]> {
    return searchHistory(query, kind);
  }

  async function handleBatchIndexOcr(): Promise<void> {
    if (indexingOcr) return;
    indexingOcr = true;
    try {
      const res = await indexHistoryOcrBatch(50);
      history = await listHistory();
      const failedNote = res.failedCount > 0 ? `，${res.failedCount} 张无法识别已跳过` : '';
      notify(
        res.indexedCount > 0
          ? `已为 ${res.indexedCount} 张截图建立文字索引（累计已索引 ${res.totalIndexed} 张${failedNote}）`
          : res.failedCount > 0
            ? `本次没有新建索引${failedNote}（累计已索引 ${res.totalIndexed} 张）`
            : `所有历史截图文字索引已就绪（共 ${res.totalIndexed} 张）`
      );
    } catch (err) {
      notify(errText(err));
    } finally {
      indexingOcr = false;
    }
  }

  async function handleUploadHistoryItem(item: CaptureHistoryItem): Promise<void> {
    if (uploadingHistoryId) return;
    uploadingHistoryId = item.id;
    try {
      const res = await uploadHistoryItem(item.id);
      const fmtName = res.format === 'markdown' ? 'Markdown' : res.format === 'html' ? 'HTML' : '直链';
      notify(`☁ 已上传至云盘 / NAS 并复制 ${fmtName} 链接`);
    } catch (err) {
      notify(`上传云盘 / NAS 失败：${errText(err)}`);
    } finally {
      uploadingHistoryId = null;
    }
  }

  async function handleExportOperationGuide(request: OperationGuideRequest): Promise<boolean> {
    if (exportingGuide) return false;
    exportingGuide = true;
    try {
      if (!entitlement.isPro) {
        await exportOperationGuide(request);
        return false;
      }
      const ext =
        request.format === 'markdown'
          ? 'md'
          : request.format === 'long_image'
            ? 'png'
            : request.format;
      const filterName =
        request.format === 'html'
          ? 'HTML 操作手册'
          : request.format === 'markdown'
            ? 'Markdown 操作手册'
            : request.format === 'long_image'
              ? '竖版长图 SOP 手册'
              : 'PDF 操作手册';
      const baseName = previewFilenameTemplate(settings.filenameTemplate, 'guide');
      const targetPath = await resolveSaveTargetPath(
        settings.autoSaveToDownloadDir,
        baseName,
        ext,
        filterName
      );
      if (targetPath === null) {
        return false;
      }
      const res = await exportOperationGuide({
        ...request,
        targetPath,
      });
      notify(`📘 已生成 ${res.stepCount} 步图文操作手册至 ${res.outputPath}`);
      return true;
    } catch (err) {
      notify(`生成操作手册失败：${errText(err)}`);
      return false;
    } finally {
      exportingGuide = false;
    }
  }

  async function handleSaveUploadConfig(
    config: ImageUploadConfig,
    secret?: string | null,
    clearSecret?: boolean
  ): Promise<boolean> {
    savingUploadConfig = true;
    try {
      const saved = await saveImageUploadConfig(config, secret, clearSecret);
      settings = { ...settings, imageUpload: saved };
      notify(clearSecret ? '已清除图床密钥并保存配置' : '云端图床配置已安全保存');
      return true;
    } catch (err) {
      notify(`保存图床配置失败：${errText(err)}`);
      return false;
    } finally {
      savingUploadConfig = false;
    }
  }

  async function handleTestUploadConfig(): Promise<void> {
    testingUploadConfig = true;
    try {
      const res = await testImageUploadConfig();
      notify(
        res.copiedToClipboard
          ? `✓ 云盘 / NAS 连接测试成功，已复制测试链接：${res.url}`
          : `✓ 云盘 / NAS 连接测试成功！返回地址：${res.url}`
      );
    } catch (err) {
      notify(`云盘 / NAS 连接测试失败：${errText(err)}`);
    } finally {
      testingUploadConfig = false;
    }
  }

  async function handleSaveStorageLocations(
    locations: StorageLocationsConfig,
    migrateExisting: boolean
  ): Promise<boolean> {
    savingStorageLocations = true;
    try {
      const overview = await updateStorageLocations(locations, migrateExisting);
      storageOverview = overview;
      settings = { ...settings, storageLocations: { ...locations } };
      history = await listHistory();
      clipboardEntries = await listClipboardEntries();
      clipboardStatus = await getClipboardStatus();
      notify(
        migrateExisting
          ? '✓ 存储位置已生效，原有图片 / 视频 / 剪贴板数据已安全迁移'
          : '✓ 存储位置已更新并合并目标目录数据'
      );
      return true;
    } catch (err) {
      notify(`更新存储位置失败：${errText(err)}`);
      return false;
    } finally {
      savingStorageLocations = false;
    }
  }

  async function handlePickStorageDirectory(
    title: string,
    defaultPath?: string
  ): Promise<string | null> {
    try {
      return await pickDirectoryPath(title, defaultPath);
    } catch (err) {
      notify(`打开目录选择器失败：${errText(err)}`);
      return null;
    }
  }

  async function handleOpenStorageDirectory(
    target: 'images' | 'videos' | 'clipboard' | 'root' | 'appdata'
  ): Promise<void> {
    try {
      await openStorageDirectory(target);
    } catch (err) {
      notify(`打开目录失败：${errText(err)}`);
    }
  }

  async function handleSyncCloudNas(
    scope?: 'all' | 'images' | 'videos' | 'clipboard'
  ): Promise<void> {
    if (syncingCloudNas) return;
    syncingCloudNas = true;
    try {
      const report = await syncStorageToCloudNas(scope ?? 'all');
      notify(`☁ ${report.message}`);
    } catch (err) {
      notify(`同步到云盘 / NAS 失败：${errText(err)}`);
    } finally {
      syncingCloudNas = false;
    }
  }

  async function handlePullCloudClipboard(): Promise<void> {
    if (pullingCloudClipboard) return;
    pullingCloudClipboard = true;
    try {
      const report = await pullClipboardFromCloudNas();
      clipboardEntries = await listClipboardEntries();
      clipboardStatus = await getClipboardStatus();
      storageOverview = await getStorageOverview().catch(() => storageOverview);
      notify(`⬇ ${report.message}`);
    } catch (err) {
      notify(`拉取云端剪贴板失败：${errText(err)}`);
    } finally {
      pullingCloudClipboard = false;
    }
  }

  async function handleSaveTranslationConfig(
    config: TranslationConfig,
    secret?: string | null,
    clearSecret?: boolean
  ): Promise<boolean> {
    savingTranslationConfig = true;
    try {
      const saved = await saveTranslationConfig(config, secret, clearSecret);
      settings = { ...settings, translationConfig: saved };
      notify(clearSecret ? '已清除翻译密钥并保存配置' : '屏幕原位翻译配置已安全保存');
      return true;
    } catch (err) {
      notify(`保存翻译配置失败：${errText(err)}`);
      return false;
    } finally {
      savingTranslationConfig = false;
    }
  }

  async function handleTestTranslationConfig(
    config: TranslationConfig,
    secretOverride?: string | null
  ): Promise<void> {
    testingTranslationConfig = true;
    try {
      const msg = await testTranslationConfig(config, secretOverride);
      notify(`✓ ${msg}`);
    } catch (err) {
      notify(`翻译连接测试失败：${errText(err)}`);
    } finally {
      testingTranslationConfig = false;
    }
  }

  async function handleStartSopRecording(): Promise<void> {
    try {
      await startSopRecording({ captureActiveWindow: true });
    } catch (err) {
      notify(errText(err));
    }
  }

  async function handleDiagnosticEmailFeedback(): Promise<void> {
    try {
      await copySupportDiagnostics();
      const subject = encodeURIComponent(`瞬贴 PinShot v${APP_VERSION} 使用反馈与问题诊断`);
      const body = encodeURIComponent(
        '问题描述：\n（请在此简要描述您遇到的问题或功能建议）\n\n---\n脱敏环境诊断报告已自动复制到您的剪贴板，请直接按 Ctrl+V / Cmd+V 粘贴到此处发送。'
      );
      await openExternalUrl(`mailto:${SUPPORT_EMAIL}?subject=${subject}&body=${body}`);
      notify('已复制脱敏诊断报告并打开邮件反馈窗口（粘贴即可发送）');
    } catch (err) {
      notify(`启动邮件反馈失败：${errText(err)}`);
    }
  }

  async function handleRefreshAudioDevices(): Promise<void> {
    refreshingAudioDevices = true;
    try {
      audioInputDevices = await listAudioInputDevices();
      notify(
        audioInputDevices.length > 0
          ? `已扫描到 ${audioInputDevices.length} 个麦克风输入设备`
          : '当前未检测到可用麦克风输入设备'
      );
    } catch (err) {
      notify(`扫描音频设备失败：${errText(err)}`);
    } finally {
      refreshingAudioDevices = false;
    }
  }

  function scheduleStartupUpdateCheck(isDisposed: () => boolean = () => false): void {
    if (startupUpdateScheduled || !isTauriRuntime() || settings.autoCheckUpdates === false) {
      return;
    }
    startupUpdateScheduled = true;
    const runQuietCheck = async (allowRetry: boolean): Promise<void> => {
      if (isDisposed() || settings.autoCheckUpdates === false) return;
      try {
        const res = await checkForUpdates();
        if (isDisposed()) return;
        updateResult = res;
        const skipped = (settings.skippedUpdateVersion ?? '').trim();
        if (res.hasUpdate && res.latestVersion !== skipped) {
          startupUpdateNotice = res;
        }
      } catch {
        if (!isDisposed() && allowRetry) {
          startupUpdateRetryTimer = setTimeout(() => {
            void runQuietCheck(false);
          }, 12000);
        }
      }
    };
    startupUpdateTimer = setTimeout(() => {
      void runQuietCheck(true);
    }, 1800);
  }

  async function handleSkipStartupUpdate(version: string): Promise<void> {
    startupUpdateNotice = null;
    try {
      settings = await saveAppSettings({
        ...settings,
        skippedUpdateVersion: version,
      });
      notify(`已跳过 v${version} 更新提示`);
    } catch {
      // Non-fatal
    }
  }

  function handleOpenUpdateDetails(): void {
    startupUpdateNotice = null;
    activeTab = 'settings';
    requestAnimationFrame(() => {
      document
        .getElementById('sec-about')
        ?.scrollIntoView({ behavior: preferredScrollBehavior(), block: 'start' });
    });
  }

  async function handleCheckUpdate(): Promise<void> {
    checkingUpdate = true;
    try {
      const res = await checkForUpdates();
      updateResult = res;
      notify(formatUpdateSummary(res));
    } catch (err) {
      notify(errText(err));
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleInstallUpdate(): Promise<void> {
    installingUpdate = true;
    notify('正在下载并校验官方更新包，请稍候…');
    try {
      const msg = await installAppUpdate();
      notify(msg || '更新已完成');
    } catch (err) {
      const reason = errText(err);
      notify(
        reason.includes('便携版') || reason.includes('录制')
          ? reason
          : `自动更新失败（便携版可点击「去官网手动下载」）：${reason}`
      );
    } finally {
      installingUpdate = false;
    }
  }

  async function handleCloseGroupPins(groupId: string): Promise<void> {
    const targets = pins.filter((p) => p.groupId === groupId);
    for (const p of targets) {
      await closePinWindow(p.pinId);
    }
    pins = await listPins();
    notify(`已关闭本组 ${targets.length} 张贴图`);
  }

  async function handleDetectSystemFfmpeg(): Promise<void> {
    detectingFfmpeg = true;
    try {
      const candidates = await detectSystemFfmpeg();
      ffmpegStatus = { ...ffmpegStatus, detectedSystemCandidates: candidates };
      notify(
        candidates.length > 0
          ? `检测到 ${candidates.length} 个本机可用影音扩展组件`
          : '未在本机检测到已有组件，直接点击「一键安装」即可自动完成'
      );
    } catch (err) {
      notify(`检测本机组件失败：${errText(err)}`);
    } finally {
      detectingFfmpeg = false;
    }
  }

  async function handleDownloadOfficialFfmpeg(): Promise<void> {
    if (downloadingFfmpeg) return;
    downloadingFfmpeg = true;
    ffmpegDownloadProgress = {
      stage: 'checksum',
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 2,
      message: '正在准备下载全格式影音扩展包…',
    };
    try {
      ffmpegStatus = await downloadOfficialFfmpeg();
      notify('全格式影音扩展包已安装完成，即刻可用');
    } catch (err) {
      notify(`全格式影音扩展包安装未完成：${errText(err)}`);
    } finally {
      downloadingFfmpeg = false;
      ffmpegDownloadProgress = null;
    }
  }

  async function handleCancelFfmpegDownload(): Promise<void> {
    try {
      await cancelFfmpegDownload();
    } catch {
      // Ignore cancel race
    }
  }

  async function handleEnableSystemFfmpeg(binaryPath: string): Promise<void> {
    installingFfmpeg = true;
    try {
      ffmpegStatus = await enableSystemFfmpeg(binaryPath);
      notify('全格式影音扩展包已启用，更多格式播放与导出已解锁');
    } catch (err) {
      notify(`启用本地组件失败：${errText(err)}`);
    } finally {
      installingFfmpeg = false;
    }
  }

  async function handleInstallFfmpeg(source: string, sha256: string): Promise<void> {
    installingFfmpeg = true;
    try {
      ffmpegStatus = await installFfmpegPlugin(source, sha256);
      notify('全格式影音扩展包校验并安装成功');
    } catch (err) {
      notify(`安装扩展包失败：${errText(err)}`);
    } finally {
      installingFfmpeg = false;
    }
  }

  async function handleUninstallFfmpeg(): Promise<void> {
    try {
      ffmpegStatus = await uninstallFfmpegPlugin();
      notify('已卸载全格式影音扩展包并释放空间');
    } catch (err) {
      notify(errText(err));
    }
  }

  async function handleDownloadPpocr(): Promise<void> {
    if (downloadingPpocr) return;
    downloadingPpocr = true;
    ocrDownloadProgress = {
      stage: 'manifest',
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 2,
      message: '正在获取高精度离线 OCR 引擎清单...',
    };
    try {
      ocrEngineStatus = await downloadPpocrEngine();
      notify('高精度离线识字扩展包已安装完成');
    } catch (err) {
      notify(`下载安装失败：${errText(err)}`);
    } finally {
      downloadingPpocr = false;
      ocrDownloadProgress = null;
    }
  }

  async function handleImportPpocrZip(): Promise<void> {
    if (downloadingPpocr) return;
    try {
      const zipPath = await pickLocalZipPath('选择高精度离线识字扩展包 (.zip)');
      if (!zipPath) return;
      downloadingPpocr = true;
      ocrEngineStatus = await installPpocrEngineFromZip(zipPath);
      notify('已成功导入本地高精度离线识字扩展包');
    } catch (err) {
      notify(`导入失败：${errText(err)}`);
    } finally {
      downloadingPpocr = false;
    }
  }

  async function handleUninstallPpocr(): Promise<void> {
    try {
      ocrEngineStatus = await uninstallPpocrEngine();
      settings = await getAppSettings();
      notify('已卸载高精度离线识字扩展包并释放磁盘空间');
    } catch (err) {
      notify(`卸载失败：${errText(err)}`);
    }
  }

  async function handleStartTrial(): Promise<void> {
    activatingLicense = true;
    try {
      entitlement = await startFreeTrial();
      funnelMetrics = await getLocalFunnelMetrics();
      notify(`已开启 ${TRIAL_DURATION_DAYS} 天专业版免费体验！`);
    } catch (err) {
      notify(errText(err));
    } finally {
      activatingLicense = false;
    }
  }

  async function handleActivateLicense(key: string): Promise<void> {
    activatingLicense = true;
    try {
      entitlement = await activateLicenseKey(key);
      funnelMetrics = await getLocalFunnelMetrics();
      notify('离线授权凭证激活成功，专业版已生效！');
    } catch (err) {
      notify(`授权激活失败：${errText(err)}`);
    } finally {
      activatingLicense = false;
    }
  }

  async function handleActivateLicenseOnline(code: string): Promise<void> {
    activatingLicense = true;
    try {
      entitlement = await activateLicenseOnline(code);
      funnelMetrics = await getLocalFunnelMetrics();
      if (entitlement.autoUpgradedToLifetime) {
        notify('🎉 累计满 3 年，已自动升级为永久专业版！');
      } else if (entitlement.tier === 'pro_yearly' && entitlement.cumulativeYears > 0) {
        const threshold = entitlement.autoUpgradeThresholdYears || 3;
        notify(
          `专业版授权激活成功（累计 ${entitlement.cumulativeYears}/${threshold} 年，满 ${threshold} 年自动永久）！`
        );
      } else {
        notify('专业版授权验证并绑定成功！');
      }
    } catch (err) {
      notify(`授权激活失败：${errText(err)}`);
    } finally {
      activatingLicense = false;
    }
  }

  async function handleDeactivateLicense(): Promise<void> {
    activatingLicense = true;
    try {
      entitlement = await deactivateDeviceLicense();
      if (accountProfile.loggedIn) {
        accountSnapshot = null;
      }
      notify('已解绑当前设备授权（可用于换机转移）');
    } catch (err) {
      notify(errText(err));
    } finally {
      activatingLicense = false;
    }
  }

  async function handleLoginAccount(): Promise<void> {
    loggingInAccount = true;
    syncingAccount = true;
    notify('正在打开系统浏览器，请在浏览器中完成 FWPT 账号登录…');
    try {
      const snap = await loginFwptAccount();
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      funnelMetrics = await getLocalFunnelMetrics();
      notify(
        snap.message ||
          (snap.entitlement.isPro
            ? `已登录 ${snap.profile.name || 'FWPT 账号'}，专业版多端授权已同步生效`
            : `已登录 ${snap.profile.name || 'FWPT 账号'}，当前账号暂无生效中的专业版授权`)
      );
    } catch (err) {
      const msg = errText(err);
      if (msg.includes('已取消')) {
        notify('已取消本次 FWPT 账号登录');
      } else {
        notify(`FWPT 账号登录失败：${msg}`);
      }
    } finally {
      loggingInAccount = false;
      syncingAccount = false;
    }
  }

  async function handleCancelLoginAccount(): Promise<void> {
    try {
      await cancelFwptAccountLogin();
    } catch {
      // Non-fatal
    } finally {
      loggingInAccount = false;
      syncingAccount = false;
    }
  }

  async function handleLoginAccountDirect(
    account: string,
    password: string
  ): Promise<AccountEntitlementsSnapshot> {
    loggingInAccount = true;
    syncingAccount = true;
    try {
      const snap = await loginFwptAccountDirect(account, password);
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      funnelMetrics = await getLocalFunnelMetrics();
      notify(
        snap.message ||
          (snap.entitlement.isPro
            ? `已登录 ${snap.profile.name || 'FWPT 账号'}，专业版多端授权已同步生效`
            : `已登录 ${snap.profile.name || 'FWPT 账号'}，当前账号暂无生效中的专业版授权`)
      );
      return snap;
    } finally {
      loggingInAccount = false;
      syncingAccount = false;
    }
  }

  async function handleRegisterAccountDirect(
    username: string,
    password: string,
    email?: string,
    phone?: string
  ): Promise<AccountEntitlementsSnapshot> {
    loggingInAccount = true;
    syncingAccount = true;
    try {
      const snap = await registerFwptAccountDirect(username, password, email, phone);
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      funnelMetrics = await getLocalFunnelMetrics();
      notify(`已注册并登录 ${snap.profile.name || username}，FWPT 多端账号已就绪`);
      return snap;
    } finally {
      loggingInAccount = false;
      syncingAccount = false;
    }
  }

  function switchTab(tab: NavTab): void {
    activeTab = tab;
    if (contentEl) {
      contentEl.scrollTop = 0;
    }
  }

  function openProAndFocusLicense(): void {
    activeTab = 'pro';
    focusLicenseSignal += 1;
  }

  function handleSidebarAccountClick(): void {
    if (!accountProfile.loggedIn && !entitlement.accountLoggedIn && !loggingInAccount) {
      showQuickLoginModal = true;
      return;
    }
    switchTab('pro');
  }

  async function handleLogoutAccount(): Promise<void> {
    syncingAccount = true;
    try {
      entitlement = await logoutFwptAccount();
      accountProfile = createDefaultFwptAccountProfile();
      accountSnapshot = null;
      notify('已退出 FWPT 账号并清除本机登录凭据');
    } catch (err) {
      notify(`退出账号失败：${errText(err)}`);
    } finally {
      syncingAccount = false;
    }
  }

  async function handleSyncAccount(): Promise<void> {
    syncingAccount = true;
    try {
      const snap = await syncFwptAccountLicense();
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      funnelMetrics = await getLocalFunnelMetrics();
      notify(
        snap.message ||
          (snap.entitlement.isPro
            ? '官方账号专业版授权已同步更新'
            : '账号状态已刷新（尚未检测到有效专业版授权）')
      );
    } catch (err) {
      notify(`同步账号授权失败：${errText(err)}`);
    } finally {
      syncingAccount = false;
    }
  }

  async function handleClaimLicenseCode(licenseCode: string): Promise<void> {
    syncingAccount = true;
    try {
      const snap = await claimLicenseCodeToAccount(licenseCode);
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      funnelMetrics = await getLocalFunnelMetrics();
      notify(snap.message || '激活码已认领并绑定至当前 FWPT 账号，可多端通用！');
    } catch (err) {
      notify(`认领激活码失败：${errText(err)}`);
    } finally {
      syncingAccount = false;
    }
  }

  async function handleUnbindDevice(licenseId: string, deviceIdHash: string): Promise<void> {
    syncingAccount = true;
    try {
      const snap = await unbindAccountDevice(licenseId, deviceIdHash);
      accountSnapshot = snap;
      accountProfile = snap.profile;
      entitlement = snap.entitlement;
      notify(snap.message || '已远程解绑该设备授权');
    } catch (err) {
      notify(`远程解绑失败：${errText(err)}`);
    } finally {
      syncingAccount = false;
    }
  }

  async function handleRefreshLease(): Promise<void> {
    refreshingLease = true;
    try {
      const res = await heartbeatRefreshLease();
      entitlement = res.entitlement;
      notify(res.message || '已刷新当前电脑离线保护有效期');
    } catch (err) {
      notify(`刷新离线保护状态失败：${errText(err)}`);
    } finally {
      refreshingLease = false;
    }
  }

  async function handleAddHistoryToShelf(item: CaptureHistoryItem): Promise<void> {
    try {
      stagingShelf = await addToStagingShelf({
        id: '',
        kind: item.kind === 'recording' ? 'video' : 'image',
        title: item.title,
        previewText: item.filePath,
        frameId: item.frameId,
        filePath: item.filePath,
        textContent: item.ocrPreview || '',
        historyId: item.id,
        createdAt: Date.now(),
      });
      showStagingShelf = true;
      notify(`已将「${item.title}」放入中转暂存篮（共 ${stagingShelf.length} 项）`);
    } catch (err) {
      notify(`放入暂存篮失败：${errText(err)}`);
    }
  }

  async function handleAddClipboardToShelf(entry: ClipboardEntry): Promise<void> {
    try {
      stagingShelf = await addToStagingShelf({
        id: '',
        kind: entry.kind === 'image' ? 'image' : 'text',
        title: entry.note || (entry.kind === 'image' ? `剪贴板图片 ${entry.imageWidth}×${entry.imageHeight}` : entry.previewText.slice(0, 28)),
        previewText: entry.previewText,
        frameId: entry.frameId,
        filePath: entry.imagePath || '',
        textContent: entry.kind === 'image' ? entry.ocrText || '' : entry.textContent,
        clipboardId: entry.id,
        createdAt: Date.now(),
      });
      showStagingShelf = true;
      notify(`已放入中转暂存篮（共 ${stagingShelf.length} 项）`);
    } catch (err) {
      notify(`放入暂存篮失败：${errText(err)}`);
    }
  }

  async function handleShelfCopyAllTexts(): Promise<void> {
    const texts = stagingShelf
      .map((s) => (s.textContent || '').trim())
      .filter((t) => t.length > 0);
    if (texts.length === 0) {
      notify('暂存篮中没有可合并复制的文本内容');
      return;
    }
    await copyTextToClipboard(texts.join('\n\n'));
    notify(`已合并复制暂存篮中的 ${texts.length} 段文本`);
  }

  async function handleShelfCopyFilePaths(): Promise<void> {
    const paths = stagingShelf
      .map((s) => (s.filePath || '').trim())
      .filter((p) => p.length > 0);
    if (paths.length === 0) {
      notify('暂存篮中没有带本地路径的素材文件');
      return;
    }
    await copyTextToClipboard(paths.join('\n'));
    notify(`已复制 ${paths.length} 个素材本地路径`);
  }

  async function handleShelfBatchUpload(): Promise<void> {
    const uploadable = stagingShelf.filter((s) => Boolean(s.historyId && s.kind === 'image'));
    if (uploadable.length === 0) {
      notify('暂存篮中没有可上传的截图历史记录');
      return;
    }
    if (!settings.imageUpload?.enabled || settings.imageUpload.provider === 'none') {
      notify('请先在「设置中心 → 云端图床」启用并配置您的图床');
      activeTab = 'settings';
      return;
    }
    shelfUploading = true;
    try {
      const links: string[] = [];
      for (const it of uploadable) {
        if (!it.historyId) continue;
        const res = await uploadHistoryItem(it.historyId);
        links.push(res.formattedLink || res.url);
      }
      if (links.length > 0) {
        await copyTextToClipboard(links.join('\n'));
        notify(`已批量上传 ${links.length} 张截图并复制全部图床链接！`);
      }
    } catch (err) {
      notify(`暂存篮批量上传失败：${errText(err)}`);
    } finally {
      shelfUploading = false;
    }
  }

  async function handleShelfExportSop(): Promise<void> {
    const stepItems = stagingShelf.filter((s) => Boolean(s.historyId && s.kind === 'image'));
    if (stepItems.length === 0) {
      notify('请先从历史记录将至少 1 张截图加入暂存篮再导出图文手册');
      return;
    }
    await handleExportOperationGuide({
      title: '暂存篮素材图文操作手册',
      subtitle: `由中转暂存篮 ${stepItems.length} 张关键截图自动汇总`,
      format: 'html',
      steps: stepItems.map((it, idx) => ({
        historyId: it.historyId as string,
        title: `步骤 ${idx + 1}：${it.title}`,
        note: it.textContent || '',
      })),
      uploadImages: false,
      targetPath: null,
    });
  }

  async function handleShelfSendToSplitDock(): Promise<void> {
    const candidates = stagingShelf.filter((s) => s.kind !== 'video');
    if (candidates.length === 0) {
      notify('暂存篮中没有可放入侧边分屏栏的图片或文本素材');
      return;
    }
    let added = 0;
    try {
      for (const it of candidates) {
        if (it.historyId) {
          await addItemToSplitDock({ sourceKind: 'history', sourceId: it.historyId });
          added += 1;
        } else if (it.clipboardId) {
          await addItemToSplitDock({ sourceKind: 'clipboard', sourceId: it.clipboardId });
          added += 1;
        } else if (it.textContent && it.textContent.trim()) {
          await addItemToSplitDock({ sourceKind: 'text', text: it.textContent });
          added += 1;
        } else if (it.frameId) {
          await addItemToSplitDock({ sourceKind: 'frame', sourceId: it.frameId });
          added += 1;
        }
      }
      if (added > 0) {
        notify(`已将暂存篮中的 ${added} 项素材送入侧边分屏停靠栏`);
      }
    } catch (err) {
      notify(added > 0 ? `已送入 ${added} 项，后续中断：${errText(err)}` : errText(err));
    }
  }

  async function handleShelfCompareImages(): Promise<void> {
    const imgs = stagingShelf.filter(
      (s) => s.kind === 'image' && Boolean(s.historyId || s.clipboardId || s.filePath || s.frameId)
    );
    if (imgs.length === 0) {
      notify('暂存篮中没有可用于双图对比的图片素材');
      return;
    }
    const toSource = (it?: StagingShelfItem): { kind: string | null; id: string | null } => {
      if (!it) return { kind: null, id: null };
      if (it.historyId) return { kind: 'history', id: it.historyId };
      if (it.clipboardId) return { kind: 'clipboard', id: it.clipboardId };
      if (it.filePath) return { kind: 'file', id: it.filePath };
      if (it.frameId) return { kind: 'frame', id: it.frameId };
      return { kind: null, id: null };
    };
    const left = toSource(imgs[0]);
    const right = toSource(imgs[1]);
    try {
      await openSplitCompare({
        leftSourceKind: left.kind,
        leftSourceId: left.id,
        rightSourceKind: right.kind,
        rightSourceId: right.id,
        mode: 'curtain',
      });
    } catch (err) {
      notify(`打开双图对比失败：${errText(err)}`);
    }
  }

  function formatDisplayLabel(d: DisplayTargetInfo): string {
    const cleanName = (d.name || '显示器').replace(/\\\\\.\\/g, '').trim();
    return `${cleanName} · ${d.widthPx}×${d.heightPx}`;
  }

  function getShortcutBadge(action: HotkeyAction, fallback: string): string {
    const found = settings.hotkeys.find((hk) => hk.action === action);
    if (!found) return fallback;
    if (!found.enabled) return '已停用';
    return formatShortcutForDisplay(found.shortcut || fallback);
  }

  interface LaunchCardSpec {
    id: string;
    icon: IconName;
    title: string;
    desc: string;
    kbd: string;
    pro: boolean;
    group: 'primary' | 'studio' | 'quick';
  }

  const LAUNCHPAD_CARDS = $derived<LaunchCardSpec[]>([
    {
      id: 'capture',
      icon: 'scissors',
      title: '区域截图',
      desc: '窗口吸附 · 1px 微调 · 免费马赛克与标尺',
      kbd: getShortcutBadge('capture', 'F1'),
      pro: false,
      group: 'primary',
    },
    {
      id: 'capture_window',
      icon: 'maximize',
      title: '单窗口透明阴影截图',
      desc: '悬停高亮任意窗口一键截取，自带柔和透明外阴影边距',
      kbd: getShortcutBadge('capture_window', 'Alt+F1'),
      pro: false,
      group: 'primary',
    },
    {
      id: 'studio_recorder',
      icon: 'video',
      title: '演播室录屏 / 极速分享',
      desc: '全屏 / 独占窗口 / 区域 · 摄像头画中画 · 自动聚焦剪辑',
      kbd: '多轨演播室',
      pro: true,
      group: 'primary',
    },
    {
      id: 'record_full',
      icon: 'monitor',
      title: '全屏高清录屏',
      desc: '弹窗确认显示器、声音与倒计时后启动原生高清直录',
      kbd: getShortcutBadge('record_screen', 'Ctrl+Shift+R'),
      pro: true,
      group: 'primary',
    },
    {
      id: 'record_region',
      icon: 'video-region',
      title: '区域录屏',
      desc: '拖拽框选确认后录制 · 右键红线随时弹出录屏操作',
      kbd: getShortcutBadge('record_region', 'Alt+Shift+R'),
      pro: true,
      group: 'primary',
    },
    {
      id: 'scroll',
      icon: 'scroll-vertical',
      title: '滚动长截图',
      desc: '自动滚轮 + 手动兜底 · 剔除固定顶栏',
      kbd: getShortcutBadge('scroll_capture', 'Ctrl+Shift+L'),
      pro: true,
      group: 'primary',
    },
    {
      id: 'pin_clipboard',
      icon: 'pin',
      title: '剪贴板贴图',
      desc: '图片或文字一键生成桌面置顶悬浮贴图',
      kbd: getShortcutBadge('pin_clipboard', 'F3'),
      pro: false,
      group: 'studio',
    },
    {
      id: 'split_dock',
      icon: 'split',
      title: '侧边分屏停靠栏',
      desc: '单屏划出防遮挡参考区，写代码看图互不遮挡',
      kbd: getShortcutBadge('toggle_split_dock', 'Ctrl+Shift+D'),
      pro: false,
      group: 'studio',
    },
    {
      id: 'split_compare',
      icon: 'compare',
      title: '双图分屏 / 卷帘对比',
      desc: '滑动卷帘、同步缩放与像素差异高亮走查',
      kbd: '免费对比',
      pro: false,
      group: 'studio',
    },
    {
      id: 'gif',
      icon: 'film',
      title: '区域 GIF 动图',
      desc: '高画质自适应 256 色循环动图直接生成',
      kbd: getShortcutBadge('gif_capture', 'Ctrl+Shift+G'),
      pro: true,
      group: 'studio',
    },
    {
      id: 'ocr',
      icon: 'scan-text',
      title: '离线识字与表格/翻译',
      desc: '双引擎离线识字 · 表格直转 Excel · 原位翻译',
      kbd: getShortcutBadge('ocr_capture', 'Ctrl+Shift+O'),
      pro: true,
      group: 'studio',
    },
    {
      id: 'ocr_silent',
      icon: 'zap',
      title: '极速静默识字',
      desc: '框选文字松手即直接写入剪贴板并合并断行，零弹窗打扰',
      kbd: getShortcutBadge('capture_text_silent', 'Alt+Shift+O'),
      pro: true,
      group: 'studio',
    },
    {
      id: 'doc_studio',
      icon: 'file-text',
      title: '文档扫描 · 试卷去手写 · PPT/PDF',
      desc: '自动寻边切边 · 试卷去手写/蓝红笔迹 · 证件1:1 A4拼版 · 转 Word/PPT/加密PDF',
      kbd: '扫描转换',
      pro: false,
      group: 'studio',
    },
    {
      id: 'sop_record',
      icon: 'book-open',
      title: '点击自动 SOP 手册',
      desc: '按流程点击自动抓图画红框，生成图文步骤手册',
      kbd: '自动跟拍',
      pro: true,
      group: 'studio',
    },
    {
      id: 'delay_capture',
      icon: 'timer',
      title: `延时截图 (${settings.defaultDelaySeconds || 3}秒)`,
      desc: '倒计时自动冻结屏幕，轻松截取右键菜单与悬停弹窗',
      kbd: getShortcutBadge('delay_capture', 'Ctrl+F1'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'toggle_desktop_icons',
      icon: desktopIconsHidden ? 'eye' : 'eye-off',
      title: desktopIconsHidden ? '恢复桌面图标' : '隐藏桌面图标',
      desc: '截图录屏前一键清爽隐藏桌面杂乱图标，随时一键恢复',
      kbd: desktopIconsHidden ? '已隐藏' : '清爽桌面',
      pro: false,
      group: 'quick',
    },
    {
      id: 'repeat_last',
      icon: 'repeat',
      title: '重复上次选区',
      desc: '一键复用上次框选坐标立即截取并复制',
      kbd: getShortcutBadge('repeat_last_capture', 'Ctrl+Alt+R'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'clipboard_popup',
      icon: 'clipboard',
      title: '剪贴板快选',
      desc: '拼音首字母与图内文字秒搜 · 敏感阅后即焚 · 队列粘贴',
      kbd: getShortcutBadge('clipboard_history', 'Ctrl+Shift+V'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'camera_bubble',
      icon: 'camera',
      title: '摄像头画中画气泡',
      desc: '圆形/圆角/宽屏自由悬浮讲解，支持镜像与贴角吸附',
      kbd: '画中画',
      pro: false,
      group: 'quick',
    },
    {
      id: 'eyedropper',
      icon: 'palette',
      title: '屏幕像素取色',
      desc: '丝滑放大镜取色 · 连续取色 · WCAG 对比度',
      kbd: getShortcutBadge('color_picker', 'Ctrl+Shift+C'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'qr',
      icon: 'qr-code',
      title: '离线屏幕扫码',
      desc: '框选屏幕二维码 100% 离线解码网址与 Wi-Fi',
      kbd: getShortcutBadge('qr_scan', 'Ctrl+Shift+Q'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'teleprompter',
      icon: 'teleprompter',
      title: '录屏隐形提词器',
      desc: '悬浮提词滚屏仅自己可见，系统底层过滤绝不录进视频',
      kbd: getShortcutBadge('toggle_teleprompter', 'Ctrl+Shift+P'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'paste_stack_next',
      icon: 'layers',
      title: '队列粘贴下一条',
      desc: '多字段连续复制后依次出队填表，告别反复切换窗口',
      kbd: getShortcutBadge('paste_stack_next', 'Ctrl+Alt+V'),
      pro: false,
      group: 'quick',
    },
    {
      id: 'open_image',
      icon: 'image',
      title: '极速看图 · 照片工作台',
      desc: '全格式秒开看图 · 动图逐帧拆解 · 鹰眼缩略图 · 幻灯片 · EXIF直方图 · 批量转格式/拼图与精修编辑',
      kbd: '全功能看图',
      pro: false,
      group: 'quick',
    },
  ]);

  const PRIMARY_CARDS = $derived(LAUNCHPAD_CARDS.filter((c) => c.group === 'primary'));
  const STUDIO_CARDS = $derived(LAUNCHPAD_CARDS.filter((c) => c.group === 'studio'));
  const QUICK_CARDS = $derived(LAUNCHPAD_CARDS.filter((c) => c.group === 'quick'));

  const NAV_ITEMS: Array<{ id: NavTab; icon: IconName; label: string }> = [
    { id: 'launchpad', icon: 'zap', label: '快速开始' },
    { id: 'docs', icon: 'file-text', label: '文档扫描' },
    { id: 'media', icon: 'film', label: '全能影音' },
    { id: 'pins', icon: 'pin', label: '贴图管理' },
    { id: 'clipboard', icon: 'clipboard', label: '剪贴板管理' },
    { id: 'history', icon: 'history', label: '历史记录' },
    { id: 'settings', icon: 'settings', label: '设置中心' },
    { id: 'pro', icon: 'crown', label: '专业版 Pro' },
  ];
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

<div class="shell">
  <!-- Left Desktop Sidebar -->
  <aside class="sidebar" aria-label="主导航栏">
    <div class="brand">
      <div class="brand-mark">瞬</div>
      <div class="brand-meta">
        <div class="brand-name">{APP_DISPLAY_NAME}</div>
        <div class="brand-sub-row">
          <span class="brand-ver mono">v{APP_VERSION}</span>
          <span class="brand-tier" class:pro={entitlement.isPro}>
            {entitlement.tier === 'pro_trial'
              ? `试用 · ${trialRemainingText}`
              : entitlement.isPro
                ? 'PRO'
                : 'FREE'}
          </span>
        </div>
      </div>
    </div>

    <nav class="nav">
      {#each NAV_ITEMS as nav}
        <button
          type="button"
          class="nav-item"
          class:active={activeTab === nav.id}
          aria-label={`切换到${nav.label}`}
          aria-current={activeTab === nav.id ? 'page' : undefined}
          onclick={() => switchTab(nav.id)}
        >
          <span class="nav-icon">
            <Icon name={nav.icon} size={16} />
          </span>
          <span class="nav-label">{nav.label}</span>
          {#if nav.id === 'media' && mediaPipActive}
            <span class="nav-count pip-live">画中画</span>
          {:else if nav.id === 'pins' && pins.length > 0}
            <span class="nav-count mono">{pins.length}</span>
          {:else if nav.id === 'clipboard' && (clipboardEntries.length > 0 || clipboardStatus.totalItems > 0)}
            <span class="nav-count mono">{clipboardEntries.length || clipboardStatus.totalItems}</span>
          {:else if nav.id === 'history' && history.length > 0}
            <span class="nav-count mono">{history.length}</span>
          {/if}
        </button>
      {/each}

      <button
        type="button"
        class="nav-item nav-standalone-viewer"
        disabled={openingPhotoViewer}
        title="独立启动极速看图工作台（支持多标签、动图、PDF/OFD、抠图证件照与批量处理）"
        aria-label="独立打开极速看图窗口"
        onclick={handleOpenPhotoViewerWindow}
      >
        <span class="nav-icon">
          <Icon name={openingPhotoViewer ? 'loader' : 'image'} size={16} />
        </span>
        <span class="nav-label">{openingPhotoViewer ? '正在打开看图…' : '极速看图'}</span>
        <span class="nav-count">独立窗</span>
      </button>
    </nav>

    <div class="sidebar-bottom">
      <button
        type="button"
        class="account-pill"
        class:logged-in={accountProfile.loggedIn || entitlement.accountLoggedIn}
        class:logging-in={loggingInAccount}
        aria-label={accountProfile.loggedIn || entitlement.accountLoggedIn
          ? `管理 FWPT 账号 ${accountProfile.name || entitlement.accountName} 与多端授权`
          : '点击立即登录 FWPT 账号以同步专业版多端授权'}
        onclick={handleSidebarAccountClick}
      >
        <span
          class="account-pill-avatar"
          class:ok={accountProfile.loggedIn || entitlement.accountLoggedIn}
        >
          {#if loggingInAccount}
            <Icon name="loader" size={14} />
          {:else if accountProfile.loggedIn || entitlement.accountLoggedIn}
            {(accountProfile.name || entitlement.accountName || 'F').slice(0, 1).toUpperCase()}
          {:else}
            <Icon name="user" size={14} />
          {/if}
        </span>
        <div class="account-pill-text">
          <span class="account-pill-name">
            {#if loggingInAccount}
              正在等待登录…
            {:else if accountProfile.loggedIn || entitlement.accountLoggedIn}
              {accountProfile.name || entitlement.accountName || 'FWPT 账号'}
            {:else}
              登录 FWPT 账号
            {/if}
          </span>
          <span class="account-pill-sub mono">
            {#if loggingInAccount}
              正在应用内验证登录…
            {:else if accountProfile.loggedIn || entitlement.accountLoggedIn}
              {entitlement.maxDevices > 0
                ? `已绑 ${entitlement.boundDevicesCount}/${entitlement.maxDevices} 台`
                : entitlement.isPro
                  ? 'Pro 已同步'
                  : '同步授权 / 管理设备'}
            {:else}
              应用内直连登录 · 多端同步
            {/if}
          </span>
        </div>
        <Icon name="chevron-right" size={14} class="account-pill-chevron" />
      </button>

      <div class="sidebar-utils">
        <button
          type="button"
          class="util-btn"
          class:has-items={stagingShelf.length > 0}
          aria-label="打开或收起跨模块中转暂存篮"
          onclick={() => (showStagingShelf = !showStagingShelf)}
        >
          <Icon name="inbox" size={15} />
          <span>中转暂存篮</span>
          <span class="util-count mono">{stagingShelf.length}</span>
        </button>

        <button
          type="button"
          class="util-btn"
          aria-label="打开桌面快捷键速查表"
          onclick={() => (showShortcutSheet = true)}
        >
          <Icon name="keyboard" size={15} />
          <span>快捷键速查表</span>
        </button>

        <button
          type="button"
          class="util-btn"
          class:has-items={feedbackUnreadCount > 0}
          aria-label="打开在线意见反馈与官方回复"
          onclick={() => (showFeedbackModal = true)}
        >
          <Icon name="edit" size={15} />
          <span>意见反馈</span>
          {#if feedbackUnreadCount > 0}
            <span class="util-count mono">{feedbackUnreadCount}</span>
          {/if}
        </button>

        <button
          type="button"
          class="util-btn util-btn-exit"
          disabled={exitingApp}
          aria-label="完全退出瞬贴 PinShot 软件"
          onclick={handleExitApplication}
        >
          <Icon name={exitingApp ? 'loader' : 'log-out'} size={15} />
          <span>{exitingApp ? '正在退出…' : '退出软件'}</span>
        </button>
      </div>

      {#if !entitlement.isPro}
        <div class="upgrade-box">
          <div class="upgrade-title">解锁全部专业能力</div>
          <p>无限贴图 · 高清录屏 · 滚动长截图 · 离线识字打码</p>
          {#if trialEligible}
            <button
              type="button"
              class="btn btn-primary full"
              disabled={activatingLicense}
              aria-label={`一键开启 ${TRIAL_DURATION_DAYS} 天全功能免费体验`}
              onclick={handleStartTrial}
            >
              <Icon name="gift" size={14} />
              {activatingLicense ? '开启中…' : `免费体验 ${TRIAL_DURATION_DAYS} 天`}
            </button>
          {/if}
          <button
            type="button"
            class="btn {trialEligible ? 'btn-secondary' : 'btn-primary'} full"
            aria-label="前往专业版权益并定位授权码激活入口"
            onclick={() => (trialEligible ? switchTab('pro') : openProAndFocusLicense())}
          >
            {trialEligible ? '查看全部专业版权益' : '升级专业版 / 授权码'}
          </button>
        </div>
      {:else if entitlement.tier === 'pro_trial'}
        <div class="upgrade-box trial-active-box">
          <div class="upgrade-title">
            <Icon name="gift" size={14} />
            全功能试用中
          </div>
          <p class="mono">剩余 {trialRemainingText}</p>
          <button
            type="button"
            class="btn btn-soft full"
            aria-label="查看试用状态与永久买断方案"
            onclick={() => switchTab('pro')}
          >
            升级永久买断
          </button>
        </div>
      {/if}
    </div>
  </aside>

  <!-- Right Main Content -->
  <main class="content" bind:this={contentEl}>
    {#if LoadedMediaHubTab}
      <div
        class="media-hub-host"
        class:is-inactive={activeTab !== 'media'}
        inert={activeTab !== 'media'}
        aria-hidden={activeTab !== 'media'}
      >
        <LoadedMediaHubTab
          isPro={entitlement.isPro}
          active={activeTab === 'media'}
          onNotify={notify}
          onOpenProTab={() => (activeTab = 'pro')}
          onPipStateChange={(inPip) => (mediaPipActive = inPip)}
        />
      </div>
    {/if}
    {#if activeTab === 'launchpad'}
      <div class="launchpad">
        <header class="studio-header">
          <div class="studio-header-main">
            <div class="hero-title-row">
              <h1 class="studio-header-title">瞬贴 PinShot 桌面工作台</h1>
              {#if entitlement.tier === 'pro_trial'}
                <span class="trial-pill mono">试用中 · 剩余 {trialRemainingText}</span>
              {/if}
            </div>
            <p class="studio-header-sub">毫秒级预热截屏 · 独立无边框置顶贴图 · 零插件原生录屏 · 本地离线处理</p>
          </div>

          <div class="studio-header-actions">
            <button
              type="button"
              class="btn btn-secondary"
              disabled={togglingDesktopIcons}
              title={desktopIconsHidden ? '一键恢复显示桌面图标' : '截图录屏前一键隐藏桌面杂乱图标'}
              aria-label={desktopIconsHidden ? '恢复显示桌面图标' : '隐藏桌面图标以保持截屏清爽'}
              onclick={handleToggleDesktopIcons}
            >
              <Icon name={desktopIconsHidden ? 'eye' : 'eye-off'} size={14} />
              {desktopIconsHidden ? '恢复桌面图标' : '隐藏桌面图标'}
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              aria-label="打开极速看图与照片精修工作台"
              onclick={handleOpenPhotoViewerWindow}
            >
              <Icon name="image" size={14} />
              极速看图
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              aria-label="打开本地相册文件夹批量看图"
              onclick={handlePickLocalPhotoFolder}
            >
              <Icon name="folder" size={14} />
              相册图库
            </button>
            <button
              type="button"
              class="btn btn-primary"
              aria-label="立即开始区域截图"
              onclick={() => runQuickAction('capture')}
            >
              <Icon name="scissors" size={14} />
              立即区域截图
              <kbd class="btn-kbd mono">{getShortcutBadge('capture', 'F1')}</kbd>
            </button>
          </div>
        </header>

        <!-- 1-Click 7-Day Full-Feature Free Experience Banner -->
        {#if trialEligible}
          <div class="card trial-banner">
            <div class="banner-lead">
              <span class="banner-icon">
                <Icon name="gift" size={16} />
              </span>
              <div class="trial-banner-text">
                <strong>开启 {TRIAL_DURATION_DAYS} 天全功能免费体验（录屏 / 长截图 / 离线识字 / 无限贴图 / 美化 / 拼图）</strong>
                <span>免注册免绑卡一键激活全部专业功能，到期自动恢复免费版，绝不自动扣费。</span>
              </div>
            </div>
            <button
              type="button"
              class="btn btn-primary"
              disabled={activatingLicense}
              aria-label={`一键开启 ${TRIAL_DURATION_DAYS} 天全功能免费体验`}
              onclick={handleStartTrial}
            >
              <Icon name="gift" size={14} />
              {activatingLicense ? '激活中…' : `免费体验 ${TRIAL_DURATION_DAYS} 天`}
            </button>
          </div>
        {/if}

        <!-- Gentle 5-Capture Rating Banner -->
        {#if showRatingBanner}
          <div class="card rating-banner">
            <div class="banner-lead">
              <span class="banner-icon subtle">
                <Icon name="sparkles" size={15} />
              </span>
              <div class="rating-copy">
                <strong>已为您顺畅完成 {settings.completedCaptureCount} 次捕获</strong>
                <span>如果 瞬贴 PinShot 帮您提升了效率，欢迎反馈建议或分享给同事。</span>
              </div>
            </div>
            <div class="rating-actions">
              <button
                type="button"
                class="btn btn-sm btn-soft"
                aria-label="打开应用内意见反馈与官方回复窗口"
                onclick={() => (showFeedbackModal = true)}
              >
                提交建议与反馈
              </button>
              <button
                type="button"
                class="btn btn-sm btn-ghost"
                aria-label="关闭此满意度提醒"
                onclick={async () => {
                  settings = await dismissRatingPrompt();
                }}
              >
                不再提醒
              </button>
            </div>
          </div>
        {/if}

        <!-- Compact Context Row: Display Target + Local Drop Strip -->
        <div class="context-strip">
          {#if displays.length > 0}
            <div class="display-bar card">
              <span class="bar-label">
                <Icon name="monitor" size={13} />
                目标屏幕
              </span>
              <div class="display-pills">
                <button
                  type="button"
                  class="pill"
                  class:active={settings.selectedDisplayId < 0}
                  aria-label="自动跟随鼠标所在显示器"
                  onclick={() => handleSelectDisplay(-1)}
                >
                  自动跟随鼠标
                </button>
                {#each displays as d (d.displayId)}
                  <button
                    type="button"
                    class="pill"
                    class:active={settings.selectedDisplayId === d.displayId}
                    title={`${d.name} (${d.widthPx}×${d.heightPx})`}
                    aria-label={`选择目标显示器 ${d.name}`}
                    onclick={() => handleSelectDisplay(d.displayId)}
                  >
                    {formatDisplayLabel(d)}
                  </button>
                {/each}
              </div>
              <button
                type="button"
                class="btn-icon refresh-disp-btn"
                title="刷新已连接的显示器列表"
                aria-label="刷新已连接的显示器列表"
                onclick={handleRefreshDisplays}
              >
                <Icon name="refresh" size={13} />
              </button>
            </div>
          {/if}

          <div
            class="drop-zone card"
            class:active={dropActive}
            role="button"
            tabindex="0"
            aria-label="拖入本地图片或点击打开文件进入标注画布"
            ondragover={(e) => {
              e.preventDefault();
              dropActive = true;
            }}
            ondragleave={() => (dropActive = false)}
            ondrop={(e) => {
              e.preventDefault();
              dropActive = false;
              const file = e.dataTransfer?.files?.[0] as (File & { path?: string }) | undefined;
              if (file?.path) {
                void handleOpenDroppedImage(file.path);
              } else {
                void handlePickLocalImage();
              }
            }}
            onclick={handlePickLocalImage}
            onkeydown={(e) => {
              if (e.isComposing || e.keyCode === 229) return;
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                void handlePickLocalImage();
              }
            }}
          >
            <span class="drop-icon-tile">
              <Icon name="upload" size={15} />
            </span>
            <div class="drop-text">
              <strong>拖入常见照片（JPG / PNG / GIF / HEIC / WebP / AVIF / RAW / PSD / SVG）立即秒开极速看图</strong>
              <span>支持鹰眼导航、动图逐帧拆解、幻灯片放映、完整 EXIF 直方图、批量转格式/拼图与专业精修编辑</span>
            </div>
            <span class="btn btn-sm btn-soft">极速看图</span>
          </div>
        </div>

        <!-- Tier 1: Core Capture Studio Cards -->
        <section class="launch-section">
          <div class="studio-section-head">
            <h2 class="studio-section-title">
              <span class="sec-icon"><Icon name="scissors" size={14} /></span>
              核心捕获与录制
            </h2>
          </div>
          <div class="primary-grid">
            {#each PRIMARY_CARDS as card (card.id)}
              <button
                type="button"
                class="launch-card launch-card-primary card"
                class:is-hero={card.id === 'capture'}
                title={card.desc}
                aria-label={`${card.title}：${card.desc}`}
                onclick={() => runQuickAction(card.id)}
              >
                <div class="lc-top">
                  <span class="lc-icon-tile" class:hero-tile={card.id === 'capture'} class:pro-tile={card.pro}>
                    <Icon name={card.icon} size={17} />
                  </span>
                  <div class="lc-badges">
                    {#if card.pro && !entitlement.isPro}
                      <span class="badge-pro">PRO</span>
                    {/if}
                    <kbd class="studio-kbd">{card.kbd}</kbd>
                  </div>
                </div>
                <div class="lc-title">{card.title}</div>
                <div class="lc-desc">{card.desc}</div>
              </button>
            {/each}
          </div>
        </section>

        <!-- Tier 2: Pin, Compare, OCR & SOP Studio Tools -->
        <section class="launch-section">
          <div class="studio-section-head">
            <h2 class="studio-section-title">
              <span class="sec-icon"><Icon name="layers" size={14} /></span>
              贴图、分屏对比与专业处理
            </h2>
          </div>
          <div class="studio-grid">
            {#each STUDIO_CARDS as card (card.id)}
              <button
                type="button"
                class="launch-card card"
                title={card.desc}
                aria-label={`${card.title}：${card.desc}`}
                onclick={() => runQuickAction(card.id)}
              >
                <div class="lc-top">
                  <span class="lc-icon-tile" class:pro-tile={card.pro}>
                    <Icon name={card.icon} size={16} />
                  </span>
                  <div class="lc-badges">
                    {#if card.pro && !entitlement.isPro}
                      <span class="badge-pro">PRO</span>
                    {/if}
                    <kbd class="studio-kbd">{card.kbd}</kbd>
                  </div>
                </div>
                <div class="lc-title">{card.title}</div>
                <div class="lc-desc">{card.desc}</div>
              </button>
            {/each}
          </div>
        </section>

        <!-- Tier 3: Compact Quick Utility Strip -->
        <section class="launch-section">
          <div class="studio-section-head">
            <h2 class="studio-section-title">
              <span class="sec-icon"><Icon name="zap" size={14} /></span>
              高频快捷工具
            </h2>
          </div>
          <div class="quick-grid">
            {#each QUICK_CARDS as card (card.id)}
              {@const isRepeatDisabled = card.id === 'repeat_last' && !hasSavedRegion}
              <button
                type="button"
                class="quick-tile card"
                class:is-disabled={isRepeatDisabled}
                disabled={isRepeatDisabled}
                title={isRepeatDisabled ? '请先完成一次区域截图后再使用重复上次选区' : card.desc}
                aria-label={`${card.title}：${card.desc}`}
                onclick={() => runQuickAction(card.id)}
              >
                <span class="qt-icon">
                  <Icon name={card.icon} size={15} />
                </span>
                <span class="qt-body">
                  <span class="qt-title">{card.title}</span>
                  {#if card.id === 'repeat_last' && lastRegionBadge}
                    <span class="qt-sub mono">{lastRegionBadge}</span>
                  {:else}
                    <span class="qt-sub">{isRepeatDisabled ? '首次截图后激活' : card.desc}</span>
                  {/if}
                </span>
                <kbd class="studio-kbd">{card.kbd}</kbd>
              </button>
            {/each}
          </div>
        </section>

        <!-- Active QR Decode Result Card -->
        {#if qrResult && qrResult.items.length > 0}
          <section class="card sub-panel">
            <div class="sub-head">
              <h3>最近离线二维码解码结果 ({qrResult.items.length})</h3>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="关闭二维码识别结果卡片"
                onclick={() => (qrResult = null)}
              >
                关闭
              </button>
            </div>
            <div class="qr-list">
              {#each qrResult.items as q}
                <div class="qr-item">
                  <div class="qr-val mono selectable">{q.displayTitle || q.rawValue}</div>
                  <div class="qr-btns">
                    <button
                      type="button"
                      class="btn btn-sm btn-secondary"
                      aria-label="复制二维码解码内容"
                      onclick={async () => {
                        await copyTextToClipboard(q.rawValue);
                        notify('已复制二维码内容');
                      }}
                    >
                      复制内容
                    </button>
                    {#if q.wifiPassword}
                      <button
                        type="button"
                        class="btn btn-sm btn-secondary"
                        aria-label="复制 Wi-Fi 密码"
                        onclick={async () => {
                          await copyTextToClipboard(q.wifiPassword);
                          notify('已复制 Wi-Fi 密码');
                        }}
                      >
                        复制 Wi-Fi 密码
                      </button>
                    {/if}
                    {#if q.safeHttpUrl}
                      <button
                        type="button"
                        class="btn btn-sm btn-primary"
                        aria-label="在浏览器中安全打开此网址"
                        onclick={() => openExternalUrl(q.safeHttpUrl)}
                      >
                        打开链接 ↗
                      </button>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          </section>
        {/if}

        <!-- 16-Color Swatch Studio -->
        <section class="card sub-panel">
          <div class="sub-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="palette" size={14} /></span>
              屏幕色板库
              <span class="studio-count-pill">{swatches.length}/16</span>
            </h3>
            <div class="swatch-tools">
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label="立即启动屏幕像素取色器"
                onclick={() => runQuickAction('eyedropper')}
              >
                <Icon name="palette" size={13} />
                立即屏幕取色
              </button>
              <div class="seg-mini">
                {#each SWATCH_FORMAT_OPTS as fmt (fmt.id)}
                  <button
                    type="button"
                    class="seg-mini-btn mono"
                    class:active={swatchFormat === fmt.id}
                    aria-label={`切换色值复制格式为 ${fmt.label}`}
                    onclick={() => (swatchFormat = fmt.id)}
                  >
                    {fmt.label}
                  </button>
                {/each}
              </div>
              {#if swatches.length > 0}
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="将全部色板复制为 CSS 自定义变量"
                  onclick={async () => {
                    await copyTextToClipboard(formatSwatchesAsCss(swatches));
                    notify('已复制 CSS 色板变量到剪贴板');
                  }}
                >
                  复制 CSS
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  aria-label="将全部色板复制为 JSON 数组"
                  onclick={async () => {
                    await copyTextToClipboard(formatSwatchesAsJson(swatches));
                    notify('已复制 JSON 色板到剪贴板');
                  }}
                >
                  复制 JSON
                </button>
                <button
                  type="button"
                  class="btn btn-sm"
                  class:btn-danger={clearSwatchesArmed}
                  class:btn-secondary={!clearSwatchesArmed}
                  aria-label={clearSwatchesArmed ? '再次点击确认清空全部色板记录' : '清空全部色板记录'}
                  onclick={async () => {
                    if (!clearSwatchesArmed) {
                      armClearSwatches();
                      return;
                    }
                    disarmClearSwatches();
                    await clearColorSwatches();
                    swatches = [];
                    selectedSwatchId = null;
                    notify('色板已清空');
                  }}
                >
                  {clearSwatchesArmed ? '确认清空？' : '清空'}
                </button>
              {/if}
            </div>
          </div>

          {#if swatches.length === 0}
            <p class="muted-note">按 <kbd class="mono">Ctrl+Shift+C</kbd> 或点击右上角「立即屏幕取色」，支持连续取色、1px 方向键微调与 WCAG 对比度分析。</p>
          {:else}
            <div class="swatches-grid">
              {#each swatches as sw (sw.id)}
                <div class="swatch-pill" class:selected={selectedSwatch?.id === sw.id}>
                  <button
                    type="button"
                    class="swatch-tile"
                    aria-label={`复制并查看色值 ${sw.hex}`}
                    onclick={() => handleCopySwatch(sw)}
                  >
                    <span class="tile-color" style:background={sw.hex}></span>
                    <span class="mono tile-code">{formatColorValue(sw, swatchFormat)}</span>
                  </button>
                  <button
                    type="button"
                    class="swatch-del"
                    aria-label={`删除色板 ${sw.hex}`}
                    onclick={() => handleDeleteSwatch(sw.id)}
                  >
                    <Icon name="x" size={11} />
                  </button>
                </div>
              {/each}
            </div>

            {#if selectedSwatch && selectedSwatchInsights}
              {@const sw = selectedSwatch}
              {@const wcag = selectedSwatchInsights.wcag}
              <div class="swatch-detail">
                <div class="detail-top">
                  <div
                    class="detail-preview mono"
                    style:background={sw.hex}
                    style:color={wcag.preferredText}
                  >
                    {sw.hex}
                  </div>
                  <div class="detail-meta">
                    <div class="wcag-row mono">
                      <span class="wcag-chip" class:pass={wcag.whiteLevel !== 'FAIL'}>
                        白字 {wcag.onWhite}:1 ({wcag.whiteLevel})
                      </span>
                      <span class="wcag-chip" class:pass={wcag.blackLevel !== 'FAIL'}>
                        黑字 {wcag.onBlack}:1 ({wcag.blackLevel})
                      </span>
                    </div>
                    <div class="format-chips">
                      {#each [
                        ['HEX', sw.hex],
                        ['无#', sw.hex.replace(/^#/, '')],
                        ['RGB', sw.rgb],
                        ['HSL', sw.hsl],
                        ['Tailwind', selectedSwatchInsights.tailwind],
                        ['CSS 变量', `--color-accent: ${sw.hex};`],
                      ] as [label, val]}
                        <button
                          type="button"
                          class="btn btn-sm btn-secondary mono"
                          aria-label={`复制 ${label} 格式：${val}`}
                          onclick={async () => {
                            await copyTextToClipboard(val);
                            notify(`已复制 ${label}：${val}`);
                          }}
                        >
                          {label}: {val}
                        </button>
                      {/each}
                    </div>
                  </div>
                  <button
                    type="button"
                    class="btn btn-sm btn-danger"
                    aria-label={`删除当前选中的色值 ${sw.hex}`}
                    onclick={() => handleDeleteSwatch(sw.id)}
                  >
                    <Icon name="trash" size={12} />
                    删除
                  </button>
                </div>

                <div class="scale-row">
                  <span class="scale-label">5 阶明暗配色：</span>
                  {#each selectedSwatchInsights.scale as step (step.label)}
                    <button
                      type="button"
                      class="scale-chip"
                      aria-label={`复制配色阶 ${step.label} (${step.hex})`}
                      onclick={async () => {
                        await copyTextToClipboard(step.hex);
                        notify(`已复制 ${step.label} 色值 ${step.hex}`);
                      }}
                    >
                      <span class="scale-dot" style:background={step.hex}></span>
                      <span class="mono">{step.label} · {step.hex}</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          {/if}
        </section>

        <!-- Platform Permission Health Bar -->
        <section class="card sub-panel">
          <div class="sub-head">
            <h3 class="studio-section-title">
              <span class="sec-icon"><Icon name="shield-check" size={14} /></span>
              系统环境与权限体检
              <span class="studio-count-pill">{permissions.platformName}</span>
            </h3>
            {#if !permissions.screenCaptureGranted}
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label="请求系统屏幕录制权限"
                onclick={async () => {
                  const ok = await requestScreenCapturePermission();
                  permissions = await getPlatformPermissions();
                  notify(ok ? '录屏权限已就绪' : '请在系统隐私设置中授予屏幕录制权限');
                }}
              >
                授权录屏权限
              </button>
            {/if}
          </div>
          <div class="health-grid">
            <div class="health-chip">
              <span class="dot" class:ok={permissions.screenCaptureGranted}></span>
              <span>屏幕捕获：{permissions.screenCaptureGranted ? '已就绪' : '待授权'}</span>
            </div>
            <div class="health-chip">
              <span class="dot" class:ok={permissions.accessibilityGranted}></span>
              <span>自动滚动辅助：{permissions.accessibilityGranted ? '已就绪' : '将自动降级为手动引导滚动'}</span>
            </div>
            <div class="health-chip">
              <span class="dot" class:ok={permissions.nativeOcrAvailable}></span>
              <span>系统原生离线识字：{permissions.nativeOcrAvailable ? '可用' : '当前平台待扩展'}</span>
            </div>
          </div>
        </section>
      </div>
    {:else if activeTab === 'docs'}
      {#if LoadedDocStudioTab}
        <LoadedDocStudioTab active={activeTab === 'docs'} onNotify={notify} />
      {:else}
        <div class="card tab-loading-card" role="status" aria-live="polite">
          <span>{tabChunkErrors.docs ?? '正在加载文档扫描工作台…'}</span>
          {#if tabChunkErrors.docs}
            <button type="button" class="btn btn-sm btn-primary" aria-label="重新加载文档扫描模块" onclick={() => loadHeavyTabChunk('docs')}>重试加载</button>
          {/if}
        </div>
      {/if}
    {:else if activeTab === 'media'}
      {#if !LoadedMediaHubTab}
        <div class="card tab-loading-card" role="status" aria-live="polite">
          <span>{tabChunkErrors.media ?? '正在加载全能影音工作台…'}</span>
          {#if tabChunkErrors.media}
            <button type="button" class="btn btn-sm btn-primary" aria-label="重新加载全能影音模块" onclick={() => loadHeavyTabChunk('media')}>重试加载</button>
          {/if}
        </div>
      {/if}
    {:else if activeTab === 'pins'}
      {#if LoadedPinManagerTab}
        <LoadedPinManagerTab
        {pins}
        groups={pinGroups}
        onPinClipboard={() => runQuickAction('pin_clipboard')}
        onDisableAllClickThrough={async () => {
          const count = await clearAllPinClickThrough();
          pins = await listPins();
          notify(count > 0 ? `已恢复 ${count} 张贴图的鼠标交互` : '当前没有穿透中的贴图');
        }}
        onToggleAllVisibility={async () => {
          const visible = await toggleAllPinsVisibility();
          notify(visible ? '已显示全部贴图' : '已隐藏全部贴图');
        }}
        onCloseAllPins={async () => {
          await closeAllPins();
          pins = [];
          notify('已关闭全部贴图窗口');
        }}
        onCreateGroup={async (name) => {
          try {
            await createPinGroup(name);
            pinGroups = await listPinGroups();
            notify(`已创建贴图分组「${name}」`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onToggleGroupVisibility={async (groupId) => {
          await togglePinGroupVisibility(groupId);
          pinGroups = await listPinGroups();
        }}
        onCloseGroupPins={handleCloseGroupPins}
        onAssignPinGroup={async (pinId, groupId) => {
          await assignPinToGroup(pinId, groupId);
          pins = await listPins();
        }}
        onTogglePinClickThrough={async (pinId, enabled) => {
          await setPinClickThrough(pinId, enabled);
          pins = await listPins();
        }}
        onReAnnotatePin={async (pinId) => {
          await reAnnotatePin(pinId);
        }}
        onClosePin={async (pinId) => {
          await closePinWindow(pinId);
          pins = await listPins();
        }}
        onOpenSplitDock={() => runQuickAction('split_dock')}
        onOpenSplitCompare={() => runQuickAction('split_compare')}
        onAbsorbAllPinsToDock={async () => {
          try {
            await addItemToSplitDock({ sourceKind: 'all_pins' });
            pins = await listPins();
            notify('已将桌面贴图收拢至侧边分屏停靠栏');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onDockPin={async (pinId) => {
          try {
            await addItemToSplitDock({ sourceKind: 'pin', sourceId: pinId });
            pins = await listPins();
            notify('已移入侧边分屏停靠栏');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onComparePin={async (pinId) => {
          try {
            await openSplitCompare({ leftSourceKind: 'pin', leftSourceId: pinId, mode: 'curtain' });
          } catch (err) {
            notify(errText(err));
          }
        }}
      />
      {/if}
    {:else if activeTab === 'clipboard'}
      {#if LoadedClipboardTab}
        <LoadedClipboardTab
        entries={clipboardEntries}
        queueItems={clipboardQueue}
        status={clipboardStatus}
        {frameUrl}
        onSearch={(params) => listClipboardEntries(params)}
        onCopy={async (entry, plainText = false) => {
          try {
            await copyClipboardEntry(entry.id, plainText);
            clipboardEntries = await listClipboardEntries();
            notify(plainText ? '已按纯文本复制到系统剪贴板' : '已复制到系统剪贴板');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onTransformCopy={async (entry, transform: ClipboardTextTransform) => {
          try {
            await transformAndCopyClipboardEntry(entry.id, transform);
            notify('已完成清洗转换并写入系统剪贴板');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onMergeCopy={async (entryIds, separator) => {
          try {
            await mergeCopyClipboardEntries(entryIds, separator);
            notify(`已合并复制 ${entryIds.length} 条记录到剪贴板`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onToggleQueueMode={async (enabled) => {
          try {
            clipboardStatus = await setClipboardQueueMode(enabled);
            clipboardQueue = await getClipboardQueue();
            notify(
              enabled
                ? '已开启队列录制模式（后续复制自动入队，Ctrl+Alt+V 依次出队）'
                : '已关闭队列录制模式'
            );
          } catch (err) {
            notify(errText(err));
          }
        }}
        onEnqueueEntries={async (entryIds) => {
          try {
            clipboardStatus = await enqueueClipboardEntries(entryIds);
            clipboardQueue = await getClipboardQueue();
            notify(`已将 ${entryIds.length} 条记录加入顺序粘贴队列`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onRemoveQueueItem={async (entryId) => {
          try {
            clipboardStatus = await removeClipboardQueueItem(entryId);
            clipboardQueue = await getClipboardQueue();
          } catch (err) {
            notify(errText(err));
          }
        }}
        onClearQueue={async () => {
          try {
            clipboardStatus = await clearClipboardQueue();
            clipboardQueue = [];
            notify('已清空顺序粘贴队列');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onPopQueueNext={async () => {
          try {
            const popped = await popPasteStackNext();
            clipboardQueue = await getClipboardQueue();
            clipboardStatus = await getClipboardStatus();
            notify(
              popped
                ? `队列已出队（剩余 ${clipboardQueue.length} 条），请直接 Ctrl+V 粘贴`
                : '粘贴队列已空'
            );
          } catch (err) {
            notify(errText(err));
          }
        }}
        onSendToTeleprompter={async (entry) => {
          try {
            await openTeleprompterWithText(entry.textContent);
            notify('已送入录屏隐形悬浮提词器（仅自己可见，不录进视频）');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onAddToShelf={handleAddClipboardToShelf}
        onPin={async (entry) => {
          try {
            await pinClipboardEntry(entry.id);
            pins = await listPins();
            notify('已将该剪贴板内容置顶贴图');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onReAnnotate={async (entry) => {
          try {
            await reAnnotateClipboardEntry(entry.id);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onTogglePinned={async (entry) => {
          try {
            const updated = await toggleClipboardEntryPinned(entry.id);
            clipboardEntries = await listClipboardEntries();
            clipboardStatus = await getClipboardStatus();
            notify(updated.pinned ? '已收藏置顶（不会被自动清理）' : '已取消收藏');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onUpdateNote={async (entryId, note, textContent) => {
          try {
            await updateClipboardEntryNote(entryId, note, textContent);
            clipboardEntries = await listClipboardEntries();
            notify('已更新剪贴板条目');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onAddSnippet={async (text, note, pinned) => {
          try {
            await addManualClipboardSnippet(text, note, pinned);
            clipboardEntries = await listClipboardEntries();
            clipboardStatus = await getClipboardStatus();
            notify('已保存常用片段到剪贴板管理');
            return true;
          } catch (err) {
            notify(errText(err));
            return false;
          }
        }}
        onDelete={async (entry) => {
          try {
            await deleteClipboardEntry(entry.id);
            clipboardEntries = await listClipboardEntries();
            clipboardStatus = await getClipboardStatus();
            notify('已删除该条剪贴板记录');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onClearUnpinned={async () => {
          try {
            const n = await clearClipboardEntries(true);
            clipboardEntries = await listClipboardEntries();
            clipboardStatus = await getClipboardStatus();
            notify(`已清理 ${n} 条未收藏剪贴板记录`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onTogglePaused={async (paused) => {
          try {
            clipboardStatus = await setClipboardPaused(paused);
            notify(paused ? '已暂停剪贴板后台监听（隐私模式）' : '已恢复剪贴板后台自动记录');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onOpenPopup={async () => {
          try {
            await openClipboardPopup();
          } catch (err) {
            notify(errText(err));
          }
        }}
        onSendToSplitDock={async (entry) => {
          try {
            await addItemToSplitDock({ sourceKind: 'clipboard', sourceId: entry.id });
            notify('已加入侧边分屏停靠栏');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onCompareEntry={async (entry) => {
          try {
            await openSplitCompare({
              leftSourceKind: 'clipboard',
              leftSourceId: entry.id,
              mode: 'curtain',
            });
          } catch (err) {
            notify(errText(err));
          }
        }}
        onBulkSendToSplitDock={async (entryIds) => {
          let added = 0;
          try {
            for (const eid of entryIds) {
              await addItemToSplitDock({ sourceKind: 'clipboard', sourceId: eid });
              added += 1;
            }
            if (added > 0) {
              notify(`已将 ${added} 条剪贴板记录加入侧边分屏停靠栏`);
            }
          } catch (err) {
            notify(added > 0 ? `已加入 ${added} 条，后续中断：${errText(err)}` : errText(err));
          }
        }}
        onOpenUrl={openExternalUrl}
      />
      {/if}
    {:else if activeTab === 'history'}
      {#if LoadedHistoryTab}
        <LoadedHistoryTab
        items={history}
        isPro={entitlement.isPro}
        uploadEnabled={Boolean(settings.imageUpload?.enabled && settings.imageUpload.provider !== 'none')}
        {stitching}
        {exportingPdf}
        {indexingOcr}
        {exportingGuide}
        uploadingId={uploadingHistoryId}
        {frameUrl}
        onOpenLocalImage={handlePickLocalImage}
        onCopyItem={async (item) => {
          try {
            await copyHistoryItem(item.id);
            notify('已复制到剪贴板');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onPinItem={async (item) => {
          try {
            await pinHistoryItem(item.id);
            pins = await listPins();
            notify('已创建置顶贴图');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onOcrItem={async (item) => {
          try {
            if (!item.frameId) {
              await reEditHistoryItem(item.id);
            } else {
              await runOcrOnFrame(item.frameId);
            }
          } catch (err) {
            notify(errText(err));
          }
        }}
        onUploadItem={handleUploadHistoryItem}
        onAddToShelf={handleAddHistoryToShelf}
        onOpenVideoStudio={async (item) => {
          try {
            await openVideoExportStudio(item.filePath);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onReAnnotateItem={async (item) => {
          try {
            await reEditHistoryItem(item.id);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onEditPhotoItem={async (item) => {
          try {
            await openHistoryItemInPhotoEditor(item.id);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onDeleteItem={async (item) => {
          await deleteHistoryItem(item.id);
          history = await listHistory();
          notify('已删除记录');
        }}
        onDeleteItemsBatch={async (ids) => {
          try {
            const removed = await deleteHistoryItemsBatch(ids);
            history = await listHistory();
            notify(`已批量删除 ${removed} 条历史记录`);
            return true;
          } catch (err) {
            notify(`批量删除失败：${errText(err)}`);
            return false;
          }
        }}
        onClearAll={async () => {
          try {
            const n = await clearAllHistory();
            history = await listHistory();
            const kept = history.length;
            notify(kept > 0 ? `已清理 ${n} 条历史记录，保留 ${kept} 条收藏` : `已清理 ${n} 条历史记录`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onToggleStar={async (item) => {
          try {
            const updated = await toggleHistoryItemStarred(item.id, !item.starred);
            history = history.map((h) => (h.id === updated.id ? updated : h));
            notify(updated.starred ? '已收藏，自动清理和清空历史都会保留它' : '已取消收藏');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onRenameItem={async (item, title) => {
          try {
            const updated = await renameHistoryItem(item.id, title);
            history = history.map((h) => (h.id === updated.id ? updated : h));
            return true;
          } catch (err) {
            notify(`重命名失败：${errText(err)}`);
            return false;
          }
        }}
        onRevealItem={async (item) => {
          try {
            await revealHistoryItemInFolder(item.id);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onExportItems={async (ids) => {
          const dir = await handlePickStorageDirectory('选择导出文件夹');
          if (!dir) return false;
          try {
            const res = await exportHistoryItemsToFolder(ids, dir);
            notify(
              res.failed > 0
                ? `已导出 ${res.exported} 个文件，${res.failed} 个原文件已不存在`
                : `已导出 ${res.exported} 个文件到 ${res.targetDir}`
            );
            return true;
          } catch (err) {
            notify(`导出失败：${errText(err)}`);
            return false;
          }
        }}
        onMultiStitch={handleMultiStitch}
        onExportPdf={handleExportPdf}
        onSearchHistory={handleSearchHistory}
        onBatchIndexOcr={handleBatchIndexOcr}
        onExportGuide={handleExportOperationGuide}
        onStartSopRecording={handleStartSopRecording}
        onDockItems={async (selected) => {
          try {
            for (const it of selected) {
              await addItemToSplitDock({ sourceKind: 'history', sourceId: it.id });
            }
            notify(`已将 ${selected.length} 张截图加入侧边分屏停靠栏`);
          } catch (err) {
            notify(errText(err));
          }
        }}
        onCompareItems={async (selected) => {
          try {
            await openSplitCompare({
              leftSourceKind: 'history',
              leftSourceId: selected[0]?.id ?? null,
              rightSourceKind: selected[1] ? 'history' : null,
              rightSourceId: selected[1]?.id ?? null,
              mode: 'curtain',
            });
          } catch (err) {
            notify(errText(err));
          }
        }}
        {pendingSopGuide}
        onOpenProTab={() => (activeTab = 'pro')}
      />
      {/if}
    {:else if activeTab === 'settings'}
      {#if LoadedSettingsTab}
        <LoadedSettingsTab
        {settings}
        isPro={entitlement.isPro}
        {ffmpegStatus}
        {ffmpegGuide}
        {downloadingFfmpeg}
        {ffmpegDownloadProgress}
        {ocrEngineStatus}
        {downloadingPpocr}
        {ocrDownloadProgress}
        {hotkeyReports}
        {audioInputDevices}
        {refreshingAudioDevices}
        {installingFfmpeg}
        {detectingFfmpeg}
        {checkingUpdate}
        {installingUpdate}
        {savingUploadConfig}
        {testingUploadConfig}
        {storageOverview}
        {savingStorageLocations}
        {syncingCloudNas}
        {pullingCloudClipboard}
        {savingTranslationConfig}
        {testingTranslationConfig}
        {updateResult}
        onUpdateSettings={handleUpdateSettings}
        onUpdateHotkey={handleUpdateHotkey}
        onRebindHotkeys={handleRebindHotkeys}
        onResetHotkeys={handleResetHotkeys}
        onRefreshAudioDevices={handleRefreshAudioDevices}
        onInstallFfmpeg={handleInstallFfmpeg}
        onDownloadOfficialFfmpeg={handleDownloadOfficialFfmpeg}
        onCancelFfmpegDownload={handleCancelFfmpegDownload}
        onDetectSystemFfmpeg={handleDetectSystemFfmpeg}
        onEnableSystemFfmpeg={handleEnableSystemFfmpeg}
        onPickFfmpegBinary={pickLocalExecutablePath}
        onUninstallFfmpeg={handleUninstallFfmpeg}
        onDownloadPpocr={handleDownloadPpocr}
        onImportPpocrZip={handleImportPpocrZip}
        onUninstallPpocr={handleUninstallPpocr}
        onSaveStorageLocations={handleSaveStorageLocations}
        onPickStorageDirectory={handlePickStorageDirectory}
        onOpenStorageDirectory={handleOpenStorageDirectory}
        onSaveUploadConfig={handleSaveUploadConfig}
        onTestUploadConfig={handleTestUploadConfig}
        onSyncCloudNas={handleSyncCloudNas}
        onPullCloudClipboard={handlePullCloudClipboard}
        onSaveTranslationConfig={handleSaveTranslationConfig}
        onTestTranslationConfig={handleTestTranslationConfig}
        onCheckUpdate={handleCheckUpdate}
        onInstallUpdate={handleInstallUpdate}
        onReplayOnboarding={() => (showOnboarding = true)}
        onCopyDiagnostics={async () => {
          try {
            await copySupportDiagnostics();
            notify('已复制脱敏诊断报告到剪贴板');
          } catch (err) {
            notify(errText(err));
          }
        }}
        onDiagnosticEmailFeedback={handleDiagnosticEmailFeedback}
        onOpenFeedback={() => (showFeedbackModal = true)}
        onWithdrawConsent={async () => {
          await withdrawPrivacyConsent();
          consent = await getPrivacyConsent();
        }}
        onOpenLegalDoc={(tab) => (activeLegalDoc = tab)}
        onOpenUrl={openExternalUrl}
      />
      {/if}
    {:else}
      {#if LoadedProMembershipTab}
        <LoadedProMembershipTab
        {entitlement}
        metrics={funnelMetrics}
        {accountProfile}
        {accountSnapshot}
        activating={activatingLicense}
        {syncingAccount}
        {loggingInAccount}
        {refreshingLease}
        onStartTrial={handleStartTrial}
        onActivateLicense={handleActivateLicense}
        onActivateLicenseOnline={handleActivateLicenseOnline}
        onDeactivateLicense={handleDeactivateLicense}
        onLoginAccount={handleLoginAccount}
        onLoginAccountDirect={handleLoginAccountDirect}
        onRegisterAccountDirect={handleRegisterAccountDirect}
        openLoginModalSignal={loginModalSignal}
        {focusLicenseSignal}
        onCancelLoginAccount={handleCancelLoginAccount}
        onLogoutAccount={handleLogoutAccount}
        onSyncAccount={handleSyncAccount}
        onClaimLicenseCode={handleClaimLicenseCode}
        onUnbindDevice={handleUnbindDevice}
        onRefreshLease={handleRefreshLease}
        onCreateInAppOrder={createInAppOrder}
        onPollInAppOrderStatus={pollInAppOrderStatus}
        onGetDeviceRequestCode={getDeviceRequestCode}
        onCopyText={copyTextToClipboard}
        onOrderPaidUnlocked={async (res) => {
          entitlement = res.entitlement;
          funnelMetrics = await getLocalFunnelMetrics();
          notify('🎉 支付已确认，专业版已自动解锁！');
        }}
        onOpenLegalDoc={(tab) => (activeLegalDoc = tab)}
        onOpenUrl={openExternalUrl}
      />
      {:else}
        <div class="card tab-loading-card" role="status" aria-live="polite">
          <span>{tabChunkErrors[activeTab] ?? '正在加载功能模块…'}</span>
          {#if tabChunkErrors[activeTab]}
            <button type="button" class="btn btn-sm btn-primary" aria-label="重新加载当前功能模块" onclick={() => loadHeavyTabChunk(activeTab)}>重试加载</button>
          {/if}
        </div>
      {/if}
    {/if}
  </main>
</div>

{#if showStagingShelf}
  <aside class="shelf-drawer card" aria-label="跨模块中转暂存篮">
    <div class="shelf-head">
      <div>
        <strong class="shelf-heading">
          <Icon name="inbox" size={15} />
          跨模块中转暂存篮 ({stagingShelf.length})
        </strong>
        <span class="shelf-sub">汇集截图、录屏与剪贴板文本，统一批量上传图床、复制路径或生成图文手册</span>
      </div>
      <div class="shelf-head-actions">
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={stagingShelf.length === 0}
          aria-label="合并复制暂存篮中的全部文本"
          onclick={handleShelfCopyAllTexts}
        >
          <Icon name="clipboard" size={13} />
          合并文本
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={stagingShelf.length === 0}
          aria-label="复制暂存篮中全部素材的本地文件路径"
          onclick={handleShelfCopyFilePaths}
        >
          <Icon name="folder" size={13} />
          复制路径
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={stagingShelf.length === 0}
          aria-label="将暂存篮素材送入侧边分屏停靠栏"
          onclick={handleShelfSendToSplitDock}
        >
          <Icon name="split" size={13} />
          送入分屏栏
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={!stagingShelf.some((s) => s.kind === 'image')}
          aria-label="将暂存篮中的图片送入双图分屏对比"
          onclick={handleShelfCompareImages}
        >
          <Icon name="compare" size={13} />
          双图对比
        </button>
        <button
          type="button"
          class="btn btn-sm btn-soft"
          disabled={shelfUploading || stagingShelf.length === 0}
          aria-label="批量上传暂存篮中的截图到图床并复制全部链接"
          onclick={handleShelfBatchUpload}
        >
          <Icon name={shelfUploading ? 'loader' : 'cloud'} size={13} />
          {shelfUploading ? '上传中…' : '批量上传图床'}
        </button>
        <button
          type="button"
          class="btn btn-sm btn-primary"
          disabled={exportingGuide || stagingShelf.length === 0}
          aria-label="将暂存篮中的截图一键导出为图文操作手册"
          onclick={handleShelfExportSop}
        >
          <Icon name="book-open" size={13} />
          一键生成 SOP
        </button>
        <button
          type="button"
          class="btn btn-sm btn-danger"
          disabled={stagingShelf.length === 0}
          aria-label={clearShelfArmed ? '再次点击确认清空跨模块中转暂存篮' : '清空跨模块中转暂存篮'}
          onclick={async () => {
            if (!clearShelfArmed) {
              armClearShelf();
              return;
            }
            disarmClearShelf();
            stagingShelf = await clearStagingShelf();
            notify('已清空跨模块中转暂存篮');
          }}
        >
          {clearShelfArmed ? '确认清空？' : '清空'}
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="收起中转暂存篮抽屉"
          onclick={() => (showStagingShelf = false)}
        >
          <Icon name="x" size={13} />
        </button>
      </div>
    </div>

    {#if stagingShelf.length === 0}
      <p class="shelf-empty">
        暂存篮为空：可在「历史记录」「剪贴板管理」或「视频工作台」点击「暂存」随时汇集素材。
      </p>
    {:else}
      <div class="shelf-items">
        {#each stagingShelf as it (it.id)}
          <div class="shelf-card">
            {#if it.frameId}
              <img
                src={thumbUrl(it.frameId)}
                alt={it.title}
                class="shelf-thumb"
                loading="lazy"
                decoding="async"
              />
            {:else}
              <div class="shelf-icon">
                <Icon name={it.kind === 'video' ? 'video' : 'clipboard'} size={15} />
              </div>
            {/if}
            <div class="shelf-meta">
              <div class="shelf-title" data-i18n-skip title={it.title}>{it.title}</div>
              <div class="shelf-kind mono">{it.kind}</div>
            </div>
            <button
              type="button"
              class="shelf-del"
              aria-label={`从暂存篮移除 ${it.title}`}
              onclick={async () => {
                stagingShelf = await removeFromStagingShelf(it.id);
              }}
            >
              <Icon name="x" size={12} />
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </aside>
{/if}

{#if startupUpdateNotice}
  <aside
    class="ps-update-toast card"
    role="status"
    aria-live="polite"
    aria-label="瞬贴 PinShot 新版本更新提示"
  >
    <div class="ps-update-head">
      <div class="ps-update-title-wrap">
        <strong>瞬贴 PinShot v{startupUpdateNotice.latestVersion} 已发布</strong>
        <span class="ps-update-sub">当前版本 v{startupUpdateNotice.currentVersion}</span>
      </div>
      <button
        type="button"
        class="ps-update-close"
        aria-label="关闭新版本更新提示"
        onclick={() => (startupUpdateNotice = null)}
      >
        ✕
      </button>
    </div>
    <div class="ps-update-actions">
      <button
        type="button"
        class="btn btn-sm btn-primary"
        disabled={installingUpdate}
        aria-label="一键自动更新瞬贴 PinShot 到最新版本"
        onclick={() => {
          startupUpdateNotice = null;
          void handleInstallUpdate();
        }}
      >
        {installingUpdate ? '更新中…' : '一键自动更新'}
      </button>
      {#if startupUpdateNotice.assetUrl || startupUpdateNotice.releaseUrl}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="下载瞬贴 PinShot 最新安装包"
          onclick={() => {
            const target = startupUpdateNotice?.assetUrl || startupUpdateNotice?.releaseUrl || LANDING_PAGE_URL;
            startupUpdateNotice = null;
            void openExternalUrl(target);
          }}
        >
          下载安装包
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-sm btn-secondary"
        aria-label="查看瞬贴 PinShot 新版本详情与更新日志"
        onclick={handleOpenUpdateDetails}
      >
        详情
      </button>
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        aria-label="跳过此版本更新提示"
        onclick={() => {
          if (startupUpdateNotice) void handleSkipStartupUpdate(startupUpdateNotice.latestVersion);
        }}
      >
        跳过此版本
      </button>
    </div>
  </aside>
{/if}

{#if toastMessage}
  <div class="toast hud-glass" role="status" aria-live="polite">{toastMessage}</div>
{/if}

{#if showStudioRecorder && LoadedStudioRecorderModal}
  <LoadedStudioRecorderModal
    {settings}
    {displays}
    {audioInputDevices}
    initialTargetKind={studioRecorderInitialTarget}
    onClose={() => (showStudioRecorder = false)}
    onStartRecording={async (cfg: RecordingConfig) => {
      try {
        await startScreenRecording(cfg);
      } catch (err) {
        notify(errText(err));
        throw err;
      }
    }}
    onStartRegionSelect={async (dispId?: number) => {
      try {
        await startCapture('record_region', dispId);
      } catch (err) {
        notify(errText(err));
        throw err;
      }
    }}
    onSaveDefaults={async (partial) => {
      try {
        settings = await saveAppSettings({ ...settings, ...partial });
      } catch {
        // Non-fatal
      }
    }}
  />
{/if}

{#if showShortcutSheet}
  <ShortcutSheetModal hotkeys={settings.hotkeys} onClose={() => (showShortcutSheet = false)} />
{/if}

{#if showFeedbackModal}
  <FeedbackModal
    {accountProfile}
    platformName={permissions.platformName}
    onClose={() => (showFeedbackModal = false)}
    onOpenLogin={() => {
      showFeedbackModal = false;
      showQuickLoginModal = true;
    }}
    onCopyDiagnostics={async () => {
      try {
        await copySupportDiagnostics();
        notify('已复制脱敏诊断报告到剪贴板');
      } catch (err) {
        notify(errText(err));
      }
    }}
    onAccountDeleted={async () => {
      accountProfile = await getFwptAccountProfile().catch(() => ({
        loggedIn: false,
        sub: '',
        name: '',
        email: '',
        role: '',
        expiresAt: 0,
      }));
      entitlement = await getEntitlementStatus().catch(() => entitlement);
      accountSnapshot = null;
      feedbackUnreadCount = 0;
    }}
    onUnreadChange={(n) => (feedbackUnreadCount = n)}
    onNotify={notify}
  />
{/if}

<AccountLoginModal
  open={showQuickLoginModal}
  onClose={() => (showQuickLoginModal = false)}
  onLoginSubmit={handleLoginAccountDirect}
  onRegisterSubmit={handleRegisterAccountDirect}
/>

{#if consent.accepted && showOnboarding}
  <OnboardingModal
    onComplete={async (startTrialNow = false) => {
      showOnboarding = false;
      try {
        settings = await completeOnboarding(Boolean(startTrialNow));
        entitlement = await getEntitlementStatus();
        funnelMetrics = await getLocalFunnelMetrics();
        if (entitlement.tier === 'pro_trial') {
          notify(`已为您开启 ${TRIAL_DURATION_DAYS} 天全功能免费体验，全部专业功能已就绪！`);
        }
      } catch {
        // Non-fatal
      }
    }}
  />
{/if}

{#if consentLoaded && !consent.accepted}
  <PrivacyConsentModal
    onAccept={async () => {
      consent = await acceptPrivacyConsent();
      entitlement = await getEntitlementStatus();
      funnelMetrics = await getLocalFunnelMetrics();
      showOnboarding = !settings.onboardingCompleted;
      if (settings.autoCheckUpdates !== false) {
        scheduleStartupUpdateCheck();
      }
    }}
    onDecline={exitApplication}
    onOpenLegalDoc={(tab) => (activeLegalDoc = tab)}
  />
{/if}

{#if activeLegalDoc}
  <LegalDocModal
    initialTab={activeLegalDoc}
    onClose={() => (activeLegalDoc = null)}
  />
{/if}

<style>
  .shell {
    display: flex;
    width: 100%;
    height: 100%;
    background: var(--bg-canvas);
    color: var(--text-primary);
  }

  .sidebar {
    width: var(--sidebar-width);
    height: 100%;
    min-height: 0;
    flex-shrink: 0;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border-subtle);
    padding: 14px 11px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 2px 6px;
  }

  .brand-mark {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: linear-gradient(145deg, var(--brand-primary) 0%, #2563eb 100%);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.25),
      0 3px 8px rgba(20, 82, 217, 0.22);
    color: #ffffff;
    font-weight: 800;
    font-size: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .brand-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .brand-name {
    font-size: 14px;
    font-weight: 750;
    letter-spacing: -0.015em;
    line-height: 1.2;
  }

  .brand-sub-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .brand-ver {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .brand-tier {
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
  }

  .brand-tier.pro {
    background: var(--brand-soft);
    border-color: transparent;
    color: var(--brand-text);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .nav-item {
    height: 34px;
    padding: 0 11px;
    border-radius: 9px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    text-align: left;
    border: 1px solid transparent;
    flex-shrink: 0;
  }

  .nav-item:hover {
    background: color-mix(in srgb, var(--bg-card) 68%, transparent);
    color: var(--text-primary);
  }

  .nav-item.active {
    background: var(--bg-card);
    border-color: var(--border-subtle);
    color: var(--text-primary);
    font-weight: 650;
    box-shadow: var(--shadow-sm);
  }

  .nav-item.active .nav-icon {
    color: var(--brand-text);
  }

  .nav-icon {
    width: 18px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .nav-item:hover .nav-icon {
    color: var(--text-primary);
  }

  .nav-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nav-count {
    margin-left: auto;
    font-size: 10.5px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: var(--bg-input);
    color: var(--text-muted);
  }

  .nav-item.active .nav-count {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .sidebar-bottom {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .account-pill {
    width: 100%;
    padding: 7px 9px;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-sm);
    display: flex;
    align-items: center;
    gap: 9px;
    text-align: left;
  }

  .account-pill:hover {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .account-pill.logged-in {
    border-color: color-mix(in srgb, var(--status-success) 32%, var(--border-subtle));
  }

  .account-pill.logging-in {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .account-pill-avatar {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--bg-input);
    color: var(--text-secondary);
    font-weight: 700;
    font-size: 12.5px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .account-pill-avatar.ok {
    background: linear-gradient(135deg, var(--brand-primary), #3b82f6);
    color: #ffffff;
  }

  .account-pill-text {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .account-pill-name {
    font-size: 12px;
    font-weight: 650;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .account-pill-sub {
    font-size: 10.5px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .account-pill :global(.account-pill-chevron) {
    color: var(--text-muted);
  }

  .sidebar-utils {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .util-btn {
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    text-align: left;
  }

  .util-btn:hover {
    background: color-mix(in srgb, var(--bg-card) 72%, transparent);
    color: var(--text-primary);
  }

  .util-btn.has-items {
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .util-count {
    margin-left: auto;
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    color: var(--text-muted);
  }

  .util-btn.has-items .util-count {
    background: var(--brand-primary);
    color: #ffffff;
  }

  .full {
    width: 100%;
  }

  .upgrade-box {
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-sm);
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }

  .upgrade-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 700;
  }

  .upgrade-box p {
    margin: 0;
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .content {
    flex: 1;
    height: 100%;
    overflow-y: auto;
    padding: 22px 28px 32px;
  }

  .media-hub-host {
    width: 100%;
    height: 100%;
    min-height: 540px;
    display: flex;
    flex-direction: column;
  }

  .tab-loading-card {
    margin: 24px auto;
    max-width: 480px;
    padding: 20px 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .media-hub-host.is-inactive {
    position: fixed;
    left: -99999px;
    top: -99999px;
    width: 1px;
    height: 1px;
    min-height: 0;
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
    visibility: hidden;
    z-index: -1;
  }

  .nav-count.pip-live {
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 700;
  }

  .launchpad {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  .btn-kbd {
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.18);
    color: var(--text-on-brand);
    border: 1px solid rgba(255, 255, 255, 0.22);
  }

  .banner-lead {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
    flex: 1;
  }

  .banner-icon {
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    background: var(--brand-primary);
    color: var(--text-on-brand);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .banner-icon.subtle {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .rating-banner {
    padding: 11px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    background: var(--bg-card);
    border-color: var(--border-subtle);
  }

  .rating-copy {
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }

  .rating-copy strong {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--text-primary);
  }

  .rating-copy span {
    font-size: 12px;
    color: var(--text-muted);
  }

  .hero-title-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .trial-pill {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .trial-banner {
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    border-color: color-mix(in srgb, var(--brand-primary) 30%, var(--border-subtle));
    background: var(--brand-soft);
  }

  .trial-banner-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .trial-banner-text strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .trial-banner-text span {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .trial-active-box {
    border-color: color-mix(in srgb, var(--brand-primary) 38%, var(--border-subtle));
  }

  .refresh-disp-btn {
    margin-left: auto;
    flex-shrink: 0;
  }

  .rating-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .context-strip {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .drop-zone {
    padding: 10px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 1px dashed var(--border-strong);
    background: var(--bg-surface-subtle);
    border-radius: var(--radius-md);
    box-shadow: none;
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .drop-zone:hover,
  .drop-zone.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .drop-icon-tile {
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .drop-text {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
  }

  .drop-text strong {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--text-primary);
  }

  .drop-text span {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .display-bar {
    padding: 8px 12px;
    display: flex;
    align-items: center;
    gap: 10px;
    overflow-x: auto;
    border-radius: var(--radius-md);
  }

  .bar-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .display-pills {
    display: flex;
    gap: 5px;
  }

  .pill {
    height: 26px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    background: var(--bg-input);
    color: var(--text-secondary);
    border: 1px solid transparent;
  }

  .pill:hover:not(.active) {
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .pill.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-weight: 600;
  }

  .launch-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .primary-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(195px, 1fr));
    gap: 12px;
  }

  .studio-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 11px;
  }

  .quick-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(236px, 1fr));
    gap: 9px;
  }

  @media (max-width: 980px) {
    .primary-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .studio-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  .launch-card {
    padding: 14px 15px;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 7px;
    border-radius: var(--radius-lg);
  }

  .launch-card-primary.is-hero {
    border-color: color-mix(in srgb, var(--brand-primary) 34%, var(--border-subtle));
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--brand-primary) 5%, var(--bg-card)) 0%,
      var(--bg-card) 100%
    );
  }

  .launch-card:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--brand-primary) 42%, var(--border-subtle));
    background: var(--bg-card-hover);
    box-shadow: var(--shadow-md);
    transform: translateY(-1px);
  }

  .quick-tile.is-disabled {
    opacity: 0.54;
    cursor: not-allowed;
  }

  .lc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .lc-icon-tile {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    color: var(--brand-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .lc-icon-tile.hero-tile {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    box-shadow: 0 3px 10px color-mix(in srgb, var(--brand-primary) 26%, transparent);
  }

  .lc-icon-tile.pro-tile {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .lc-badges {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .lc-title {
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text-primary);
  }

  .lc-desc {
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.45;
  }

  .quick-tile {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    text-align: left;
    display: flex;
    align-items: center;
    gap: 10px;
    box-shadow: none;
  }

  .quick-tile:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--brand-primary) 38%, var(--border-subtle));
    background: var(--bg-card-hover);
    box-shadow: var(--shadow-sm);
  }

  .qt-icon {
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .quick-tile:hover:not(:disabled) .qt-icon {
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .qt-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .qt-title {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .qt-sub {
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub-panel {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sub-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .swatch-tools {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .seg-mini {
    display: inline-flex;
    padding: 2px;
    border-radius: 6px;
    background: var(--bg-input);
  }

  .seg-mini-btn {
    height: 22px;
    padding: 0 7px;
    border-radius: 4px;
    font-size: 10.5px;
    color: var(--text-secondary);
  }

  .seg-mini-btn.active {
    background: var(--brand-primary);
    color: #ffffff;
    font-weight: 700;
  }

  .muted-note {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .swatches-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }

  .swatch-pill {
    display: inline-flex;
    align-items: center;
    border-radius: 7px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }

  .swatch-pill.selected,
  .swatch-pill:hover {
    border-color: var(--brand-primary);
  }

  .swatch-tile {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    background: transparent;
  }

  .swatch-del {
    padding: 5px 6px;
    font-size: 10px;
    color: var(--text-muted);
    border-left: 1px solid var(--border-subtle);
  }

  .swatch-del:hover {
    color: var(--status-danger);
    background: var(--status-danger-bg);
  }

  .swatch-detail {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .detail-top {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
  }

  .detail-preview {
    width: 78px;
    height: 52px;
    border-radius: 8px;
    border: 1px solid rgba(0, 0, 0, 0.14);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 11.5px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .detail-meta {
    flex: 1;
    min-width: 240px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .wcag-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    font-size: 11px;
  }

  .wcag-chip {
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
  }

  .wcag-chip.pass {
    background: var(--status-success-bg);
    color: var(--status-success);
    border-color: transparent;
    font-weight: 700;
  }

  .format-chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .scale-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  .scale-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .scale-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 7px;
    border-radius: 6px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 11px;
    color: var(--text-primary);
  }

  .scale-chip:hover {
    border-color: var(--brand-primary);
  }

  .scale-dot {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid rgba(0, 0, 0, 0.16);
  }

  .tile-color {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    border: 1px solid rgba(0, 0, 0, 0.16);
  }

  .tile-code {
    font-size: 11px;
    color: var(--text-primary);
  }

  .qr-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .qr-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 11px;
    border-radius: 8px;
    background: var(--bg-input);
    flex-wrap: wrap;
  }

  .qr-val {
    font-size: 12px;
    color: var(--text-primary);
    word-break: break-all;
  }

  .qr-btns {
    display: flex;
    gap: 6px;
  }

  .health-grid {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }

  .health-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: 7px;
    background: var(--bg-input);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: var(--status-warning);
  }

  .dot.ok {
    background: var(--status-success);
  }

  .toast {
    position: fixed;
    bottom: 20px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 100;
    padding: 8px 16px;
    border-radius: var(--radius-pill);
    font-size: 12.5px;
    font-weight: 600;
  }

  .shelf-drawer {
    position: fixed;
    inset-inline-start: calc(var(--sidebar-width) + 16px);
    inset-inline-end: 20px;
    bottom: 16px;
    z-index: 65;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    box-shadow: var(--shadow-lg);
    border-color: color-mix(in srgb, var(--brand-primary) 34%, var(--border-subtle));
  }

  .shelf-heading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .shelf-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .shelf-sub {
    display: block;
    font-size: 11.5px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .shelf-head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .shelf-empty {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .shelf-items {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 2px;
  }

  .shelf-card {
    flex: 0 0 auto;
    width: 190px;
    padding: 6px 8px;
    border-radius: 8px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .shelf-thumb {
    width: 44px;
    height: 32px;
    object-fit: cover;
    border-radius: 4px;
    flex-shrink: 0;
  }

  .shelf-icon {
    width: 44px;
    height: 32px;
    border-radius: 4px;
    background: var(--bg-card);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .shelf-meta {
    min-width: 0;
    flex: 1;
  }

  .shelf-title {
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .shelf-kind {
    font-size: 10px;
    color: var(--text-muted);
    text-transform: uppercase;
  }

  .shelf-del {
    color: var(--text-muted);
    font-size: 11px;
    padding: 2px 4px;
  }

  .shelf-del:hover {
    color: var(--status-danger);
  }

  .ps-update-toast {
    position: fixed;
    inset-inline-end: 18px;
    bottom: 18px;
    z-index: 90;
    width: 348px;
    max-width: calc(100vw - 32px);
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--bg-elevated, var(--bg-card));
    border: 1px solid var(--border-strong, rgba(59, 130, 246, 0.35));
    box-shadow: var(--shadow-lg, 0 14px 36px rgba(15, 23, 42, 0.24));
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ps-update-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .ps-update-title-wrap {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .ps-update-title-wrap strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .ps-update-sub {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .ps-update-close {
    border: none;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 13px;
    padding: 2px 5px;
    border-radius: 6px;
    line-height: 1;
  }

  .ps-update-close:hover {
    background: var(--bg-input);
    color: var(--text-primary);
  }

  .ps-update-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
</style>
