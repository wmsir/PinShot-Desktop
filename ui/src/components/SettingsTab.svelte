<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import PhotoFileAssocModal from './PhotoFileAssocModal.svelte';
  import { formatShortcutForDisplay, keyboardEventToShortcut } from '../lib/hotkeyRecorder';
  import { suspendGlobalHotkeys } from '../lib/api';
  import { SUPPORTED_LOCALES, localeStore, setLocale, type LocaleCode } from '../lib/i18n';
  import type { LegalDocTab } from '../lib/legalDocs';
  import { formatUpdateSummary } from '../lib/studioHelpers';
  import { preferredScrollBehavior } from '../lib/uiUtils';
  import {
    APP_DISPLAY_NAME,
    APP_IDENTIFIER,
    APP_VERSION,
    CLOUD_NAS_PRESETS,
    DEVELOPER_ENTITY_ICP,
    LANDING_PAGE_URL,
    SUPPORT_EMAIL,
    createDefaultFfmpegDownloadGuide,
    createDefaultImageUploadConfig,
    createDefaultOcrEngineStatus,
    createDefaultSplitDockConfig,
    createDefaultStorageLocationsConfig,
    createDefaultStorageOverviewStatus,
    createDefaultTranslationConfig,
    formatFileSize,
    previewFilenameTemplate,
    type AppSettings,
    type AudioInputDeviceInfo,
    type CloudNasPreset,
    type ColorCopyFormat,
    type DetectedStorageTarget,
    type FfmpegDownloadGuide,
    type FfmpegDownloadProgress,
    type FfmpegPluginStatus,
    type HotkeyAction,
    type HotkeyBinding,
    type HotkeyRegistrationReport,
    type ImageExportFormat,
    type ImageUploadConfig,
    type ImageUploadProvider,
    type OcrEngineDownloadProgress,
    type OcrEngineMode,
    type OcrEngineStatus,
    type QuickAccessCorner,
    type RecordingMode,
    type SplitDockConfig,
    type SplitDockEdge,
    type StorageLocationsConfig,
    type StorageOverviewStatus,
    type ThemeMode,
    type TranslationConfig,
    type TranslationProvider,
    type TrayLeftClickAction,
    type UpdateCheckResult,
    type UploadLinkFormat,
    type VideoCodecPreset,
    type VideoQualityPreset,
  } from '../lib/types';

  interface Props {
    settings: AppSettings;
    isPro?: boolean;
    ffmpegStatus: FfmpegPluginStatus;
    ffmpegGuide?: FfmpegDownloadGuide;
    downloadingFfmpeg?: boolean;
    ffmpegDownloadProgress?: FfmpegDownloadProgress | null;
    ocrEngineStatus?: OcrEngineStatus;
    downloadingPpocr?: boolean;
    ocrDownloadProgress?: OcrEngineDownloadProgress | null;
    hotkeyReports?: HotkeyRegistrationReport[];
    audioInputDevices?: AudioInputDeviceInfo[];
    refreshingAudioDevices?: boolean;
    installingFfmpeg?: boolean;
    detectingFfmpeg?: boolean;
    checkingUpdate?: boolean;
    installingUpdate?: boolean;
    savingUploadConfig?: boolean;
    testingUploadConfig?: boolean;
    storageOverview?: StorageOverviewStatus;
    savingStorageLocations?: boolean;
    syncingCloudNas?: boolean;
    pullingCloudClipboard?: boolean;
    savingTranslationConfig?: boolean;
    testingTranslationConfig?: boolean;
    updateResult?: UpdateCheckResult | null;
    onUpdateSettings: (next: AppSettings) => void;
    onUpdateHotkey: (action: HotkeyAction, shortcut: string, enabled: boolean) => void;
    onRebindHotkeys?: (bindings: HotkeyBinding[]) => void;
    onResetHotkeys: () => void;
    onRefreshAudioDevices?: () => void;
    onInstallFfmpeg: (source: string, expectedSha256: string) => void;
    onDownloadOfficialFfmpeg?: () => void;
    onCancelFfmpegDownload?: () => void;
    onDetectSystemFfmpeg?: () => void;
    onEnableSystemFfmpeg?: (path: string) => void;
    onPickFfmpegBinary?: () => Promise<string | null>;
    onUninstallFfmpeg: () => void;
    onDownloadPpocr?: () => void;
    onImportPpocrZip?: () => void;
    onUninstallPpocr?: () => void;
    onSaveStorageLocations?: (
      locations: StorageLocationsConfig,
      migrateExisting: boolean
    ) => Promise<boolean> | void;
    onPickStorageDirectory?: (title: string, defaultPath?: string) => Promise<string | null>;
    onOpenStorageDirectory?: (
      target: 'images' | 'videos' | 'clipboard' | 'root' | 'appdata'
    ) => Promise<void> | void;
    onSaveUploadConfig?: (
      config: ImageUploadConfig,
      secret?: string | null,
      clearSecret?: boolean
    ) => Promise<boolean> | void;
    onTestUploadConfig?: () => Promise<void> | void;
    onSyncCloudNas?: (scope?: 'all' | 'images' | 'videos' | 'clipboard') => Promise<void> | void;
    onPullCloudClipboard?: () => Promise<void> | void;
    onSaveTranslationConfig?: (
      config: TranslationConfig,
      secret?: string | null,
      clearSecret?: boolean
    ) => Promise<boolean> | void;
    onTestTranslationConfig?: (
      config: TranslationConfig,
      secretOverride?: string | null
    ) => Promise<void> | void;
    onCheckUpdate: () => void;
    onInstallUpdate?: () => void;
    onReplayOnboarding: () => void;
    onCopyDiagnostics: () => void;
    onDiagnosticEmailFeedback?: () => void;
    onOpenFeedback?: () => void;
    onWithdrawConsent: () => void;
    onOpenLegalDoc: (tab: LegalDocTab) => void;
    onOpenUrl: (url: string) => void;
  }

  let {
    settings,
    isPro = false,
    ffmpegStatus,
    ffmpegGuide = createDefaultFfmpegDownloadGuide(),
    downloadingFfmpeg = false,
    ffmpegDownloadProgress = null,
    ocrEngineStatus = createDefaultOcrEngineStatus(),
    downloadingPpocr = false,
    ocrDownloadProgress = null,
    hotkeyReports = [],
    audioInputDevices = [],
    refreshingAudioDevices = false,
    installingFfmpeg = false,
    detectingFfmpeg = false,
    checkingUpdate = false,
    installingUpdate = false,
    savingUploadConfig = false,
    testingUploadConfig = false,
    storageOverview = createDefaultStorageOverviewStatus(),
    savingStorageLocations = false,
    syncingCloudNas = false,
    pullingCloudClipboard = false,
    savingTranslationConfig = false,
    testingTranslationConfig = false,
    updateResult = null,
    onUpdateSettings,
    onUpdateHotkey,
    onRebindHotkeys,
    onResetHotkeys,
    onRefreshAudioDevices,
    onInstallFfmpeg,
    onDownloadOfficialFfmpeg,
    onCancelFfmpegDownload,
    onDetectSystemFfmpeg,
    onEnableSystemFfmpeg,
    onPickFfmpegBinary,
    onUninstallFfmpeg,
    onDownloadPpocr,
    onImportPpocrZip,
    onUninstallPpocr,
    onSaveStorageLocations,
    onPickStorageDirectory,
    onOpenStorageDirectory,
    onSaveUploadConfig,
    onTestUploadConfig,
    onSyncCloudNas,
    onPullCloudClipboard,
    onSaveTranslationConfig,
    onTestTranslationConfig,
    onCheckUpdate,
    onInstallUpdate,
    onReplayOnboarding,
    onCopyDiagnostics,
    onDiagnosticEmailFeedback,
    onOpenFeedback,
    onWithdrawConsent,
    onOpenLegalDoc,
    onOpenUrl,
  }: Props = $props();

  let editingHotkeyAction = $state<HotkeyAction | null>(null);
  let editingShortcutDraft = $state('');
  let recordingKeyHint = $state('');
  let hotkeyInputEl = $state<HTMLInputElement | null>(null);
  let ffmpegSourceInput = $state('');
  let ffmpegSha256Input = $state('');
  let showWithdrawConfirm = $state(false);
  let showFileAssocModal = $state(false);
  let fileAssocBanner = $state('');

  // Local text drafts so typing filenameTemplate / licenseServerUrl does not spam saveAppSettings IPC per keystroke
  let filenameTemplateDraft = $state('');
  let lastSyncedFilenameTemplate: string | null = null;
  let pendingFilenameTemplate: string | null = null;
  let licenseServerUrlDraft = $state('');
  let lastSyncedLicenseServerUrl: string | null = null;
  let pendingLicenseServerUrl: string | null = null;

  // Release PinShot's own global shortcuts while recording so pressing an existing combination
  // (e.g. the capture hotkey) is captured into the field instead of starting a screenshot.
  const isRecordingHotkey = $derived(editingHotkeyAction !== null);
  $effect(() => {
    if (!isRecordingHotkey) return;
    void suspendGlobalHotkeys(true).catch(() => {});
    return () => {
      void suspendGlobalHotkeys(false).catch(() => {});
    };
  });

  $effect(() => {
    if (!editingHotkeyAction) return;
    const raf = requestAnimationFrame(() => {
      hotkeyInputEl?.focus();
    });
    return () => cancelAnimationFrame(raf);
  });

  $effect(() => {
    if (settings.filenameTemplate !== lastSyncedFilenameTemplate) {
      lastSyncedFilenameTemplate = settings.filenameTemplate;
      filenameTemplateDraft = settings.filenameTemplate;
      pendingFilenameTemplate = null;
    }
    if (settings.licenseServerUrl !== lastSyncedLicenseServerUrl) {
      lastSyncedLicenseServerUrl = settings.licenseServerUrl;
      licenseServerUrlDraft = settings.licenseServerUrl;
      pendingLicenseServerUrl = null;
    }
  });

  // Storage Locations local draft (Images / Videos / Clipboard — defaults to current exe sibling dir)
  let storageDraft = $state<StorageLocationsConfig>(createDefaultStorageLocationsConfig());
  let lastSyncedStorageKey = '';
  let migrateExistingData = $state(true);

  $effect(() => {
    const incoming = settings.storageLocations ?? createDefaultStorageLocationsConfig();
    const key = JSON.stringify(incoming);
    if (key !== lastSyncedStorageKey) {
      lastSyncedStorageKey = key;
      storageDraft = { ...incoming };
    }
  });

  function joinSubdirPath(root: string, sub: string): string {
    const cleaned = root.trim().replace(/[\\/]+$/, '');
    if (!cleaned) return '';
    const sep = cleaned.includes('\\') && !cleaned.includes('/') ? '\\' : '/';
    return `${cleaned}${sep}${sub}`;
  }

  function applyDetectedStorageTarget(target: DetectedStorageTarget): void {
    if (target.kind === 'exe_sibling') {
      storageDraft = { imagesDir: '', videosDir: '', clipboardDir: '' };
      return;
    }
    storageDraft = {
      imagesDir: joinSubdirPath(target.recommendedRoot, 'images'),
      videosDir: joinSubdirPath(target.recommendedRoot, 'videos'),
      clipboardDir: joinSubdirPath(target.recommendedRoot, 'clipboard'),
    };
  }

  async function handleBrowseStorageDir(
    field: 'imagesDir' | 'videosDir' | 'clipboardDir',
    title: string,
    fallbackDir: string
  ): Promise<void> {
    if (!onPickStorageDirectory) return;
    const picked = await onPickStorageDirectory(title, storageDraft[field].trim() || fallbackDir);
    if (picked) {
      storageDraft = { ...storageDraft, [field]: picked };
    }
  }

  async function handleApplyStorageLocations(): Promise<void> {
    if (!onSaveStorageLocations) return;
    await onSaveStorageLocations(
      {
        imagesDir: storageDraft.imagesDir.trim(),
        videosDir: storageDraft.videosDir.trim(),
        clipboardDir: storageDraft.clipboardDir.trim(),
      },
      migrateExistingData
    );
  }

  // Cloud Drive & NAS Remote Sync / Image Host local draft (secret kept out of settings.json, saved directly to OS keyring)
  let uploadDraft = $state<ImageUploadConfig>(createDefaultImageUploadConfig());
  let uploadSecretInput = $state('');
  let lastSyncedUploadKey = '';
  let activePresetCategory = $state<'nas' | 'cloud_drive' | 'object_storage'>('nas');

  const PRESET_CATEGORIES: Array<{
    id: 'nas' | 'cloud_drive' | 'object_storage';
    label: string;
  }> = [
    { id: 'nas', label: 'NAS 私有云' },
    { id: 'cloud_drive', label: '主流云盘账号' },
    { id: 'object_storage', label: '对象存储' },
  ];

  const activeCloudPreset = $derived(
    CLOUD_NAS_PRESETS.find((p) => p.id === (uploadDraft.presetId ?? '')) ?? null
  );

  const visibleCloudPresets = $derived(
    CLOUD_NAS_PRESETS.filter((p) => p.category === activePresetCategory)
  );

  $effect(() => {
    const incoming = settings.imageUpload ?? createDefaultImageUploadConfig();
    const key = JSON.stringify(incoming);
    if (key !== lastSyncedUploadKey) {
      lastSyncedUploadKey = key;
      uploadDraft = {
        ...createDefaultImageUploadConfig(),
        ...incoming,
      };
      const matched = CLOUD_NAS_PRESETS.find((p) => p.id === incoming.presetId);
      if (matched) {
        activePresetCategory = matched.category;
      }
    }
  });

  function applyCloudNasPreset(preset: CloudNasPreset): void {
    activePresetCategory = preset.category;
    uploadDraft = {
      ...uploadDraft,
      enabled: true,
      presetId: preset.id,
      provider: preset.provider,
      endpoint: preset.defaultEndpoint ?? uploadDraft.endpoint,
      region: preset.defaultRegion ?? uploadDraft.region,
      pathPrefix: preset.defaultPathPrefix,
      pathStyle: preset.defaultPathStyle,
      syncImages: uploadDraft.syncImages ?? true,
    };
  }

  async function handleSaveUpload(clearSecret = false): Promise<boolean> {
    if (!onSaveUploadConfig) return false;
    const provider =
      uploadDraft.enabled && uploadDraft.provider === 'none' ? 'webdav' : uploadDraft.provider;
    const nextCfg: ImageUploadConfig = { ...uploadDraft, provider };
    uploadDraft = nextCfg;
    const trimmedSecret = clearSecret ? null : uploadSecretInput.trim() || null;
    const ok = await onSaveUploadConfig(nextCfg, trimmedSecret, clearSecret);
    if (ok !== false) {
      uploadSecretInput = '';
      return true;
    }
    return false;
  }

  async function handleTestUpload(): Promise<void> {
    if (!onTestUploadConfig) return;
    if (onSaveUploadConfig) {
      const savedOk = await handleSaveUpload(false);
      if (!savedOk) return;
    }
    await onTestUploadConfig();
  }

  async function handleSyncNow(): Promise<void> {
    if (!onSyncCloudNas) return;
    if (onSaveUploadConfig) {
      const savedOk = await handleSaveUpload(false);
      if (!savedOk) return;
    }
    await onSyncCloudNas('all');
  }

  async function handlePullClipboardNow(): Promise<void> {
    if (!onPullCloudClipboard) return;
    if (onSaveUploadConfig) {
      const savedOk = await handleSaveUpload(false);
      if (!savedOk) return;
    }
    await onPullCloudClipboard();
  }

  // BYO Screen In-Place Translation local draft (API key stored strictly in OS Keyring)
  let translationDraft = $state<TranslationConfig>(createDefaultTranslationConfig());
  let translationSecretInput = $state('');
  let lastSyncedTranslationKey = '';

  $effect(() => {
    const incoming = settings.translationConfig ?? createDefaultTranslationConfig();
    const key = JSON.stringify(incoming);
    if (key !== lastSyncedTranslationKey) {
      lastSyncedTranslationKey = key;
      translationDraft = { ...incoming };
    }
  });

  const TRANSLATION_PROVIDERS: Array<{ id: TranslationProvider; label: string }> = [
    { id: 'openai_compatible', label: '本地 Ollama / OpenAI 兼容接口' },
    { id: 'deepl', label: 'DeepL API' },
  ];

  const TRANSLATION_PRESETS: Array<{
    id: string;
    label: string;
    provider: TranslationProvider;
    endpoint: string;
    model: string;
  }> = [
    {
      id: 'ollama',
      label: '本地 Ollama (零费用免 Key)',
      provider: 'openai_compatible',
      endpoint: 'http://127.0.0.1:11434/v1',
      model: 'qwen2.5:7b',
    },
    {
      id: 'deepseek',
      label: 'DeepSeek',
      provider: 'openai_compatible',
      endpoint: 'https://api.deepseek.com/v1',
      model: 'deepseek-chat',
    },
    {
      id: 'qwen',
      label: '通义千问 DashScope',
      provider: 'openai_compatible',
      endpoint: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
      model: 'qwen-plus',
    },
    {
      id: 'openai',
      label: 'OpenAI',
      provider: 'openai_compatible',
      endpoint: 'https://api.openai.com/v1',
      model: 'gpt-4o-mini',
    },
    {
      id: 'deepl',
      label: 'DeepL Free',
      provider: 'deepl',
      endpoint: 'https://api-free.deepl.com/v2/translate',
      model: '',
    },
  ];

  function applyTranslationPreset(preset: (typeof TRANSLATION_PRESETS)[number]): void {
    translationDraft = {
      ...translationDraft,
      enabled: true,
      provider: preset.provider,
      endpoint: preset.endpoint,
      model: preset.model,
    };
  }

  async function handleSaveTranslation(clearSecret = false): Promise<boolean> {
    if (!onSaveTranslationConfig) return false;
    const provider =
      translationDraft.enabled && translationDraft.provider === 'none'
        ? 'openai_compatible'
        : translationDraft.provider;
    const nextCfg: TranslationConfig = { ...translationDraft, provider };
    translationDraft = nextCfg;
    const trimmedSecret = clearSecret ? null : translationSecretInput.trim() || null;
    const ok = await onSaveTranslationConfig(nextCfg, trimmedSecret, clearSecret);
    if (ok !== false) {
      translationSecretInput = '';
      return true;
    }
    return false;
  }

  async function handleTestTranslation(): Promise<void> {
    if (!onTestTranslationConfig) return;
    const provider =
      translationDraft.provider === 'none' ? 'openai_compatible' : translationDraft.provider;
    const cfg: TranslationConfig = { ...translationDraft, provider };
    await onTestTranslationConfig(cfg, translationSecretInput.trim() || null);
  }

  const UPLOAD_PROVIDERS: Array<{ id: ImageUploadProvider; label: string }> = [
    { id: 'webdav', label: 'WebDAV' },
    { id: 's3_compatible', label: 'S3 · OSS · COS · R2' },
    { id: 'custom_http', label: '自定义 HTTP 图床' },
  ];

  const UPLOAD_LINK_FORMATS: Array<{ id: UploadLinkFormat; label: string }> = [
    { id: 'markdown', label: 'Markdown' },
    { id: 'html', label: 'HTML' },
    { id: 'url', label: '纯链接' },
  ];

  const filenamePreview = $derived(
    previewFilenameTemplate(filenameTemplateDraft || settings.filenameTemplate, 'shot')
  );
  const isValidSha256 = $derived(/^[a-fA-F0-9]{64}$/.test(ffmpegSha256Input.trim()));

  function getHotkeyReport(action: HotkeyAction): HotkeyRegistrationReport | undefined {
    return hotkeyReports.find((r) => r.action === action);
  }

  async function handleBrowseFfmpeg(): Promise<void> {
    if (!onPickFfmpegBinary) return;
    const picked = await onPickFfmpegBinary();
    if (picked) {
      ffmpegSourceInput = picked;
    }
  }

  async function handlePickAndEnableLocalFfmpeg(): Promise<void> {
    if (!onPickFfmpegBinary || !onEnableSystemFfmpeg) return;
    const picked = await onPickFfmpegBinary();
    if (picked) {
      onEnableSystemFfmpeg(picked);
    }
  }

  function patch<K extends keyof AppSettings>(key: K, value: AppSettings[K]): void {
    onUpdateSettings({ ...settings, [key]: value });
  }

  function commitFilenameTemplate(): void {
    const next = filenameTemplateDraft.trim();
    if (!next) {
      filenameTemplateDraft = settings.filenameTemplate;
      pendingFilenameTemplate = null;
      return;
    }
    if (next === settings.filenameTemplate || next === pendingFilenameTemplate) {
      return;
    }
    pendingFilenameTemplate = next;
    patch('filenameTemplate', next);
  }

  function commitLicenseServerUrl(): void {
    const next = licenseServerUrlDraft.trim();
    if (next === settings.licenseServerUrl || next === pendingLicenseServerUrl) {
      return;
    }
    pendingLicenseServerUrl = next;
    patch('licenseServerUrl', next);
  }

  function startEditHotkey(action: HotkeyAction, current: string): void {
    editingHotkeyAction = action;
    editingShortcutDraft = current;
    recordingKeyHint = '请直接按下组合键（如 Ctrl+Shift+A 或 F2）…';
  }

  function handleRecordShortcutKeyDown(e: KeyboardEvent, action: HotkeyAction, enabled: boolean): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      editingHotkeyAction = null;
      recordingKeyHint = '';
      return;
    }
    if (e.key === 'Enter' && editingShortcutDraft.trim()) {
      e.preventDefault();
      saveEditHotkey(action, enabled);
      return;
    }
    const captured = keyboardEventToShortcut(e);
    if (captured) {
      e.preventDefault();
      editingShortcutDraft = captured;
      const dup = settings.hotkeys.find(
        (hk) =>
          hk.action !== action &&
          hk.enabled &&
          hk.shortcut.trim().toLowerCase() === captured.trim().toLowerCase()
      );
      recordingKeyHint = dup
        ? `已录入：${formatShortcutForDisplay(captured)}（注意：与「${dup.label}」冲突，请更换或先修改原快捷键）`
        : `已录入：${formatShortcutForDisplay(captured)}（按 Enter 或点击保存生效）`;
    }
  }

  function saveEditHotkey(action: HotkeyAction, enabled: boolean): void {
    const trimmed = editingShortcutDraft.trim();
    if (trimmed) {
      if (onRebindHotkeys) {
        const nextBindings = settings.hotkeys.map((hk) =>
          hk.action === action ? { ...hk, shortcut: trimmed, enabled } : hk
        );
        onRebindHotkeys(nextBindings);
      } else {
        onUpdateHotkey(action, trimmed, enabled);
      }
    }
    editingHotkeyAction = null;
    recordingKeyHint = '';
  }

  function toggleHotkeyItem(action: HotkeyAction, shortcut: string, enabled: boolean): void {
    if (onRebindHotkeys) {
      const nextBindings = settings.hotkeys.map((hk) =>
        hk.action === action ? { ...hk, enabled } : hk
      );
      onRebindHotkeys(nextBindings);
    } else {
      onUpdateHotkey(action, shortcut, enabled);
    }
  }

  const FORMATS: Array<{ id: ImageExportFormat; label: string }> = [
    { id: 'png', label: 'PNG 无损' },
    { id: 'jpeg', label: 'JPEG 轻量' },
    { id: 'webp', label: 'WebP 现代' },
  ];

  const CODECS: Array<{ id: VideoCodecPreset; label: string }> = [
    { id: 'h264_mp4', label: 'H.264 (兼容性最佳)' },
    { id: 'h265_mp4', label: 'H.265 / HEVC (省体积 35%)' },
  ];

  const QUALITIES: Array<{ id: VideoQualityPreset; label: string }> = [
    { id: '720p', label: '720p 流畅' },
    { id: '1080p', label: '1080p 高清' },
    { id: '2k', label: '2K 超清' },
  ];

  const THEMES: Array<{ id: ThemeMode; label: string }> = [
    { id: 'system', label: '跟随系统' },
    { id: 'light', label: '浅色模式' },
    { id: 'dark', label: '深色模式' },
  ];

  const TRAY_ACTIONS: Array<{ id: TrayLeftClickAction; label: string }> = [
    { id: 'show_main', label: '打开主窗口（推荐）' },
    { id: 'capture', label: '立即开始区域截图' },
  ];

  const RECORDING_MODES: Array<{ id: RecordingMode; label: string }> = [
    { id: 'fullscreen', label: '全屏录屏' },
    { id: 'region', label: '区域录屏（框选区域）' },
  ];

  const COLOR_FORMATS: Array<{ id: ColorCopyFormat; label: string }> = [
    { id: 'hex', label: 'HEX (#RRGGBB)' },
    { id: 'hex_no_hash', label: 'HEX 无# (RRGGBB)' },
    { id: 'rgb', label: 'RGB' },
    { id: 'hsl', label: 'HSL' },
    { id: 'tailwind', label: 'Tailwind' },
  ];

  const QUICK_ACCESS_CORNERS: Array<{ id: QuickAccessCorner; label: string }> = [
    { id: 'bottom_left', label: '左下角' },
    { id: 'bottom_right', label: '右下角' },
    { id: 'top_left', label: '左上角' },
    { id: 'top_right', label: '右上角' },
  ];

  const QUICK_ACCESS_DISMISS_PRESETS: Array<{ secs: number; label: string }> = [
    { secs: 5, label: '5 秒' },
    { secs: 8, label: '8 秒（推荐）' },
    { secs: 15, label: '15 秒' },
    { secs: 0, label: '常驻不收起' },
  ];

  const OCR_MODES: Array<{ id: OcrEngineMode; label: string }> = [
    { id: 'auto', label: '自动优先' },
    { id: 'ppocr_v5', label: '高精度离线版' },
    { id: 'native', label: '系统原生 0-MB' },
  ];

  let armedDangerAction = $state<string | null>(null);
  let armedDangerTimer: ReturnType<typeof setTimeout> | null = null;

  function triggerArmedDanger(id: string, action: () => void): void {
    if (armedDangerAction !== id) {
      armedDangerAction = id;
      if (armedDangerTimer) clearTimeout(armedDangerTimer);
      armedDangerTimer = setTimeout(() => {
        armedDangerAction = null;
        armedDangerTimer = null;
      }, 4000);
      return;
    }
    armedDangerAction = null;
    if (armedDangerTimer) {
      clearTimeout(armedDangerTimer);
      armedDangerTimer = null;
    }
    action();
  }

  onDestroy(() => {
    if (armedDangerTimer) clearTimeout(armedDangerTimer);
  });

  const storageDirty = $derived(
    JSON.stringify(storageDraft) !==
      JSON.stringify(settings.storageLocations ?? createDefaultStorageLocationsConfig())
  );
  const uploadDirty = $derived(
    Boolean(uploadSecretInput.trim()) ||
      JSON.stringify(uploadDraft) !==
        JSON.stringify(settings.imageUpload ?? createDefaultImageUploadConfig())
  );
  const translationDirty = $derived(
    Boolean(translationSecretInput.trim()) ||
      JSON.stringify(translationDraft) !==
        JSON.stringify(settings.translationConfig ?? createDefaultTranslationConfig())
  );

  const SPLIT_DOCK_EDGES: Array<{ id: SplitDockEdge; label: string }> = [
    { id: 'left', label: '屏幕左侧' },
    { id: 'right', label: '屏幕右侧' },
  ];

  const SPLIT_DOCK_WIDTH_PRESETS = [320, 380, 460, 560] as const;

  const currentSplitDockConfig = $derived<SplitDockConfig>(
    settings.splitDockConfig ?? createDefaultSplitDockConfig()
  );

  function patchSplitDock<K extends keyof SplitDockConfig>(
    key: K,
    value: SplitDockConfig[K]
  ): void {
    patch('splitDockConfig', {
      ...currentSplitDockConfig,
      [key]: value,
    });
  }

  let ignoredAppsDraft = $state('');
  let lastSyncedIgnoredAppsKey = '';
  $effect(() => {
    const joined = (settings.clipboardIgnoredApps ?? []).join(', ');
    if (joined !== lastSyncedIgnoredAppsKey) {
      lastSyncedIgnoredAppsKey = joined;
      ignoredAppsDraft = joined;
    }
  });

  function commitIgnoredApps(): void {
    const parsed = ignoredAppsDraft
      .split(/[,，\n]/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    const current = settings.clipboardIgnoredApps ?? [];
    if (
      parsed.length === current.length &&
      parsed.every((item, idx) => item === current[idx])
    ) {
      return;
    }
    patch('clipboardIgnoredApps', parsed);
  }

  let jpegQualityDraft = $state(92);
  let lastSyncedJpegQuality = -1;
  $effect(() => {
    if (settings.jpegQuality !== lastSyncedJpegQuality) {
      lastSyncedJpegQuality = settings.jpegQuality;
      jpegQualityDraft = settings.jpegQuality;
    }
  });

  let pinOpacityDraft = $state(100);
  let lastSyncedPinOpacity = -1;
  $effect(() => {
    const pct = Math.round(settings.defaultPinOpacity * 100);
    if (pct !== lastSyncedPinOpacity) {
      lastSyncedPinOpacity = pct;
      pinOpacityDraft = pct;
    }
  });
  const SETTINGS_SECTIONS = [
    { id: 'sec-appearance', label: '外观与集成' },
    { id: 'sec-clipboard', label: '剪贴板' },
    { id: 'sec-storage', label: '存储位置' },
    { id: 'sec-export', label: '导出与 OCR' },
    { id: 'sec-cloud', label: '云盘 / NAS' },
    { id: 'sec-recording', label: '录屏与扩展' },
    { id: 'sec-hotkeys', label: '快捷键' },
    { id: 'sec-about', label: '关于与更新' },
  ] as const;

  function scrollToSettingsSection(id: string): void {
    const el = document.getElementById(id);
    el?.scrollIntoView({ behavior: preferredScrollBehavior(), block: 'start' });
  }
</script>

<div class="tab-wrap">
  <header class="studio-header">
    <div class="studio-header-main">
      <h2 class="studio-header-title">设置中心</h2>
      <p class="studio-header-sub">自定义外观主题、导出格式、本地/云盘存储、原生硬件录屏、全局快捷键与隐私选项</p>
    </div>
  </header>

  <nav class="settings-jump-nav card" aria-label="设置分区快捷跳转">
    {#each SETTINGS_SECTIONS as sec (sec.id)}
      <button
        type="button"
        class="jump-pill"
        aria-label={`跳转到${sec.label}设置`}
        onclick={() => scrollToSettingsSection(sec.id)}
      >
        {sec.label}
      </button>
    {/each}
  </nav>

  <!-- Appearance & Startup -->
  <section id="sec-appearance" class="card block">
    <h3 class="heading-with-icon"><Icon name="sliders" size={15} /> 外观与系统集成</h3>

    <div class="setting-row">
      <div>
        <strong>界面语言</strong>
        <p>切换语言后立即生效并同步至所有窗口，首次启动自动跟随系统语言（不支持时默认 English）</p>
      </div>
      <select
        class="select-input"
        value={$localeStore}
        aria-label="选择界面显示语言"
        onchange={(e) => {
          void setLocale(e.currentTarget.value as LocaleCode);
        }}
      >
        {#each SUPPORTED_LOCALES as loc (loc.code)}
          <option value={loc.code} data-i18n-skip>{loc.nativeName}</option>
        {/each}
      </select>
    </div>

    <div class="setting-row">
      <div>
        <strong>界面主题</strong>
        <p>所有文字与按钮均经过浅色 / 深色双主题 WCAG AA 对比度校准</p>
      </div>
      <div class="seg">
        {#each THEMES as t}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.themeMode === t.id}
            aria-label={`切换主题为${t.label}`}
            onclick={() => patch('themeMode', t.id)}
          >
            {t.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>托盘图标左键点击行为</strong>
        <p>默认单击托盘图标弹出主窗口（截图/录屏随时按全局快捷键触发），也可按习惯切换为直接截图</p>
      </div>
      <div class="seg">
        {#each TRAY_ACTIONS as ta}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.trayLeftClickAction === ta.id}
            aria-label={`托盘左键行为：${ta.label}`}
            onclick={() => patch('trayLeftClickAction', ta.id)}
          >
            {ta.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认取色复制格式</strong>
        <p>屏幕取色器单击复制或按 C 复制时默认使用的颜色格式</p>
      </div>
      <div class="seg">
        {#each COLOR_FORMATS as cf}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.eyedropperDefaultFormat === cf.id}
            aria-label={`设置默认取色复制格式为 ${cf.label}`}
            onclick={() => patch('eyedropperDefaultFormat', cf.id)}
          >
            {cf.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.launchAtStartup}
          aria-label="开机自动启动瞬贴 PinShot"
          onchange={(e) => patch('launchAtStartup', e.currentTarget.checked)}
        />
        <span>开机自动启动并常驻托盘</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.minimizeToTrayOnClose}
          aria-label="关闭主窗口时最小化到托盘"
          onchange={(e) => patch('minimizeToTrayOnClose', e.currentTarget.checked)}
        />
        <span>关闭主窗口时最小化到系统托盘</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.showMagnifier}
          aria-label="截图时显示 16 倍放大镜与色值读取"
          onchange={(e) => patch('showMagnifier', e.currentTarget.checked)}
        />
        <span>截图时显示 16× 像素放大镜与取色</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.showCrosshairGuides}
          aria-label="截图框选前显示全屏像素对齐十字参考线"
          onchange={(e) => patch('showCrosshairGuides', e.currentTarget.checked)}
        />
        <span>截图框选前显示全屏像素对齐十字参考线</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.enableSmartSnap}
          aria-label="启用窗口与界面元素智能吸附"
          onchange={(e) => patch('enableSmartSnap', e.currentTarget.checked)}
        />
        <span>启用系统窗口树与智能边缘吸附</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.rightClickExitsCapture}
          aria-label="截图中右键直接退出"
          onchange={(e) => patch('rightClickExitsCapture', e.currentTarget.checked)}
        />
        <span>截图中右键直接退出（取消勾选则首次右键清除选区，再次右键退出）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.playShutterSound}
          aria-label="复制或保存截图成功时播放清脆快门音效"
          onchange={(e) => patch('playShutterSound', e.currentTarget.checked)}
        />
        <span>截屏快门音效（0 KB 纯合成清脆反馈）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.showCornerToast}
          aria-label="主窗口最小化到托盘时显示右下角轻反馈提示"
          onchange={(e) => patch('showCornerToast', e.currentTarget.checked)}
        />
        <span>后台操作角标提示（不抢占窗口焦点）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={Boolean(settings.hdrToneMappingEnabled)}
          aria-label="启用 HDR 显示器截图高光防过曝色调映射校正"
          onchange={(e) => patch('hdrToneMappingEnabled', e.currentTarget.checked)}
        />
        <span>HDR 显示器截图高光防过曝柔和校正（缓解开启系统 HDR 时画面发白）</span>
      </label>
    </div>

    <div class="setting-row">
      <div>
        <strong>延时截图默认倒计时</strong>
        <p>按 Ctrl+F1 或点击延时截图卡片后的等待秒数，便于展开右键菜单或悬浮窗</p>
      </div>
      <div class="seg">
        {#each [1, 3, 5, 10] as secs}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.defaultDelaySeconds === secs}
            aria-label={`设置延时截图倒计时为 ${secs} 秒`}
            onclick={() => patch('defaultDelaySeconds', secs)}
          >
            {secs} 秒
          </button>
        {/each}
      </div>
    </div>
  </section>

  <!-- Quick Access Floating Preview Card & Clean Capture Preferences -->
  <section class="card block">
    <div class="title-with-badge">
      <h3 class="heading-with-icon">
        <Icon name="sparkles" size={16} />
        <span>截后悬浮预览卡与清爽捕获</span>
      </h3>
      <span class="badge-free">免费开放</span>
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.showQuickAccessOverlay !== false}
          aria-label="截图完成后弹出角落悬浮预览卡"
          onchange={(e) => patch('showQuickAccessOverlay', e.currentTarget.checked)}
        />
        <span>截图完成后弹出角落悬浮预览卡（快捷复制、保存、再标注、置顶贴图、识字、上传与删图）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={Boolean(settings.autoHideDesktopIconsOnCapture)}
          aria-label="截图瞬间自动临时隐藏桌面图标，截完立即恢复"
          onchange={(e) => patch('autoHideDesktopIconsOnCapture', e.currentTarget.checked)}
        />
        <span>截图时自动临时隐藏桌面图标，捕获完成瞬间自动恢复（保持背景干干净净）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.windowCaptureShadowPadding !== false}
          aria-label="单窗口截图自动保留柔和透明外阴影边距"
          onchange={(e) => patch('windowCaptureShadowPadding', e.currentTarget.checked)}
        />
        <span>单窗口截图自动保留柔和透明外阴影边距（贴入文档与幻灯片更有层次）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.ocrSilentMergeLines !== false}
          aria-label="极速静默识字自动合并段内换行"
          onchange={(e) => patch('ocrSilentMergeLines', e.currentTarget.checked)}
        />
        <span>极速静默识字自动智能合并断行（复制网页/PDF 段落一步到位，不弹结果窗）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={Boolean(settings.autoCleanWallpaperOnCapture)}
          aria-label="截图或录屏期间临时切换纯净背景壁纸"
          onchange={(e) => patch('autoCleanWallpaperOnCapture', e.currentTarget.checked)}
        />
        <span>截图 / 录屏时自动铺设纯净单色桌面壁纸，完成后立即恢复原壁纸</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={Boolean(settings.autoEnableDndOnRecord)}
          aria-label="录屏期间自动开启免打扰模式"
          onchange={(e) => patch('autoEnableDndOnRecord', e.currentTarget.checked)}
        />
        <span>录屏期间自动开启系统免打扰（屏蔽聊天与通知弹窗，停止录制后自动恢复）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.recordingHighlightClicks !== false}
          aria-label="录屏时实时高亮鼠标点击波纹"
          onchange={(e) => patch('recordingHighlightClicks', e.currentTarget.checked)}
        />
        <span>录屏时实时显示鼠标点击波纹高亮（左键天蓝 / 右键琥珀，配合录屏画笔讲解更直观）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={Boolean(settings.recordingShowKeystrokes)}
          aria-label="录屏时实时显示快捷键按键浮层"
          onchange={(e) => patch('recordingShowKeystrokes', e.currentTarget.checked)}
        />
        <span>录屏时实时显示快捷键按键浮层（仅展示组合键与功能键，自动过滤普通打字保护密码隐私）</span>
      </label>
    </div>

    {#if settings.autoCleanWallpaperOnCapture}
      <div class="setting-row">
        <div>
          <strong>纯净临时壁纸底色</strong>
          <p>截图或录屏前自动铺设该纯色背景，避免暴露个人桌面壁纸</p>
        </div>
        <div class="inline-controls">
          <input
            type="color"
            value={settings.cleanWallpaperColor || '#0F172A'}
            aria-label="选择截图临时纯净壁纸颜色"
            onchange={(e) => patch('cleanWallpaperColor', e.currentTarget.value)}
          />
          <span class="mono">{settings.cleanWallpaperColor || '#0F172A'}</span>
        </div>
      </div>
    {/if}

    <div class="setting-row">
      <div>
        <strong>默认看图软件与系统右键菜单</strong>
        <p>一键将常用照片与设计图格式（JPG / PNG / WebP / GIF / HEIC / RAW / PSD / DXF）关联至瞬贴极速看图</p>
        {#if fileAssocBanner}
          <p class="mono" style="margin-top: 4px; color: var(--brand-text);">{fileAssocBanner}</p>
        {/if}
      </div>
      <button
        type="button"
        class="btn btn-secondary btn-sm"
        aria-label="配置默认看图软件与右键菜单关联"
        onclick={() => (showFileAssocModal = true)}
      >
        配置默认看图关联…
      </button>
    </div>

    {#if settings.showQuickAccessOverlay !== false}
      <div class="setting-row">
        <div>
          <strong>悬浮预览卡停靠位置</strong>
          <p>默认显示在主显示器左下角，鼠标悬停在卡片上时自动暂停倒计时</p>
        </div>
        <div class="seg" role="group" aria-label="选择悬浮预览卡停靠角落">
          {#each QUICK_ACCESS_CORNERS as corner (corner.id)}
            <button
              type="button"
              class="seg-btn"
              class:active={(settings.quickAccessCorner ?? 'bottom_left') === corner.id}
              aria-label={`设置悬浮预览卡停靠于屏幕${corner.label}`}
              onclick={() => patch('quickAccessCorner', corner.id)}
            >
              {corner.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting-row">
        <div>
          <strong>悬浮预览卡自动收起时间</strong>
          <p>卡片内也可随时点击「固定」图标让本次预览常驻不消失</p>
        </div>
        <div class="seg" role="group" aria-label="选择悬浮预览卡自动收起时长">
          {#each QUICK_ACCESS_DISMISS_PRESETS as opt (opt.secs)}
            <button
              type="button"
              class="seg-btn"
              class:active={(settings.quickAccessAutoDismissSec ?? 8) === opt.secs}
              aria-label={`设置悬浮预览卡自动收起时间为 ${opt.label}`}
              onclick={() => patch('quickAccessAutoDismissSec', opt.secs)}
            >
              {opt.label}
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  <!-- Single-Monitor Split-Screen Reference Dock Preferences -->
  <section class="card block">
    <div class="title-with-badge">
      <h3 class="heading-with-icon">
        <Icon name="split" size={16} />
        <span>单显示器侧边分屏参考栏（Ctrl+Shift+D）</span>
      </h3>
      <span class="badge-free">免费开放</span>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认停靠边缘</strong>
        <p>选择单显示器分屏参考栏优先贴靠屏幕左侧或右侧，已打开时会实时生效</p>
      </div>
      <div class="seg" role="group" aria-label="选择侧边分屏参考栏默认停靠边缘">
        {#each SPLIT_DOCK_EDGES as item (item.id)}
          <button
            type="button"
            class="seg-btn"
            class:active={currentSplitDockConfig.edge === item.id}
            aria-label={`设置侧边分屏栏默认停靠于${item.label}`}
            onclick={() => patchSplitDock('edge', item.id)}
          >
            {item.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认分屏栏宽度（<span class="mono">{currentSplitDockConfig.widthLogical} px</span>）</strong>
        <p>支持 240–760 px 逻辑宽度，超过当前屏幕一半宽度时自动安全保护</p>
      </div>
      <div class="inline-controls">
        <div class="seg">
          {#each SPLIT_DOCK_WIDTH_PRESETS as w (w)}
            <button
              type="button"
              class="seg-btn mono"
              class:active={currentSplitDockConfig.widthLogical === w}
              aria-label={`设置默认分屏宽度为 ${w} 像素`}
              onclick={() => patchSplitDock('widthLogical', w)}
            >
              {w}
            </button>
          {/each}
        </div>
        <input
          type="range"
          min="240"
          max="760"
          step="10"
          value={currentSplitDockConfig.widthLogical}
          aria-label="拖动滑块调节默认分屏停靠栏宽度"
          onchange={(e) => patchSplitDock('widthLogical', Number(e.currentTarget.value))}
        />
      </div>
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={currentSplitDockConfig.reserveWorkArea}
          aria-label="开启防遮挡专属分屏工作区"
          onchange={(e) => patchSplitDock('reserveWorkArea', e.currentTarget.checked)}
        />
        <span>开启专属防遮挡工作区（Windows 系统防遮挡保留区 / macOS 智能并排）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={currentSplitDockConfig.excludeFromCapture}
          aria-label="侧边分屏参考栏在录屏与截图中默认隐形"
          onchange={(e) => patchSplitDock('excludeFromCapture', e.currentTarget.checked)}
        />
        <span>默认录屏与截图隐形（边看参考稿边演示录屏，成片干干净净）</span>
      </label>
    </div>
  </section>

  <!-- Clipboard Manager Settings -->
  <section id="sec-clipboard" class="card block">
    <h3 class="heading-with-icon"><Icon name="clipboard" size={15} /> 剪贴板历史管理（100% 本地离线）</h3>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.clipboardHistoryEnabled}
          aria-label="启用后台剪贴板历史自动记录"
          onchange={(e) => patch('clipboardHistoryEnabled', e.currentTarget.checked)}
        />
        <span>启用后台剪贴板历史自动记录（随时按 Ctrl+Shift+V 呼出）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.clipboardCaptureImages}
          aria-label="剪贴板历史同时收录复制的图片"
          onchange={(e) => patch('clipboardCaptureImages', e.currentTarget.checked)}
        />
        <span>同时收录剪贴板中的图片与截图（本地 PNG 缓存）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.clipboardAutoOcrImages !== false}
          aria-label="自动为剪贴板图片静默建立离线 OCR 文字索引"
          onchange={(e) => patch('clipboardAutoOcrImages', e.currentTarget.checked)}
        />
        <span>剪贴板图片静默离线 OCR 建索引（可用图中文字直接搜历史截图）</span>
      </label>
    </div>

    <div class="setting-row">
      <div>
        <strong>敏感凭据阅后即焚时长</strong>
        <p>自动识别 API Key、私钥、助记词、银行卡与身份证号，遮罩预览并在到期后彻底销毁</p>
      </div>
      <div class="seg">
        {#each [
          { secs: 0, label: '关闭' },
          { secs: 60, label: '1 分钟' },
          { secs: 300, label: '5 分钟' },
          { secs: 900, label: '15 分钟' },
        ] as opt (opt.secs)}
          <button
            type="button"
            class="seg-btn"
            class:active={(settings.clipboardSensitiveAutoBurnSecs ?? 300) === opt.secs}
            aria-label={`设置敏感剪贴板自动销毁时长为 ${opt.label}`}
            onclick={() => patch('clipboardSensitiveAutoBurnSecs', opt.secs)}
          >
            {opt.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>密码管理器与隐私豁免应用</strong>
        <p>当以下进程或窗口位于前台时，自动忽略其剪贴板变动（逗号分隔）</p>
      </div>
      <input
        type="text"
        class="text-input mono"
        bind:value={ignoredAppsDraft}
        placeholder="1password, bitwarden, keepassxc, 钥匙串访问"
        aria-label="配置自动豁免的密码管理器与应用名称列表"
        onchange={commitIgnoredApps}
        onblur={commitIgnoredApps}
      />
    </div>

    <div class="setting-row">
      <div>
        <strong>剪贴板历史保留上限</strong>
        <p>超出上限时自动淘汰最早的未收藏条目，已收藏条目永久保留</p>
      </div>
      <div class="seg">
        {#each [50, 100, 200, 500] as cap}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.clipboardMaxItems === cap}
            aria-label={`设置剪贴板历史保留上限为 ${cap} 条`}
            onclick={() => patch('clipboardMaxItems', cap)}
          >
            {cap} 条
          </button>
        {/each}
      </div>
    </div>
  </section>

  <!-- Storage Locations (Images / Videos / Clipboard — defaults to current exe sibling directory) -->
  <section id="sec-storage" class="card block">
    <div class="setting-row">
      <div>
        <div class="title-with-badge">
          <h3 class="heading-with-icon"><Icon name="folder" size={15} /> 存储位置管理（图片 / 视频 / 剪贴板）</h3>
          <span class={storageOverview.isExeSiblingWritable ? 'badge-free' : 'tag-optional'}>
            {storageOverview.isExeSiblingWritable
              ? '默认：当前 exe 同级目录 (绿色便携)'
              : '默认：系统应用数据目录 (安装目录只读回退)'}
          </span>
        </div>
        <p>
          可分别指定图片（截图/GIF）、录屏视频与剪贴板的本地存储目录，或直接指向本机 OneDrive / iCloud / 坚果云 / 百度·阿里·夸克同步盘以及局域网 NAS 映射盘 / SMB 路径（如 <span class="mono">\\192.168.1.100\share\PinShot</span>）。
        </p>
      </div>
      {#if onOpenStorageDirectory}
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          aria-label="在文件管理器中打开默认数据根目录"
          onclick={() => onOpenStorageDirectory('root')}
        >
          打开默认根目录
        </button>
      {/if}
    </div>

    {#if storageOverview.detectedTargets.length > 0}
      <div class="storage-detected-box">
        <div class="storage-detected-head">
          <strong>已自动发现的常用本机云盘 / NAS / 同步目录（一键全部套用）</strong>
          <span class="muted">点击后将在下方填入对应子目录，核对后点「应用存储位置」生效</span>
        </div>
        <div class="storage-target-pills">
          {#each storageOverview.detectedTargets as target (target.id)}
            <button
              type="button"
              class="btn btn-sm btn-secondary target-pill"
              title={target.recommendedRoot}
              aria-label={`一键将图片、视频与剪贴板目录设为 ${target.label}`}
              onclick={() => applyDetectedStorageTarget(target)}
            >
              <span class="target-pill-inner">
                <Icon
                  name={target.kind === 'exe_sibling'
                    ? 'folder'
                    : target.kind === 'nas_mount'
                      ? 'database'
                      : target.kind === 'cloud_sync'
                        ? 'cloud'
                        : 'download'}
                  size={13}
                />
                {target.label}
              </span>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="storage-rows">
      <div class="storage-dir-row">
        <div class="storage-dir-head">
          <div>
            <strong class="storage-label"><Icon name="image" size={13} /> 图片存储位置</strong>
            <span class="muted">
              截图、长截图、GIF 与图片历史 · {storageOverview.imagesCount} 个文件（{formatFileSize(storageOverview.imagesBytes)}）
            </span>
          </div>
          <span class={storageOverview.imagesUsingCustom ? 'hk-badge ok' : 'hk-badge off'}>
            {storageOverview.imagesUsingCustom ? '自定义目录' : '默认同级目录'}
          </span>
        </div>
        <div class="storage-input-row">
          <input
            type="text"
            class="text-input mono"
            bind:value={storageDraft.imagesDir}
            placeholder={storageOverview.effectiveImagesDir || '留空即默认当前 exe 同级 PinShot_Data/images'}
            aria-label="图片存储目录路径"
          />
          {#if onPickStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="浏览选择图片存储目录"
              onclick={() =>
                handleBrowseStorageDir(
                  'imagesDir',
                  '选择图片与截图存储目录',
                  storageOverview.effectiveImagesDir
                )}
            >
              浏览…
            </button>
          {/if}
          {#if onOpenStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="打开当前图片存储目录"
              onclick={() => onOpenStorageDirectory('images')}
            >
              打开
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={!storageDraft.imagesDir.trim()}
            aria-label="恢复图片存储位置为默认目录"
            onclick={() => (storageDraft = { ...storageDraft, imagesDir: '' })}
          >
            默认
          </button>
        </div>
      </div>

      <div class="storage-dir-row">
        <div class="storage-dir-head">
          <div>
            <strong class="storage-label"><Icon name="video" size={13} /> 视频存储位置</strong>
            <span class="muted">
              高清录屏 MP4、封面帧与视频导出 · {storageOverview.videosCount} 个文件（{formatFileSize(storageOverview.videosBytes)}）
            </span>
          </div>
          <span class={storageOverview.videosUsingCustom ? 'hk-badge ok' : 'hk-badge off'}>
            {storageOverview.videosUsingCustom ? '自定义目录' : '默认同级目录'}
          </span>
        </div>
        <div class="storage-input-row">
          <input
            type="text"
            class="text-input mono"
            bind:value={storageDraft.videosDir}
            placeholder={storageOverview.effectiveVideosDir || '留空即默认当前 exe 同级 PinShot_Data/videos（支持 \\\\NAS\\share\\videos）'}
            aria-label="视频存储目录路径"
          />
          {#if onPickStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="浏览选择视频存储目录"
              onclick={() =>
                handleBrowseStorageDir(
                  'videosDir',
                  '选择录屏视频存储目录',
                  storageOverview.effectiveVideosDir
                )}
            >
              浏览…
            </button>
          {/if}
          {#if onOpenStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="打开当前视频存储目录"
              onclick={() => onOpenStorageDirectory('videos')}
            >
              打开
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={!storageDraft.videosDir.trim()}
            aria-label="恢复视频存储位置为默认目录"
            onclick={() => (storageDraft = { ...storageDraft, videosDir: '' })}
          >
            默认
          </button>
        </div>
      </div>

      <div class="storage-dir-row">
        <div class="storage-dir-head">
          <div>
            <strong class="storage-label"><Icon name="clipboard" size={13} /> 剪贴板存储位置</strong>
            <span class="muted">
              剪贴板历史索引与图片缓存 · {storageOverview.clipboardCount} 个文件（{formatFileSize(storageOverview.clipboardBytes)}）
            </span>
          </div>
          <span class={storageOverview.clipboardUsingCustom ? 'hk-badge ok' : 'hk-badge off'}>
            {storageOverview.clipboardUsingCustom ? '自定义目录' : '默认同级目录'}
          </span>
        </div>
        <div class="storage-input-row">
          <input
            type="text"
            class="text-input mono"
            bind:value={storageDraft.clipboardDir}
            placeholder={storageOverview.effectiveClipboardDir || '留空即默认当前 exe 同级 PinShot_Data/clipboard'}
            aria-label="剪贴板存储目录路径"
          />
          {#if onPickStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="浏览选择剪贴板存储目录"
              onclick={() =>
                handleBrowseStorageDir(
                  'clipboardDir',
                  '选择剪贴板历史存储目录',
                  storageOverview.effectiveClipboardDir
                )}
            >
              浏览…
            </button>
          {/if}
          {#if onOpenStorageDirectory}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label="打开当前剪贴板存储目录"
              onclick={() => onOpenStorageDirectory('clipboard')}
            >
              打开
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={!storageDraft.clipboardDir.trim()}
            aria-label="恢复剪贴板存储位置为默认目录"
            onclick={() => (storageDraft = { ...storageDraft, clipboardDir: '' })}
          >
            默认
          </button>
        </div>
      </div>
    </div>

    <div class="storage-footer-row">
      {#if storageDirty}
        <span class="dirty-pill">有未保存更改</span>
      {/if}
      <label class="toggle-item">
        <input
          type="checkbox"
          bind:checked={migrateExistingData}
          aria-label="切换存储目录时自动迁移原有图片、视频与剪贴板文件"
        />
        <span>切换目录时自动迁移已有数据（取消勾选则直接接入并合并目标目录中已有的云盘/NAS同步数据）</span>
      </label>

      {#if onSaveStorageLocations}
        <button
          type="button"
          class="btn btn-primary"
          disabled={savingStorageLocations}
          aria-label="校验目录写入权限并应用图片、视频与剪贴板存储位置"
          onclick={handleApplyStorageLocations}
        >
          <Icon name={savingStorageLocations ? 'loader' : 'save'} size={13} />
          {savingStorageLocations ? '校验并迁移中…' : '应用存储位置'}
        </button>
      {/if}
    </div>
  </section>

  <!-- Export & Filename -->
  <section id="sec-export" class="card block">
    <h3 class="heading-with-icon"><Icon name="image" size={15} /> 图片导出格式与文件名模板</h3>

    <div class="setting-row">
      <div>
        <strong>默认图片导出格式</strong>
        <p>支持无损 PNG、高兼容 JPEG 与小体积 WebP</p>
      </div>
      <div class="seg">
        {#each FORMATS as f}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.exportFormat === f.id}
            aria-label={`设置默认导出格式为 ${f.label}`}
            onclick={() => patch('exportFormat', f.id)}
          >
            {f.label}
          </button>
        {/each}
      </div>
    </div>

    {#if settings.exportFormat !== 'png'}
      <div class="setting-row">
        <div>
          <strong>有损压缩画质 ({jpegQualityDraft}%)</strong>
          <p>仅对 JPEG / WebP 生效，推荐 85% – 95%</p>
        </div>
        <input
          type="range"
          min="60"
          max="100"
          step="2"
          value={jpegQualityDraft}
          aria-label="调节 JPEG 或 WebP 导出质量"
          oninput={(e) => (jpegQualityDraft = Number(e.currentTarget.value))}
          onchange={(e) => patch('jpegQuality', Number(e.currentTarget.value))}
        />
      </div>
    {/if}

    <div class="setting-row">
      <div>
        <strong>自定义导出文件名模板</strong>
        <p class="mono preview">预览：{filenamePreview}.{settings.exportFormat === 'jpeg' ? 'jpg' : settings.exportFormat}</p>
      </div>
      <input
        type="text"
        class="text-input mono"
        bind:value={filenameTemplateDraft}
        aria-label="自定义导出文件名模板"
        oninput={() => (pendingFilenameTemplate = null)}
        onchange={commitFilenameTemplate}
        onblur={commitFilenameTemplate}
        onkeydown={(e) => {
          if (!e.isComposing && e.keyCode !== 229 && e.key === 'Enter') {
            e.currentTarget.blur();
          }
        }}
      />
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.autoSaveToDownloadDir}
          aria-label="一键直接保存到图片和视频存储目录"
          onchange={(e) => patch('autoSaveToDownloadDir', e.currentTarget.checked)}
        />
        <span>保存时直接写入「图片 / 视频存储目录」（默认当前 exe 同级目录，免重复弹窗）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.autoCopyAfterCapture}
          aria-label="截图保存后自动复制到剪贴板"
          onchange={(e) => patch('autoCopyAfterCapture', e.currentTarget.checked)}
        />
        <span>保存或贴图时同步复制到系统剪贴板</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.autoSaveToHistory}
          aria-label="自动保存截图、长截图、GIF 与录屏到本地历史记录"
          onchange={(e) => patch('autoSaveToHistory', e.currentTarget.checked)}
        />
        <span>自动写入本地历史记录（关闭后仅执行复制/保存，不入库留痕）</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.autoIndexHistoryOcr}
          aria-label="自动为历史截图建立本地文字搜索索引"
          onchange={(e) => patch('autoIndexHistoryOcr', e.currentTarget.checked)}
        />
        <span>自动为历史截图建立本地文字搜索索引（完全离线，方便按字搜图）</span>
      </label>
    </div>

    <div class="setting-row">
      <div>
        <strong>自动清理旧截图</strong>
        <p>定期删除超过所选天数的历史截图及其文件，录屏与 GIF 不会被自动删除</p>
      </div>
      <div class="seg">
        {#each [
          { days: 0, label: '不清理' },
          { days: 7, label: '7 天' },
          { days: 30, label: '30 天' },
          { days: 90, label: '90 天' },
        ] as opt (opt.days)}
          <button
            type="button"
            class="seg-btn"
            class:active={(settings.historyRetentionDays ?? 0) === opt.days}
            aria-label={opt.days === 0
              ? '关闭历史截图自动清理'
              : `自动删除超过 ${opt.label} 的历史截图`}
            onclick={() => patch('historyRetentionDays', opt.days)}
          >
            {opt.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>滚动长截图最大拼接高度</strong>
        <p>控制单次长截图的像素上限，防止超长页面占用过多内存</p>
      </div>
      <div class="seg">
        {#each [8000, 16000, 24000, 32000] as maxH}
          <button
            type="button"
            class="seg-btn mono"
            class:active={settings.maxScrollHeightPx === maxH}
            aria-label={`设置滚动长截图最大高度 ${maxH} 像素`}
            onclick={() => patch('maxScrollHeightPx', maxH)}
          >
            {maxH / 1000}k px
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>新建置顶贴图默认不透明度 ({pinOpacityDraft}%)</strong>
        <p>设为半透明后配合鼠标穿透，可直接垫在页面上方核对像素细节</p>
      </div>
      <input
        type="range"
        min="30"
        max="100"
        step="5"
        value={pinOpacityDraft}
        aria-label="调节新建置顶贴图默认不透明度"
        oninput={(e) => (pinOpacityDraft = Number(e.currentTarget.value))}
        onchange={(e) => patch('defaultPinOpacity', Number(e.currentTarget.value) / 100)}
      />
    </div>
  </section>

  <!-- Dual-Engine Offline OCR (Stage 1 Enhanced Native + Stage 2 On-Demand High-Precision Pack) -->
  <section class="card block">
    <div class="setting-row">
      <div>
        <div class="title-with-badge">
          <h3 class="heading-with-icon">
            <Icon name="scan-text" size={16} />
            <span>离线 OCR 识字引擎（100% 本地推理）</span>
          </h3>
          <span class={ocrEngineStatus.ppocrInstalled ? 'badge-free' : 'tag-optional'}>
            {ocrEngineStatus.ppocrInstalled
              ? `高精度离线包已就绪 · ${formatFileSize(ocrEngineStatus.ppocrDiskBytes)}`
              : '系统原生增强版（0-MB）'}
          </span>
        </div>
        <p>
          支持 0-MB 系统原生增强识字（加边防裁切、小图锐化放大、深色代码反色、中文去空格），以及按需一键安装的高精度离线识字扩展包。
        </p>
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认识别引擎策略</strong>
        <p>推荐「自动优先」：已安装高精度离线扩展包时自动启用，未安装或异常时无缝回退至系统原生增强引擎</p>
      </div>
      <div class="seg" role="tablist" aria-label="选择默认离线 OCR 引擎模式">
        {#each OCR_MODES as mode (mode.id)}
          <button
            type="button"
            role="tab"
            aria-selected={(settings.ocrEngineMode ?? 'auto') === mode.id}
            class="seg-btn"
            class:active={(settings.ocrEngineMode ?? 'auto') === mode.id}
            disabled={mode.id === 'ppocr_v5' && !ocrEngineStatus.ppocrInstalled}
            aria-label={`设置默认 OCR 引擎为 ${mode.label}`}
            onclick={() => patch('ocrEngineMode', mode.id)}
          >
            {mode.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>系统原生 OCR 识别语言</strong>
        <p>使用系统原生引擎时生效；截取纯英文代码/日志时选 English 可避免汉字误判</p>
      </div>
      <select
        class="select-input"
        value={settings.ocrPreferredLanguage ?? 'auto'}
        aria-label="选择系统原生 OCR 默认识别语言"
        onchange={(e) => patch('ocrPreferredLanguage', e.currentTarget.value)}
      >
        {#each ocrEngineStatus.nativeLanguages as lang (lang.code)}
          <option value={lang.code}>{lang.label}</option>
        {/each}
      </select>
    </div>

    <div class="toggles-grid">
      <label class="toggle-item toggle-item-wide">
        <input
          type="checkbox"
          checked={settings.ocrEnhancePreprocessing !== false}
          aria-label="启用系统原生 OCR 图像预处理增强与深色反色"
          onchange={(e) => patch('ocrEnhancePreprocessing', e.currentTarget.checked)}
        />
        <span class="toggle-copy">
          <strong>启用图像预处理增强与暗底自动反色（推荐）</strong>
          <small>自动为紧贴边缘的文字补白防裁切、对小字号截图做 2×/3× 锐化放大、自动检测深色 IDE/终端并启用高对比反色双通道择优，并智能清理中文字间多余空格。</small>
        </span>
      </label>
    </div>

    {#if ocrEngineStatus.ppocrInstalled}
      <div class="plugin-installed">
        <div class="mono plugin-meta">
          <div>高精度离线识字扩展包 · 版本 {ocrEngineStatus.ppocrVersion || 'v5'} · 占用 {formatFileSize(ocrEngineStatus.ppocrDiskBytes)}</div>
          <div>本地存储目录：{ocrEngineStatus.ppocrModelDir}</div>
          <div>覆盖能力：中英日韩混排 · 深色代码 · 多栏表格 · 180° 文本方向自动校正 · 全程断网可用</div>
        </div>
        <div class="ocr-action-row">
          {#if onImportPpocrZip}
            <button
              type="button"
              class="btn btn-sm btn-secondary btn-icon-row"
              disabled={downloadingPpocr}
              aria-label="重新导入本地高精度离线识字扩展包"
              onclick={onImportPpocrZip}
            >
              <Icon name="folder" size={14} />
              <span>导入本地包</span>
            </button>
          {/if}
          {#if onUninstallPpocr}
            <button
              type="button"
              class="btn btn-sm btn-danger btn-icon-row"
              disabled={downloadingPpocr}
              aria-label={armedDangerAction === 'uninstall_ppocr'
                ? '再次点击确认卸载高精度离线识字扩展包'
                : '卸载高精度离线识字扩展包释放磁盘空间'}
              onclick={() => triggerArmedDanger('uninstall_ppocr', onUninstallPpocr)}
            >
              <Icon name="trash" size={14} />
              <span>{armedDangerAction === 'uninstall_ppocr' ? '确认卸载？' : '卸载释放空间'}</span>
            </button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="ocr-install-box">
        <div class="ocr-install-copy">
          <strong>可选升级：高精度离线识字扩展包（约 {ocrEngineStatus.ppocrPackSizeLabel}）</strong>
          <p>
            不增加安装包体积；按需一键从官方高速镜像下载并完成完整性校验，安装后所有截图识字、历史全文索引与智能脱敏均自动获得 98%+ 高精度识别率。
          </p>
          {#if downloadingPpocr && ocrDownloadProgress}
            <div class="ocr-progress-wrap">
              <div class="ocr-progress-track">
                <div
                  class="ocr-progress-fill"
                  style:width="{Math.max(4, Math.min(100, ocrDownloadProgress.percent))}%"
                ></div>
              </div>
              <span class="mono ocr-progress-text">
                {ocrDownloadProgress.message} ({Math.round(ocrDownloadProgress.percent)}%)
              </span>
            </div>
          {/if}
        </div>
        <div class="ocr-action-row">
          {#if onDownloadPpocr}
            <button
              type="button"
              class="btn btn-primary btn-icon-row"
              disabled={downloadingPpocr}
              aria-label="一键在线下载并安装高精度离线识字扩展包"
              onclick={onDownloadPpocr}
            >
              <Icon name={downloadingPpocr ? 'loader' : 'download'} size={14} />
              <span>{downloadingPpocr ? '正在下载安装…' : `一键安装高精度识字包 (${ocrEngineStatus.ppocrPackSizeLabel})`}</span>
            </button>
          {/if}
          {#if onImportPpocrZip}
            <button
              type="button"
              class="btn btn-secondary btn-icon-row"
              disabled={downloadingPpocr}
              aria-label="从本地 ZIP 压缩包离线导入高精度识字扩展包"
              onclick={onImportPpocrZip}
            >
              <Icon name="folder" size={14} />
              <span>离线导入 .zip</span>
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </section>

  <!-- BYO Cloud Drive Accounts, NAS Direct Sync & Image Host (WebDAV / S3-OSS-COS-OBS-Kodo-R2-MinIO / Custom HTTP) -->
  <section id="sec-cloud" class="card block">
    <div class="setting-row">
      <div>
        <div class="title-with-badge">
          <h3 class="heading-with-icon"><Icon name="cloud" size={15} /> 云盘账号与 NAS 远程存储 / 图床直连</h3>
          {#if uploadDraft.hasSecret}
            <span class="badge-free">密码 / 密钥已安全保存在系统钥匙串</span>
          {/if}
        </div>
        <p>
          支持群晖 / 飞牛 fnOS / 威联通 / 绿联·极空间 NAS、坚果云、Alist·OpenList（百度/阿里/夸克/115/OneDrive 聚合）、Nextcloud、MinIO 及阿里云 OSS / 腾讯云 COS / 华为云 OBS / 七牛云 / Cloudflare R2，直接同步图片、录屏视频与剪贴板，绝不经过第三方中转。
        </p>
      </div>

      <label class="toggle-item compact-toggle">
        <input
          type="checkbox"
          checked={uploadDraft.enabled}
          aria-label="启用云盘账号与 NAS 远程存储直连"
          onchange={(e) => {
            const checked = e.currentTarget.checked;
            uploadDraft = {
              ...uploadDraft,
              enabled: checked,
              provider: checked && uploadDraft.provider === 'none' ? 'webdav' : uploadDraft.provider,
            };
          }}
        />
        <span>启用云盘 / NAS</span>
      </label>
    </div>

    <!-- Categorized 13-Preset Cloud Drive & NAS Picker -->
    <div class="preset-panel">
      <div class="preset-cat-row">
        <strong>常用云盘账号 / NAS 一键预设</strong>
        <div class="seg" role="tablist" aria-label="切换云盘与 NAS 预设分类">
          {#each PRESET_CATEGORIES as cat (cat.id)}
            <button
              type="button"
              class="seg-btn"
              class:active={activePresetCategory === cat.id}
              role="tab"
              aria-selected={activePresetCategory === cat.id}
              aria-label={`查看 ${cat.label} 预设`}
              onclick={() => (activePresetCategory = cat.id)}
            >
              {cat.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="preset-chip-grid">
        {#each visibleCloudPresets as preset (preset.id)}
          <button
            type="button"
            class="preset-chip"
            class:active={uploadDraft.presetId === preset.id}
            aria-label={`一键套用 ${preset.name} 预设`}
            onclick={() => applyCloudNasPreset(preset)}
          >
            <span>{preset.name}</span>
            <small>{preset.provider === 'webdav' ? 'WebDAV' : 'S3'}</small>
          </button>
        {/each}
      </div>

      {#if activeCloudPreset}
        <div class="preset-hint-banner">
          <strong class="storage-label"><Icon name="info" size={13} /> {activeCloudPreset.name} 配置说明：</strong>
          <span>{activeCloudPreset.hint}</span>
        </div>
      {/if}
    </div>

    <div class="setting-row">
      <div>
        <strong>远程连接协议</strong>
        <p>WebDAV（各类 NAS / 坚果云 / Alist / Nextcloud）自动建目录；S3 兼容协议支持全系云厂商对象存储与 MinIO</p>
      </div>
      <div class="seg" role="tablist" aria-label="选择云盘或 NAS 连接协议">
        {#each UPLOAD_PROVIDERS as p (p.id)}
          <button
            type="button"
            class="seg-btn"
            class:active={uploadDraft.provider === p.id}
            role="tab"
            aria-selected={uploadDraft.provider === p.id}
            aria-label={`选择连接协议：${p.label}`}
            onclick={() => (uploadDraft = { ...uploadDraft, provider: p.id })}
          >
            {p.label}
          </button>
        {/each}
      </div>
    </div>

    {#if uploadDraft.provider !== 'none'}
      <div class="upload-grid">
        <label class="field-col">
          <span>
            {uploadDraft.provider === 'webdav'
              ? 'WebDAV 服务地址（NAS / 云盘 Endpoint）'
              : uploadDraft.provider === 's3_compatible'
                ? '对象存储 Endpoint 地址'
                : '自定义上传接口 URL'}
          </span>
          <input
            type="url"
            class="text-input mono"
            bind:value={uploadDraft.endpoint}
            placeholder={activeCloudPreset?.endpointPlaceholder ??
              (uploadDraft.provider === 'webdav'
                ? 'https://dav.jianguoyun.com/dav 或 http://192.168.1.100:5005'
                : uploadDraft.provider === 's3_compatible'
                  ? 'https://oss-cn-hangzhou.aliyuncs.com'
                  : 'https://img.example.com/api/v1/upload')}
            aria-label="云盘或 NAS 服务端点地址"
          />
        </label>

        {#if uploadDraft.provider === 's3_compatible'}
          <label class="field-col">
            <span>存储桶名称 (Bucket)</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.bucket}
              placeholder="my-pinshot-bucket"
              aria-label="对象存储 Bucket 名称"
            />
          </label>

          <label class="field-col">
            <span>地域 (Region)</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.region}
              placeholder="auto / oss-cn-hangzhou / ap-guangzhou"
              aria-label="对象存储 Region 地域"
            />
          </label>
        {/if}

        {#if uploadDraft.provider === 'webdav' || uploadDraft.provider === 's3_compatible'}
          <label class="field-col">
            <span>远端存储目录前缀</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.pathPrefix}
              placeholder="PinShot"
              aria-label="远端存储目录前缀"
            />
          </label>

          <label class="field-col">
            <span>
              {activeCloudPreset?.accountLabel ??
                (uploadDraft.provider === 'webdav' ? '账号 / 邮箱（选填）' : 'AccessKey ID')}
            </span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.accessKeyOrUser}
              placeholder={uploadDraft.provider === 'webdav' ? 'NAS 用户名或云盘账号' : '输入 AccessKey ID'}
              aria-label="云盘账号或 AccessKey ID"
            />
          </label>

          <label class="field-col">
            <span>自定义公开访问域名 / CDN（图床分享选填）</span>
            <input
              type="url"
              class="text-input mono"
              bind:value={uploadDraft.publicBaseUrl}
              placeholder="https://img.example.com"
              aria-label="自定义公开访问或 CDN 域名"
            />
          </label>
        {:else}
          <label class="field-col">
            <span>图片表单字段名</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.customFormField}
              placeholder="file"
              aria-label="自定义图床文件表单字段名"
            />
          </label>

          <label class="field-col">
            <span>返回链接 JSON 路径</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.customResponsePath}
              placeholder="data.url"
              aria-label="自定义图床返回链接的 JSON 路径"
            />
          </label>

          <label class="field-col">
            <span>认证请求头名称（选填）</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={uploadDraft.customHeaderName}
              placeholder="Authorization 或 X-API-Key"
              aria-label="自定义图床认证请求头名称"
            />
          </label>
        {/if}

        <label class="field-col span-2">
          <span>
            {activeCloudPreset?.secretLabel ??
              (uploadDraft.provider === 'webdav'
                ? '密码 / 应用专用密码'
                : uploadDraft.provider === 's3_compatible'
                  ? 'SecretAccessKey 密钥'
                  : '认证 Token / API Key（选填）')}
          </span>
          <div class="secret-row">
            <input
              type="password"
              class="text-input mono"
              bind:value={uploadSecretInput}
              placeholder={uploadDraft.hasSecret
                ? '已安全保存密钥（留空保持不变）'
                : '仅加密存于本机系统钥匙串，绝不写入配置文件'}
              aria-label="输入云盘或 NAS 访问密码或密钥"
            />
            {#if uploadDraft.hasSecret && onSaveUploadConfig}
              <button
                type="button"
                class="btn btn-sm btn-danger"
                disabled={savingUploadConfig}
                aria-label={armedDangerAction === 'clear_upload_secret'
                  ? '再次点击确认清除已保存的云盘或 NAS 密钥'
                  : '清除已保存的云盘或 NAS 密钥'}
                onclick={() => triggerArmedDanger('clear_upload_secret', () => void handleSaveUpload(true))}
              >
                {armedDangerAction === 'clear_upload_secret' ? '确认清除？' : '清除密钥'}
              </button>
            {/if}
          </div>
        </label>
      </div>

      <div class="setting-row">
        <div>
          <strong>单文件上传后自动复制的链接格式</strong>
          <p>手动或自动上传成功后写入系统剪贴板，便于文档与 Markdown 粘贴</p>
        </div>
        <div class="seg" role="group" aria-label="选择上传后复制的链接格式">
          {#each UPLOAD_LINK_FORMATS as lf (lf.id)}
            <button
              type="button"
              class="seg-btn"
              class:active={uploadDraft.linkFormat === lf.id}
              aria-label={`选择上传链接格式：${lf.label}`}
              onclick={() => (uploadDraft = { ...uploadDraft, linkFormat: lf.id })}
            >
              {lf.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="toggles-grid">
        <label class="toggle-item">
          <input
            type="checkbox"
            checked={uploadDraft.syncImages ?? true}
            aria-label="增量同步范围包含图片和 GIF"
            onchange={(e) =>
              (uploadDraft = { ...uploadDraft, syncImages: e.currentTarget.checked })}
          />
          <span>同步图片与 GIF 到远端（images/ · gifs/）</span>
        </label>

        {#if uploadDraft.provider !== 'custom_http'}
          <label class="toggle-item">
            <input
              type="checkbox"
              checked={uploadDraft.syncVideos ?? false}
              aria-label="增量同步范围包含录屏视频"
              onchange={(e) =>
                (uploadDraft = { ...uploadDraft, syncVideos: e.currentTarget.checked })}
            />
            <span>同步高清录屏视频到远端（videos/，单文件 ≤ 512MB）</span>
          </label>

          <label class="toggle-item">
            <input
              type="checkbox"
              checked={uploadDraft.syncClipboard ?? false}
              aria-label="增量同步范围包含剪贴板历史与图片"
              onchange={(e) =>
                (uploadDraft = { ...uploadDraft, syncClipboard: e.currentTarget.checked })}
            />
            <span>同步剪贴板历史（自动过滤敏感阅后即焚条目，跨设备可拉取合并）</span>
          </label>
        {/if}

        <label class="toggle-item">
          <input
            type="checkbox"
            bind:checked={uploadDraft.autoUploadOnCapture}
            aria-label="截图完成后自动上传并复制链接"
          />
          <span>截图完成后自动上传并复制链接</span>
        </label>

        {#if uploadDraft.provider !== 'custom_http'}
          <label class="toggle-item">
            <input
              type="checkbox"
              checked={uploadDraft.autoSyncVideos ?? false}
              aria-label="录屏结束后自动后台同步到云盘或 NAS"
              onchange={(e) =>
                (uploadDraft = { ...uploadDraft, autoSyncVideos: e.currentTarget.checked })}
            />
            <span>录屏完成后自动后台同步到云盘 / NAS</span>
          </label>

          <label class="toggle-item">
            <input
              type="checkbox"
              checked={uploadDraft.autoSyncClipboard ?? false}
              aria-label="剪贴板新增非敏感内容时自动后台同步"
              onchange={(e) =>
                (uploadDraft = { ...uploadDraft, autoSyncClipboard: e.currentTarget.checked })}
            />
            <span>剪贴板新增非敏感内容时自动后台同步</span>
          </label>
        {/if}

        {#if uploadDraft.provider === 's3_compatible'}
          <label class="toggle-item">
            <input
              type="checkbox"
              bind:checked={uploadDraft.pathStyle}
              aria-label="对象存储启用 Path-Style 路径模式"
            />
            <span>启用 Path-Style 路径访问（MinIO / R2 推荐开启；OSS / COS / OBS / 七牛云关闭）</span>
          </label>
        {/if}
      </div>

      <div class="upload-actions">
        {#if uploadDirty}
          <span class="dirty-pill">有未保存更改</span>
        {/if}
        {#if onSaveUploadConfig}
          <button
            type="button"
            class="btn btn-primary"
            disabled={savingUploadConfig || testingUploadConfig}
            aria-label="保存云盘账号与 NAS 配置及密钥"
            onclick={() => handleSaveUpload(false)}
          >
            <Icon name={savingUploadConfig ? 'loader' : 'save'} size={13} />
            {savingUploadConfig ? '正在保存…' : '保存云盘 / NAS 配置'}
          </button>
        {/if}
        {#if onTestUploadConfig}
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testingUploadConfig || savingUploadConfig || !uploadDraft.endpoint.trim()}
            aria-label="测试云盘或 NAS 连接是否通畅"
            onclick={handleTestUpload}
          >
            <Icon name={testingUploadConfig ? 'loader' : 'refresh'} size={13} />
            {testingUploadConfig ? '测试连接中…' : '测试连接'}
          </button>
        {/if}
        {#if onSyncCloudNas}
          <button
            type="button"
            class="btn btn-secondary"
            disabled={syncingCloudNas || savingUploadConfig || !uploadDraft.endpoint.trim()}
            aria-label="立即将本地图片、视频与剪贴板增量同步到云盘或 NAS"
            onclick={handleSyncNow}
          >
            <Icon name={syncingCloudNas ? 'loader' : 'cloud'} size={13} />
            {syncingCloudNas ? '正在增量同步…' : '立即增量同步'}
          </button>
        {/if}
        {#if onPullCloudClipboard && uploadDraft.provider !== 'custom_http'}
          <button
            type="button"
            class="btn btn-secondary"
            disabled={pullingCloudClipboard || savingUploadConfig || !uploadDraft.endpoint.trim()}
            aria-label="从云盘或 NAS 拉取并合并剪贴板历史记录"
            onclick={handlePullClipboardNow}
          >
            <Icon name={pullingCloudClipboard ? 'loader' : 'download'} size={13} />
            {pullingCloudClipboard ? '拉取合并中…' : '拉取云端剪贴板'}
          </button>
        {/if}
      </div>
    {/if}
  </section>

  <!-- BYO Screen In-Place Translation Settings -->
  <section class="card block">
    <div class="block-head-row">
      <div>
        <h3>屏幕外语原位覆盖翻译（自带本地模型 / 接口密钥）</h3>
        <p class="hint-line">
          在 OCR 识字工作台中一键将外文界面、报错弹窗或文档原地替换为排版一致的中文译文；支持本地 Ollama 零费用离线翻译，密钥仅安全保存在系统凭据库中。
        </p>
      </div>
      {#if !isPro}<span class="badge-pro">PRO</span>{/if}
    </div>

    <div class="setting-row">
      <div>
        <strong>启用屏幕原位翻译</strong>
        <p>默认关闭不联网；仅在您主动点击「原位覆盖翻译」时请求下方配置的本地或自有接口</p>
      </div>
      <label class="toggle-item">
        <input
          type="checkbox"
          bind:checked={translationDraft.enabled}
          aria-label="开启屏幕外语原位覆盖翻译"
          onchange={() => {
            if (translationDraft.enabled && translationDraft.provider === 'none') {
              translationDraft = { ...translationDraft, provider: 'openai_compatible' };
            }
          }}
        />
        <span>{translationDraft.enabled ? '已开启' : '未开启'}</span>
      </label>
    </div>

    {#if translationDraft.enabled}
      <div class="setting-row">
        <div>
          <strong>常用接口一键预设</strong>
          <p>点击预设自动填充服务地址与默认模型名，再按需填入 API Key</p>
        </div>
        <div class="inline-controls">
          {#each TRANSLATION_PRESETS as preset (preset.id)}
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              aria-label={`应用 ${preset.label} 翻译接口预设`}
              onclick={() => applyTranslationPreset(preset)}
            >
              {preset.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting-row">
        <div>
          <strong>接口协议类型</strong>
          <p>支持所有兼容 OpenAI Chat Completions 协议的本地/云端模型与 DeepL</p>
        </div>
        <div class="seg">
          {#each TRANSLATION_PROVIDERS as tp (tp.id)}
            <button
              type="button"
              class="seg-btn"
              class:active={translationDraft.provider === tp.id}
              aria-label={`选择翻译接口协议：${tp.label}`}
              onclick={() => (translationDraft = { ...translationDraft, provider: tp.id })}
            >
              {tp.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="upload-grid">
        <label class="field-col">
          <span>接口地址（支持 https:// 或本地 http://127.0.0.1）</span>
          <input
            type="text"
            class="text-input mono"
            bind:value={translationDraft.endpoint}
            placeholder="http://127.0.0.1:11434/v1"
            aria-label="输入翻译服务接口地址"
          />
        </label>

        {#if translationDraft.provider === 'openai_compatible'}
          <label class="field-col">
            <span>模型名称</span>
            <input
              type="text"
              class="text-input mono"
              bind:value={translationDraft.model}
              placeholder="qwen2.5:7b / deepseek-chat / gpt-4o-mini"
              aria-label="输入翻译模型名称"
            />
          </label>
        {/if}

        <label class="field-col">
          <span>默认目标语言</span>
          <select
            class="select-input"
            bind:value={translationDraft.targetLang}
            aria-label="选择屏幕原位翻译默认目标语言"
          >
            <option value="zh-CN">简体中文 (zh-CN)</option>
            <option value="zh-TW">繁體中文 (zh-TW)</option>
            <option value="en">English (en)</option>
            <option value="ja">日本語 (ja)</option>
            <option value="ko">한국어 (ko)</option>
          </select>
        </label>

        <label class="field-col">
          <span>
            API Key（本地 Ollama 可留空 · {translationDraft.hasSecret ? '已加密保存' : '未保存'}）
          </span>
          <div class="inline-controls">
            <input
              type="password"
              class="text-input mono"
              bind:value={translationSecretInput}
              placeholder={translationDraft.hasSecret
                ? '已保存至系统凭据库（留空保持不变）'
                : '输入 API Key / DeepL Auth Key'}
              aria-label="输入翻译接口 API Key"
            />
            {#if translationDraft.hasSecret}
              <button
                type="button"
                class="btn btn-sm btn-danger"
                disabled={savingTranslationConfig}
                aria-label={armedDangerAction === 'clear_translation_secret'
                  ? '再次点击确认清除已保存的翻译 API Key'
                  : '从系统凭据库清除已保存的翻译 API Key'}
                onclick={() =>
                  triggerArmedDanger('clear_translation_secret', () => void handleSaveTranslation(true))}
              >
                {armedDangerAction === 'clear_translation_secret' ? '确认清除？' : '清除密钥'}
              </button>
            {/if}
          </div>
        </label>
      </div>

      <div class="upload-actions">
        {#if translationDirty}
          <span class="dirty-pill">有未保存更改</span>
        {/if}
        {#if onSaveTranslationConfig}
          <button
            type="button"
            class="btn btn-primary"
            disabled={savingTranslationConfig || testingTranslationConfig}
            aria-label="保存屏幕原位翻译配置与密钥"
            onclick={() => handleSaveTranslation(false)}
          >
            <Icon name={savingTranslationConfig ? 'loader' : 'save'} size={13} />
            {savingTranslationConfig ? '正在保存…' : '保存翻译配置'}
          </button>
        {/if}
        {#if onTestTranslationConfig}
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testingTranslationConfig || savingTranslationConfig || !translationDraft.endpoint.trim()}
            aria-label="发送示例英文短句测试翻译接口连接"
            onclick={handleTestTranslation}
          >
            {testingTranslationConfig ? '测试连接中…' : '🧪 测试翻译连接'}
          </button>
        {/if}
      </div>
    {:else if settings.translationConfig?.enabled && onSaveTranslationConfig}
      <div class="upload-actions">
        <button
          type="button"
          class="btn btn-primary"
          disabled={savingTranslationConfig}
          aria-label="保存并关闭屏幕原位翻译"
          onclick={() => handleSaveTranslation(false)}
        >
          <Icon name={savingTranslationConfig ? 'loader' : 'save'} size={13} />
          {savingTranslationConfig ? '正在保存…' : '保存关闭设置'}
        </button>
      </div>
    {/if}
  </section>

  <!-- Native Recording Defaults -->
  <section id="sec-recording" class="card block">
    <h3 class="heading-with-icon"><Icon name="video" size={15} /> 原生硬件录屏与 GIF 预设</h3>

    <div class="setting-row">
      <div>
        <strong>录屏完成后工作流（演播室精编 / 极速分享）</strong>
        <p>演播室模式自动进入多轨剪辑台并生成点击缩放；极速分享模式停止后直接上传图床或复制文件路径</p>
      </div>
      <div class="seg">
        {#each [['studio', '演播室精编'], ['instant', '极速分享']] as [wfId, wfLabel]}
          <button
            type="button"
            class="seg-btn"
            class:active={(settings.recordingWorkflowMode ?? 'studio') === wfId}
            aria-label={`设置录屏工作流为 ${wfLabel}`}
            onclick={() => patch('recordingWorkflowMode', wfId as 'studio' | 'instant')}
          >
            {wfLabel}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认录屏模式（快捷键 Ctrl+Shift+R）</strong>
        <p>可随时选择立即全屏录屏，或先框选指定屏幕区域再开始录制</p>
      </div>
      <div class="seg">
        {#each RECORDING_MODES as rm}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.recordingMode === rm.id}
            aria-label={`设置默认录屏模式为 ${rm.label}`}
            onclick={() => patch('recordingMode', rm.id)}
          >
            {rm.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>视频硬件编码器</strong>
        <p>系统原生硬件加速直出，免装扩展即可流畅录制高清 MP4</p>
      </div>
      <div class="seg">
        {#each CODECS as c}
          <button
            type="button"
            class="seg-btn"
            class:active={settings.videoCodecPreset === c.id}
            aria-label={`选择录屏编码器 ${c.label}`}
            onclick={() => patch('videoCodecPreset', c.id)}
          >
            {c.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>默认分辨率档位与倒计时</strong>
        <p>不强制拉伸低分屏，严格偶数像素对齐</p>
      </div>
      <div class="inline-controls">
        <div class="seg">
          {#each QUALITIES as q}
            <button
              type="button"
              class="seg-btn"
              class:active={settings.videoQualityPreset === q.id}
              aria-label={`选择录屏分辨率 ${q.label}`}
              onclick={() => patch('videoQualityPreset', q.id)}
            >
              {q.label}
            </button>
          {/each}
        </div>

        <div class="seg">
          {#each [0, 3, 5] as sec}
            <button
              type="button"
              class="seg-btn"
              class:active={settings.recordCountdownSeconds === sec}
              aria-label={sec === 0 ? '关闭录屏倒计时' : `录屏倒计时 ${sec} 秒`}
              onclick={() => patch('recordCountdownSeconds', sec)}
            >
              {sec === 0 ? '无倒计时' : `${sec}秒`}
            </button>
          {/each}
        </div>
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>录屏帧率与区域 GIF 预设</strong>
        <p>MP4 支持 30/60 FPS 原生录制；区域 GIF 支持自定义帧率与最大录制时长</p>
      </div>
      <div class="inline-controls">
        <div class="seg" role="group" aria-label="选择 MP4 录屏帧率">
          {#each [30, 60] as fps}
            <button
              type="button"
              class="seg-btn mono"
              class:active={settings.recordingFps === fps}
              aria-label={`设置 MP4 录屏帧率为 ${fps} FPS`}
              onclick={() => patch('recordingFps', fps)}
            >
              {fps} FPS
            </button>
          {/each}
        </div>

        <div class="seg" role="group" aria-label="选择区域 GIF 录制帧率">
          {#each [8, 10, 12, 15] as gfps}
            <button
              type="button"
              class="seg-btn mono"
              class:active={settings.gifFps === gfps}
              aria-label={`设置区域 GIF 帧率为 ${gfps} FPS`}
              onclick={() => patch('gifFps', gfps)}
            >
              GIF {gfps}fps
            </button>
          {/each}
        </div>

        <div class="seg" role="group" aria-label="选择区域 GIF 最大录制时长">
          {#each [10, 15, 20, 30] as gsec}
            <button
              type="button"
              class="seg-btn mono"
              class:active={settings.gifMaxDurationSec === gsec}
              aria-label={`设置区域 GIF 最大录制时长 ${gsec} 秒`}
              onclick={() => patch('gifMaxDurationSec', gsec)}
            >
              {gsec}s
            </button>
          {/each}
        </div>
      </div>
    </div>

    <div class="setting-row">
      <div>
        <strong>麦克风输入设备</strong>
        <p>选择用于讲解录屏的指定麦克风，默认自动跟随系统首选音频输入</p>
      </div>
      <div class="inline-controls">
        <select
          class="select-input"
          value={settings.preferredMicDeviceId ?? ''}
          aria-label="选择录屏麦克风输入设备"
          onchange={(e) => {
            const val = e.currentTarget.value.trim();
            patch('preferredMicDeviceId', val.length > 0 ? val : null);
          }}
        >
          <option value="">系统默认麦克风</option>
          {#each audioInputDevices as dev (dev.id)}
            <option value={dev.id}>
              {dev.name}{dev.isDefault ? '（系统默认）' : ''}
            </option>
          {/each}
        </select>
        {#if onRefreshAudioDevices}
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            disabled={refreshingAudioDevices}
            aria-label="刷新麦克风输入设备列表"
            onclick={onRefreshAudioDevices}
          >
            {refreshingAudioDevices ? '扫描中…' : '🔄 刷新设备'}
          </button>
        {/if}
      </div>
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.recordingSystemAudio}
          aria-label="录屏默认采集系统音频"
          onchange={(e) => patch('recordingSystemAudio', e.currentTarget.checked)}
        />
        <span>录屏默认采集系统音频</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.recordingMicrophone}
          aria-label="录屏默认开启麦克风讲解"
          onchange={(e) => patch('recordingMicrophone', e.currentTarget.checked)}
        />
        <span>录屏默认开启麦克风收音</span>
      </label>

      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.showRecordingBorder}
          aria-label="区域录屏或 GIF 录制时显示外置高亮边框"
          onchange={(e) => patch('showRecordingBorder', e.currentTarget.checked)}
        />
        <span>录制区域显示高亮边框（外置防遮挡，不录进画面）</span>
      </label>

      <label class="toggle-item toggle-item-wide">
        <input
          type="checkbox"
          checked={settings.excludeSelfFromRecording}
          aria-label="录屏和 GIF 时自动隐藏瞬贴自身窗口不录进视频"
          onchange={(e) => patch('excludeSelfFromRecording', e.currentTarget.checked)}
        />
        <span class="toggle-copy">
          <strong>录屏 / GIF 时不录软件自身窗口</strong>
          <small>开启后录制全屏、区域视频或 GIF 时会自动隐藏控制条、录制边框、主窗口与贴图（你仍可在屏幕上看到并操作控制条，但不会出现在录出的视频里）</small>
        </span>
      </label>
    </div>
  </section>

  <!-- Optional On-Demand All-Format Media Extension Package -->
  <section class="card block plugin-card">
    <div class="setting-row">
      <div>
        <div class="title-with-badge">
          <h3>全格式影音与导出扩展包</h3>
          <span class="tag-optional mono">{ffmpegGuide.estimatedSizeLabel || '约 100 MB'}</span>
          <span
            class={ffmpegStatus.installed
              ? ffmpegStatus.meetsMinVersion === false
                ? 'tag-warn'
                : 'badge-free'
              : 'tag-optional'}
          >
            {#if ffmpegStatus.installed && ffmpegStatus.meetsMinVersion === false}
              建议更新
            {:else if ffmpegStatus.installed}
              已安装
            {:else}
              未安装 · 按需启用
            {/if}
          </span>
        </div>
        <p>
          <strong>基础功能开箱即用</strong>（高清录屏、压缩、封面提取与区域动图无需安装插件）。
          按需安装本扩展包后，可解锁更多视频与无损音乐格式播放、音频提取及更多视频导出格式。
        </p>
      </div>
      <div class="ffmpeg-head-actions">
        {#if downloadingFfmpeg && onCancelFfmpegDownload}
          <button
            type="button"
            class="btn btn-secondary"
            aria-label="取消正在进行的扩展包下载"
            onclick={onCancelFfmpegDownload}
          >
            取消下载
          </button>
        {:else if (!ffmpegStatus.installed || ffmpegStatus.meetsMinVersion === false) && onDownloadOfficialFfmpeg && ffmpegGuide.autoDownloadSupported}
          <button
            type="button"
            class="btn btn-primary"
            disabled={downloadingFfmpeg || detectingFfmpeg || installingFfmpeg}
            aria-label="一键下载并安装全格式影音扩展包"
            onclick={onDownloadOfficialFfmpeg}
          >
            {ffmpegStatus.installed
              ? `一键更新 (${ffmpegGuide.estimatedSizeLabel || '约 100 MB'})`
              : `一键安装 (${ffmpegGuide.estimatedSizeLabel || '约 100 MB'})`}
          </button>
        {:else if ffmpegStatus.installed}
          <button
            type="button"
            class="btn btn-danger"
            aria-label={armedDangerAction === 'uninstall_ffmpeg'
              ? '再次点击确认卸载或停用全格式影音扩展包'
              : '卸载全格式影音扩展包释放空间'}
            onclick={() => triggerArmedDanger('uninstall_ffmpeg', onUninstallFfmpeg)}
          >
            {armedDangerAction === 'uninstall_ffmpeg'
              ? '确认卸载？'
              : ffmpegStatus.sourceKind === 'system'
                ? '停用扩展'
                : '卸载释放空间'}
          </button>
        {/if}
      </div>
    </div>

    {#if downloadingFfmpeg && ffmpegDownloadProgress}
      <div class="ffmpeg-dl-progress" role="status" aria-live="polite">
        <div class="ffmpeg-dl-track">
          <div
            class="ffmpeg-dl-fill"
            style={`width: ${Math.max(2, Math.min(100, ffmpegDownloadProgress.percent))}%;`}
          ></div>
        </div>
        <div class="ffmpeg-dl-meta mono">
          <span>{ffmpegDownloadProgress.message || '正在下载全格式影音扩展包…'}</span>
          <span>{Math.round(ffmpegDownloadProgress.percent)}%</span>
        </div>
      </div>
    {/if}

    {#if ffmpegStatus.installed}
      <div class="plugin-installed">
        <div class="plugin-meta">
          <div>
            <strong>状态正常：</strong>已解锁全格式音视频播放、多音轨切换、进度条缩略图预览及更多音频/视频导出能力。
          </div>
        </div>
      </div>
    {/if}

    <details class="ffmpeg-adv-sha">
      <summary>高级选项：本机组件检测或手动导入扩展文件</summary>
      <div class="plugin-install-form">
        <div class="ffmpeg-head-actions">
          {#if onDetectSystemFfmpeg}
            <button
              type="button"
              class="btn btn-soft"
              disabled={detectingFfmpeg || downloadingFfmpeg}
              aria-label="自动检测本机已有的影音扩展组件"
              onclick={onDetectSystemFfmpeg}
            >
              {detectingFfmpeg ? '检测中…' : '自动检测本机组件'}
            </button>
          {/if}
          {#if onPickFfmpegBinary && onEnableSystemFfmpeg}
            <button
              type="button"
              class="btn btn-secondary"
              disabled={installingFfmpeg || downloadingFfmpeg}
              aria-label="手动导入本地影音扩展组件文件"
              onclick={handlePickAndEnableLocalFfmpeg}
            >
              导入本地扩展文件
            </button>
          {/if}
        </div>

        {#if ffmpegStatus.detectedSystemCandidates && ffmpegStatus.detectedSystemCandidates.length > 0}
          <div class="detected-list">
            <div class="detected-title">检测到本机可用扩展组件（点击启用，不额外占用磁盘空间）：</div>
            {#each ffmpegStatus.detectedSystemCandidates as cand (cand.path)}
              <div class="detected-row">
                <div class="detected-meta">
                  <strong class="mono">{cand.path}</strong>
                </div>
                {#if onEnableSystemFfmpeg}
                  <button
                    type="button"
                    class="btn btn-sm btn-primary"
                    disabled={installingFfmpeg || (ffmpegStatus.installed && ffmpegStatus.binaryPath === cand.path)}
                    aria-label="启用本机影音扩展组件"
                    onclick={() => onEnableSystemFfmpeg(cand.path)}
                  >
                    {ffmpegStatus.installed && ffmpegStatus.binaryPath === cand.path ? '已启用' : '启用'}
                  </button>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        {#if !ffmpegStatus.installed}
          <div class="plugin-path-row">
            <input
              type="text"
              class="text-input"
              bind:value={ffmpegSourceInput}
              placeholder="选择本地扩展组件文件路径"
              aria-label="输入本地扩展组件文件路径"
            />
            {#if onPickFfmpegBinary}
              <button
                type="button"
                class="btn btn-secondary"
                aria-label="浏览选择本地扩展组件文件"
                onclick={handleBrowseFfmpeg}
              >
                浏览文件
              </button>
            {/if}
          </div>
          <input
            type="text"
            class="text-input mono"
            bind:value={ffmpegSha256Input}
            maxlength="64"
            placeholder="校验码（64 位防篡改摘要，可选高级导入）"
            aria-label="输入 64 位扩展包完整性校验码"
          />
          <div class="plugin-submit-row">
            <span class="sha-hint" class:ok={isValidSha256}>
              {isValidSha256
                ? '✓ 校验码格式有效，可导入安装'
                : `需填写完整 64 位校验码（当前 ${ffmpegSha256Input.trim().length}/64 位）`}
            </span>
            <button
              type="button"
              class="btn btn-primary"
              disabled={installingFfmpeg || !ffmpegSourceInput.trim() || !isValidSha256}
              aria-label="校验并导入影音扩展包"
              onclick={() => onInstallFfmpeg(ffmpegSourceInput.trim(), ffmpegSha256Input.trim().toLowerCase())}
            >
              {installingFfmpeg ? '校验安装中…' : '导入并校验安装'}
            </button>
          </div>
        {/if}
      </div>
    </details>
  </section>

  <!-- Global Hotkeys -->
  <section id="sec-hotkeys" class="card block">
    <div class="setting-row">
      <div>
        <h3 class="heading-with-icon"><Icon name="keyboard" size={15} /> 全局快捷键</h3>
        <p>在任意软件界面一键触发；如与其他应用冲突会显示提醒</p>
      </div>
      <button
        type="button"
        class="btn btn-sm"
        class:btn-danger={armedDangerAction === 'reset_hotkeys'}
        class:btn-secondary={armedDangerAction !== 'reset_hotkeys'}
        aria-label={armedDangerAction === 'reset_hotkeys'
          ? '再次点击确认恢复全部默认快捷键'
          : '恢复全部默认快捷键'}
        onclick={() => triggerArmedDanger('reset_hotkeys', onResetHotkeys)}
      >
        {armedDangerAction === 'reset_hotkeys' ? '确认恢复默认？' : '恢复默认'}
      </button>
    </div>

    <div class="hotkey-list">
      {#each settings.hotkeys as hk (hk.action)}
        {@const report = getHotkeyReport(hk.action)}
        {@const conflictMsg = report?.conflictMessage || hk.conflictMessage}
        <div class="hotkey-row">
          <div class="hk-left">
            <div class="hk-title-row">
              <strong>{hk.label}</strong>
              {#if !hk.enabled}
                <span class="hk-badge off">已停用</span>
              {:else if conflictMsg}
                <span class="hk-badge warn">冲突</span>
              {:else if report && !report.registered}
                <span class="hk-badge off">未注册</span>
              {:else}
                <span class="hk-badge ok">已生效</span>
              {/if}
            </div>
            {#if conflictMsg}
              <div class="conflict">{conflictMsg}</div>
            {/if}
            {#if editingHotkeyAction === hk.action && recordingKeyHint}
              <div class="rec-hint">{recordingKeyHint}</div>
            {/if}
          </div>

          <div class="hotkey-controls">
            {#if editingHotkeyAction === hk.action}
              <input
                bind:this={hotkeyInputEl}
                type="text"
                class="hk-input mono"
                readonly
                value={formatShortcutForDisplay(editingShortcutDraft)}
                placeholder="请按下新快捷键…"
                aria-label={`录制 ${hk.label} 的新快捷键组合`}
                onkeydown={(e) => handleRecordShortcutKeyDown(e, hk.action, hk.enabled)}
              />
              <button
                type="button"
                class="btn btn-sm btn-primary"
                aria-label={`保存 ${hk.label} 新快捷键`}
                onclick={() => saveEditHotkey(hk.action, hk.enabled)}
              >
                保存
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label={`取消修改 ${hk.label} 快捷键`}
                onclick={() => {
                  editingHotkeyAction = null;
                  recordingKeyHint = '';
                }}
              >
                取消
              </button>
            {:else}
              <kbd class="mono">{formatShortcutForDisplay(hk.shortcut)}</kbd>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label={`点击录入 ${hk.label} 的新快捷键`}
                onclick={() => startEditHotkey(hk.action, hk.shortcut)}
              >
                录入修改
              </button>
            {/if}

            <input
              type="checkbox"
              checked={hk.enabled}
              aria-label={`启用或停用 ${hk.label} 全局快捷键`}
              onchange={(e) => toggleHotkeyItem(hk.action, hk.shortcut, e.currentTarget.checked)}
            />
          </div>
        </div>
      {/each}
    </div>
  </section>

  <!-- About, Support, Updates & Privacy Withdrawal -->
  <section id="sec-about" class="card block">
    <h3 class="heading-with-icon"><Icon name="info" size={15} /> 关于 {APP_DISPLAY_NAME} 与合规支持</h3>

    <div class="about-grid">
      <div><span class="muted">应用版本</span><strong class="mono">v{APP_VERSION} ({APP_IDENTIFIER})</strong></div>
      <div><span class="muted">官网主页</span><strong class="mono selectable">fwpt.cn</strong></div>
      <div><span class="muted">备案信息</span><strong class="mono">{DEVELOPER_ENTITY_ICP}</strong></div>
      <div><span class="muted">技术支持与退款邮箱</span><strong class="mono selectable">{SUPPORT_EMAIL}</strong></div>
    </div>

    <div class="setting-row">
      <div>
        <strong>在线授权服务器地址</strong>
        <p>默认连接官方授权网关 <code>https://fwpt.cn/pinshot-api</code>（用于账号同步、离线状态刷新与换机解绑；企业私有部署可自定义）</p>
      </div>
      <input
        type="url"
        class="text-input mono"
        bind:value={licenseServerUrlDraft}
        placeholder="https://fwpt.cn/pinshot-api"
        aria-label="配置在线授权服务器地址"
        oninput={() => (pendingLicenseServerUrl = null)}
        onchange={commitLicenseServerUrl}
        onblur={commitLicenseServerUrl}
        onkeydown={(e) => {
          if (!e.isComposing && e.keyCode !== 229 && e.key === 'Enter') {
            e.currentTarget.blur();
          }
        }}
      />
    </div>

    <div class="toggles-grid">
      <label class="toggle-item">
        <input
          type="checkbox"
          checked={settings.autoCheckUpdates !== false}
          aria-label="启动时自动检查瞬贴 PinShot 新版本更新"
          onchange={(e) => patch('autoCheckUpdates', e.currentTarget.checked)}
        />
        <span>启动时自动检查新版本更新（优先国内镜像 fwpt.cn）</span>
      </label>
    </div>

    <div class="about-actions">
      <button
        type="button"
        class="btn btn-secondary"
        disabled={checkingUpdate}
        aria-label="检查瞬贴 PinShot 新版本更新"
        onclick={onCheckUpdate}
      >
        {checkingUpdate ? '检查新版本中…' : '检查新版本'}
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="打开瞬贴 PinShot 官网与更新日志"
        onclick={() => onOpenUrl(LANDING_PAGE_URL)}
      >
        官网与反馈 ↗
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="在软件内查看瞬贴 PinShot 用户服务协议"
        onclick={() => onOpenLegalDoc('terms')}
      >
        用户服务协议
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="在软件内查看隐私政策与双清单"
        onclick={() => onOpenLegalDoc('privacy')}
      >
        隐私政策与双清单
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        aria-label="重新播放新手使用引导"
        onclick={onReplayOnboarding}
      >
        重播新手引导
      </button>
      <button
        type="button"
        class="btn btn-soft"
        aria-label="复制已脱敏的环境诊断报告到剪贴板"
        onclick={onCopyDiagnostics}
      >
        复制脱敏诊断报告
      </button>
      {#if onOpenFeedback}
        <button
          type="button"
          class="btn btn-primary"
          aria-label="打开在线意见反馈与官方回复窗口"
          onclick={onOpenFeedback}
        >
          在线意见反馈与工单
        </button>
      {/if}
      {#if onDiagnosticEmailFeedback}
        <button
          type="button"
          class="btn btn-primary"
          aria-label="一键复制脱敏诊断报告并打开邮件反馈"
          onclick={onDiagnosticEmailFeedback}
        >
          📧 一键复制诊断并邮件反馈
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-danger"
        aria-label="撤回隐私政策同意并停止使用"
        onclick={() => (showWithdrawConfirm = true)}
      >
        撤回隐私同意
      </button>
    </div>

    {#if updateResult}
      <div class="update-banner" class:has-update={updateResult.hasUpdate} role="status">
        <div class="update-info">
          <strong>{formatUpdateSummary(updateResult)}</strong>
          {#if updateResult.notes}
            <span>{updateResult.notes}</span>
          {/if}
        </div>
        {#if updateResult.hasUpdate}
          <div class="update-btns">
            {#if onInstallUpdate}
              <button
                type="button"
                class="btn btn-sm btn-primary"
                disabled={installingUpdate}
                aria-label="一键自动下载并安装瞬贴 PinShot 最新版本"
                onclick={onInstallUpdate}
              >
                {installingUpdate ? '正在下载并安装更新…' : '⬇ 一键自动下载并更新'}
              </button>
            {/if}
            {#if updateResult.releaseUrl}
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                aria-label="前往官网手动下载新版本安装包（绿色便携版适用）"
                onclick={() => onOpenUrl(updateResult.releaseUrl)}
              >
                去官网手动下载 ↗
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    {#if showWithdrawConfirm}
      <div class="withdraw-box">
        <p>撤回隐私政策同意后，应用将停用全局快捷键与托盘捕获，并在下次启动时重新请求您的授权。您的授权记录保留在系统凭据库中不会丢失。</p>
        <div class="withdraw-btns">
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            aria-label="取消撤回隐私同意"
            onclick={() => (showWithdrawConfirm = false)}
          >
            取消
          </button>
          <button
            type="button"
            class="btn btn-sm btn-danger"
            aria-label="确认撤回隐私政策同意"
            onclick={() => {
              showWithdrawConfirm = false;
              onWithdrawConsent();
            }}
          >
            确认撤回
          </button>
        </div>
      </div>
    {/if}
  </section>

  {#if showFileAssocModal}
    <PhotoFileAssocModal
      onClose={() => (showFileAssocModal = false)}
      onNotify={(msg) => {
        fileAssocBanner = msg;
      }}
    />
  {/if}
</div>

<style>
  .tab-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: var(--page-max-width);
  }

  .settings-jump-nav {
    position: sticky;
    top: 0;
    z-index: 10;
    padding: 7px 10px;
    border-radius: var(--radius-md);
    background: var(--bg-glass);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    display: flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
  }

  .jump-pill {
    height: 26px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    color: var(--text-secondary);
    background: var(--bg-input);
    border: 1px solid transparent;
  }

  .jump-pill:hover {
    color: var(--brand-text);
    background: var(--brand-soft);
    border-color: var(--brand-ring);
  }

  .target-pill-inner,
  .storage-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 700;
  }

  .block {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .setting-row p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .preview {
    color: var(--brand-text) !important;
  }

  .heading-with-icon {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .btn-icon-row {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .ocr-install-box {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 13px 15px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .ocr-install-copy {
    flex: 1;
    min-width: 240px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ocr-install-copy strong {
    font-size: 13px;
    color: var(--text-primary);
  }

  .ocr-install-copy p {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .ocr-action-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ocr-progress-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 4px;
  }

  .ocr-progress-track {
    flex: 1;
    max-width: 280px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }

  .ocr-progress-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--brand-primary);
    transition: width 0.2s ease;
  }

  .ocr-progress-text {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .seg {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 2px;
    border-radius: 7px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .dirty-pill {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border-radius: 99px;
    font-size: 11px;
    font-weight: 600;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .seg-btn {
    height: 27px;
    padding: 0 10px;
    border-radius: 5px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .seg-btn.active {
    background: var(--brand-primary);
    color: #ffffff;
    font-weight: 600;
  }

  .inline-controls {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .toggles-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 8px;
  }

  .toggle-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-input);
    font-size: 12.5px;
    cursor: pointer;
  }

  .toggle-item-wide {
    grid-column: 1 / -1;
    align-items: flex-start;
  }

  .toggle-item-wide input[type='checkbox'] {
    margin-top: 3px;
    flex-shrink: 0;
  }

  .toggle-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .toggle-copy strong {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .toggle-copy small {
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-secondary);
  }

  .text-input,
  .select-input {
    min-width: 260px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .select-input {
    min-width: 220px;
    max-width: 320px;
  }

  .update-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
  }

  .update-banner.has-update {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .update-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .update-info span {
    color: var(--text-secondary);
  }

  .update-btns {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .plugin-card {
    border-color: var(--border-strong);
  }

  .ffmpeg-head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  .tag-warn {
    font-size: 10.5px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 5px;
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .ffmpeg-dl-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .ffmpeg-dl-track {
    height: 7px;
    border-radius: 99px;
    background: var(--border-subtle);
    overflow: hidden;
  }

  .ffmpeg-dl-fill {
    height: 100%;
    border-radius: 99px;
    background: var(--brand-primary);
    transition: width 140ms ease;
  }

  .ffmpeg-dl-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .ffmpeg-adv-sha {
    padding: 8px 12px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .ffmpeg-adv-sha summary {
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    list-style-position: inside;
  }

  .ffmpeg-adv-sha[open] summary {
    margin-bottom: 10px;
    color: var(--text-primary);
  }

  .title-with-badge {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 4px;
  }

  .tag-optional {
    font-size: 10.5px;
    padding: 1px 7px;
    border-radius: 4px;
    background: var(--bg-input);
    color: var(--text-muted);
    border: 1px solid var(--border-subtle);
  }

  .plugin-installed {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    flex-wrap: wrap;
  }

  .plugin-meta {
    font-size: 11px;
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .plugin-install-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .plugin-path-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .plugin-path-row .text-input {
    flex: 1;
    min-width: 220px;
  }

  .plugin-submit-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sha-hint {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .sha-hint.ok {
    color: var(--status-success);
    font-weight: 600;
  }

  .detected-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .detected-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--brand-text);
  }

  .detected-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .detected-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11.5px;
  }

  .hk-left {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .hk-title-row {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .hk-badge {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 99px;
  }

  .hk-badge.ok {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .hk-badge.warn {
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .hk-badge.off {
    background: var(--bg-card);
    color: var(--text-muted);
    border: 1px solid var(--border-subtle);
  }

  .rec-hint {
    font-size: 11px;
    color: var(--brand-text);
  }

  .hotkey-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .hotkey-row {
    padding: 9px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .conflict {
    margin-left: 8px;
    font-size: 11px;
    color: var(--status-danger);
    font-weight: 600;
  }

  .hotkey-controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hotkey-controls kbd {
    padding: 3px 8px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    font-size: 11.5px;
    font-weight: 600;
  }

  .hk-input {
    width: 180px;
    height: 26px;
    padding: 0 8px;
    border-radius: 5px;
    border: 1px solid var(--brand-primary);
    background: var(--bg-card);
    font-size: 11.5px;
  }

  .about-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(230px, 1fr));
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
  }

  .about-grid > div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }

  .muted {
    font-size: 11px;
    color: var(--text-muted);
  }

  .about-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .withdraw-box {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--status-danger-bg);
    border: 1px solid var(--status-danger);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .withdraw-box p {
    margin: 0;
    font-size: 12px;
    color: var(--text-primary);
  }

  .withdraw-btns {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .compact-toggle {
    flex-shrink: 0;
  }

  .upload-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .field-col.span-2 {
    grid-column: 1 / -1;
  }

  .field-col .text-input {
    width: 100%;
    min-width: 0;
  }

  .secret-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .secret-row .text-input {
    flex: 1;
  }

  .upload-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .storage-detected-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .storage-detected-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12px;
  }

  .storage-target-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .target-pill {
    font-size: 11.5px;
  }

  .storage-rows {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .storage-dir-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .storage-dir-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .storage-dir-head > div {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .storage-input-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .storage-input-row .text-input {
    flex: 1;
    min-width: 220px;
  }

  .storage-footer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .preset-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
  }

  .preset-cat-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .preset-chip-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .preset-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
    cursor: pointer;
    transition: border-color 0.15s ease, background 0.15s ease;
  }

  .preset-chip small {
    font-size: 10px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--bg-input);
    color: var(--text-muted);
  }

  .preset-chip.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-weight: 600;
  }

  .preset-hint-banner {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border-left: 3px solid var(--brand-primary);
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .block-head-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .hint-line {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.5;
  }
</style>
