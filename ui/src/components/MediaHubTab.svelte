<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import AudioTagAndLyricsModal from './AudioTagAndLyricsModal.svelte';
  import MediaPlayerSettingsModal from './MediaPlayerSettingsModal.svelte';
  import { preferredScrollBehavior } from '../lib/uiUtils';
  import {
    autoMatchCompanionLyrics,
    isolateAudioVocalsWav,
    ocrBitmapSubtitlesToSrt,
    parseBitmapSubtitlesFile,
    pickLocalBitmapSubtitleFile,
    startWhisperVocalIsolatedTranscribe,
    type AudioMetadataAndLyrics,
    type BitmapSubtitleCuePayload,
  } from '../lib/apiMediaV17';
  import {
    broadcastMediaPlayerPrefsUpdated,
    broadcastMediaQueueUpdated,
    browseMediaSourceDir,
    cancelFfmpegDownload,
    cancelWhisperTranscribe,
    checkMediaProFeature,
    clearMediaCustomBackground,
    copyTextToClipboard,
    deleteMediaSource,
    deleteVocabCard,
    deleteWhisperModel,
    detectSystemFfmpeg,
    downloadOfficialFfmpeg,
    downloadWhisperModel,
    enableSystemFfmpeg,
    enableWhisperBinary,
    ensureWhisperEngineReady,
    exportBilingualSubtitleFile,
    exportVocabCards,
    extractEmbeddedMediaSubtitle,
    getActiveMediaPlayerSession,
    getAppSettings,
    getFfmpegDownloadGuide,
    getFfmpegPluginStatus,
    getMediaCustomBackground,
    getMediaSourcePresets,
    getWhisperEngineStatus,
    isTauriRuntime,
    listMediaSources,
    listPosterWallItems,
    listVocabCards,
    loadSubtitleFile,
    lookupStudyWord,
    openMediaFileInPlayer,
    openMediaPlayerPopout,
    openPosterItemInPlayer,
    pickDirectoryPath,
    pickLocalBackgroundImage,
    pickLocalExecutablePath,
    pickLocalFontFile,
    pickLocalMediaFile,
    pickLocalSubtitleFile,
    pickSaveExportFilePath,
    registerExternalFontFile,
    saveAppSettings,
    saveMediaPlaybackProgress,
    saveMediaSource,
    saveVocabCard,
    scanLocalMediaFolder,
    scrapeMediaSourceLibrary,
    setActiveWhisperModel,
    setMediaCustomBackground,
    startWhisperRealtimeTranscribe,
    subscribeEvent,
    testMediaSourceConnection,
    toggleVocabMastered,
    translateSubtitleCues,
  } from '../lib/api';
  import {
    SPEED_PRESETS,
    VIDEO_ENHANCE_PRESETS,
    WebAudioVocalProcessor,
    WebGlVideoEnhancer,
    applyEnhancePreset,
    applySubtitleOffsetToCues,
    buildCssEnhanceFilter,
    clampPlaybackSpeed,
    classifyMediaGesture,
    computeKaraokeSweepState,
    createDefaultEnhanceParams,
    evaluateAbLoopTick,
    findActiveBitmapCueAtMs,
    findActiveCueAtMs,
    formatTimecodeWithFrames,
    loadExternalFontFace,
    loadTrackLyricsOffsetMs,
    mergeWhisperChunkCuesClient,
    parseEnhancedLrcDocument,
    parseEnhancedLrcLine,
    resolveEffectiveHdrMode,
    sanitizeCssFontFamily,
    saveTrackLyricsOffsetMs,
    stepFramePositionMs,
    stepPlaybackSpeed,
    tokenizeSubtitleSentence,
    type AbLoopState,
    type GestureIntent,
    type HdrToSdrMode,
    type KaraokeLineTiming,
    type SubtitleDisplayMode,
    type VideoEnhanceParams,
    type VocalAudioMode,
  } from '../lib/mediaPlayerCore';
  import {
    AUDIO_EQ_PRESETS,
    CUSTOM_BG_ATMOSPHERE_PRESETS,
    EQ_BAND_FREQUENCIES_HZ,
    MEDIA_BG_THEMES,
    MEDIA_PLAY_QUEUE_STORAGE_KEY,
    SUBTITLE_TARGET_LANG_OPTIONS,
    buildShuffledQueueOrder,
    classifyDroppedMediaPath,
    computeClampedPopoverPosition,
    computeNextQueueIndex,
    createDefaultSavedMediaQueueState,
    cycleAspectMode,
    cycleRepeatMode,
    extractFolderBaseName,
    extractParentFolderPath,
    filterMediaQueueItems,
    findAdjacentCueStartMs,
    formatRepeatModeLabel,
    getEqGainsForPreferences,
    getMediaBgThemeDef,
    loadActiveHubView,
    loadMediaPlayerPreferences,
    loadSavedMediaQueue,
    localEntryToMediaQueueItem,
    mergeMediaQueueItems,
    normalizeKeyboardEventCombo,
    normalizeMediaQueuePathKey,
    parseJumpTimestampToMs,
    posterToMediaQueueItem,
    resolveShortcutAction,
    sanitizeMediaPlayerPreferences,
    saveActiveHubView,
    saveMediaPlayerPreferences,
    saveMediaQueue,
    singlePathToMediaQueueItem,
    sortMediaQueueItemsNaturally,
    stepShuffleDeck,
    type AspectMode,
    type AudioEqPresetId,
    type ChineseScriptMode,
    type ClampedPopoverPos,
    type MediaBgThemeId,
    type MediaPlayerPreferences,
    type MediaQueueFilterKind,
    type MediaQueueItem,
    type SavedMediaQueueState,
    type SubtitleTargetLang,
  } from '../lib/mediaPlayerSettings';
  import {
    applyThemePreference,
    getSavedThemePreference,
    type ThemePreference,
  } from '../lib/theme';
  import {
    createDefaultFfmpegDownloadGuide,
    createDefaultMediaCustomBgInfo,
    formatDurationMmSs,
    formatFileSize,
    type AppSettings,
    type BilingualSubtitleCue,
    type FfmpegDownloadGuide,
    type FfmpegDownloadProgress,
    type FfmpegPluginStatus,
    type MediaCustomBgInfo,
    type MediaPlayerSession,
    type MediaPosterItem,
    type MediaSourceConfig,
    type MediaSourcePreset,
    type RegisteredFontAsset,
    type RemoteDirEntry,
    type ScrapedMediaType,
    type VocabCardItem,
    type WhisperChunkEventPayload,
    type WhisperDownloadProgressPayload,
    type WhisperEngineStatus,
    type WordLookupResult,
  } from '../lib/types';

  interface Props {
    isPro: boolean;
    standalone?: boolean;
    active?: boolean;
    onNotify?: (msg: string) => void;
    onOpenProTab?: () => void;
    onPipStateChange?: (active: boolean) => void;
  }

  let {
    isPro,
    standalone = false,
    active = true,
    onNotify,
    onOpenProTab,
    onPipStateChange,
  }: Props = $props();

  type HubView = 'player' | 'posters' | 'sources' | 'engines';
  type SidePanelTab = 'subtitles' | 'vocab' | 'enhance';

  let playerPrefs = $state<MediaPlayerPreferences>(loadMediaPlayerPreferences());
  let settingsModalOpen = $state(false);
  let settingsModalTab = $state<'playback' | 'eq' | 'subtitle' | 'shortcuts'>('playback');
  let showQueueDrawer = $state(false);
  let jumpModalOpen = $state(false);
  let jumpInputText = $state('');
  let sleepRemainingSec = $state(0);
  let sleepInterval: ReturnType<typeof setInterval> | null = null;
  let outroSkippedForSessionId = '';
  let lastSavedVolumePct = 100;

  let hubView = $state<HubView>('player');
  let sidePanelTab = $state<SidePanelTab>('subtitles');
  let showSidePanel = $state(true);
  let statusBanner = $state('');
  let bgPickerOpen = $state(false);
  let bgPickerEl = $state<HTMLElement | null>(null);
  let bgPickerTriggerEl = $state<HTMLButtonElement | null>(null);
  let bgPickerPopoverEl = $state<HTMLElement | null>(null);
  let bgPickerPos = $state<ClampedPopoverPos>({ left: 16, top: 64, maxHeight: 460 });
  let appThemeMode = $state<ThemePreference>(getSavedThemePreference() ?? 'system');
  let editingSubtitles = $state(false);
  let editBackupCues = $state.raw<BilingualSubtitleCue[] | null>(null);
  let editHasChanges = $state(false);
  let focusedEditCueId = $state<string | null>(null);
  let cueSearchQuery = $state('');
  let dragOverActive = $state(false);
  let fsChromeHidden = $state(false);
  let fsIdleTimer: ReturnType<typeof setTimeout> | null = null;
  let customBgInfo = $state<MediaCustomBgInfo>(createDefaultMediaCustomBgInfo());
  let pickingCustomBg = $state(false);
  let pageHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let lastBroadcastPrefsJson = '';
  const activeBgThemeDef = $derived(getMediaBgThemeDef(playerPrefs.uiBgTheme));
  const hasActiveCustomBgImage = $derived(
    playerPrefs.uiBgTheme === 'custom_image' &&
      customBgInfo.installed &&
      Boolean(customBgInfo.imageUrl)
  );
  const isPlayerVisible = $derived(active && hubView === 'player' && !pageHidden);

  // Playback session & media element refs
  let session = $state<MediaPlayerSession | null>(null);
  let videoEl = $state<HTMLVideoElement | null>(null);
  let enhanceCanvasEl = $state<HTMLCanvasElement | null>(null);
  let spectrumCanvasEl = $state<HTMLCanvasElement | null>(null);
  let stageEl = $state<HTMLElement | null>(null);

  let isPlaying = $state(false);
  let currentMs = $state(0);
  let durationMs = $state(0);
  let transcodeOffsetSec = $state(0);
  let activeAudioTrackOrdinal = $state(0);
  let playbackSpeed = $state(1.0);
  let holdBoostActive = $state(false);
  let speedBeforeBoost = 1.0;
  let volumePct = $state(100); // 0 - 200% via WebAudio GainNode
  let muted = $state(false);
  let zoomScale = $state(1.0);
  let rotationDeg = $state(0);
  let mirrorX = $state(false);
  let aspectMode = $state<AspectMode>('auto');
  let isFullscreen = $state(false);
  let inPictureInPicture = $state(false);
  let hudOverlayText = $state('');
  let hudTimer: ReturnType<typeof setTimeout> | null = null;

  // Hover frame preview on timeline
  let hoverPreviewVisible = $state(false);
  let hoverPreviewMs = $state(0);
  let hoverPreviewPct = $state(0);
  let hoverPreviewUrl = $state('');
  let hoverDebounce: ReturnType<typeof setTimeout> | null = null;

  // Pointer drag gesture state
  let gestureActive = false;
  let gestureIntent: GestureIntent = 'none';
  let gestureStartX = 0;
  let gestureStartY = 0;
  let gestureStartMs = 0;
  let gestureStartVol = 100;
  let gestureStartBright = 0;
  let gestureStartSpeed = 1.0;
  let holdTimer: ReturnType<typeof setTimeout> | null = null;

  // GPU Video Enhancement
  let enhance = $state<VideoEnhanceParams>(createDefaultEnhanceParams());
  let glEnhancer: WebGlVideoEnhancer | null = null;
  let glEnhancerCanvas: HTMLCanvasElement | null = null;
  let glReady = $state(false);
  let renderRafId = 0;

  // WebAudio Gain (200% volume), 10-Band Graphic EQ & Spectrum
  let audioCtx: AudioContext | null = null;
  let audioSourceNode: MediaElementAudioSourceNode | null = null;
  let audioSourceVideoEl: HTMLVideoElement | null = null;
  let gainNode: GainNode | null = null;
  let analyserNode: AnalyserNode | null = null;
  let eqFilters: BiquadFilterNode[] = [];
  let vocalProcessor: WebAudioVocalProcessor | null = null;
  let vocalMode = $state<VocalAudioMode>('normal');
  let spectrumCtx: CanvasRenderingContext2D | null = null;
  let spectrumCanvasBound: HTMLCanvasElement | null = null;
  let spectrumGrad: CanvasGradient | null = null;
  let spectrumGradH = 0;
  let spectrumBins: Uint8Array<ArrayBuffer> | null = null;
  let usingTranscodeStream = $state(false);
  let initialAutoSeekSessionId = '';
  let lastSavedProgressMs = -1;
  let prefsSaveTimer: ReturnType<typeof setTimeout> | null = null;

  // Subtitles, Fonts, Whisper & Study
  let cues = $state<BilingualSubtitleCue[]>([]);
  let subtitleMode = $state<SubtitleDisplayMode>('bilingual');
  let subtitleOffsetMs = $state(0);
  let subtitleFontSize = $state(24);
  let activeFontFamily = $state('inherit');
  let registeredFonts = $state<RegisteredFontAsset[]>([]);
  let blindRevealed = $state(false);

  // A-B Loop state
  let abLoop = $state<AbLoopState>({
    enabled: false,
    startMs: null,
    endMs: null,
    shadowPauseMs: 0,
    studySpeed: 1.0,
    repeatCount: 0,
    maxRepeats: 0,
  });
  let shadowPauseTimer: ReturnType<typeof setTimeout> | null = null;

  // Whisper live transcription
  let whisperStatus = $state<WhisperEngineStatus>({
    binaryInstalled: false,
    binaryPath: '',
    sourceKind: 'none',
    activeModelId: 'base',
    activeModelPath: '',
    detectedBinaries: [],
    models: [],
  });
  let whisperRunning = $state(false);
  let whisperProgress = $state(0);
  let whisperStatusText = $state('');
  let whisperLanguage = $state('auto');
  let whisperAutoTranslate = $state(true);
  let whisperVocalIsolation = $state(true);
  let whisperUseMirror = $state(true);

  // v1.17.0 Karaoke Sweep, Audio Tag Editor & Blu-ray PGS / DVD VobSub Bitmap Subtitles
  let karaokeSweepEnabled = $state(true);
  let enhancedKaraokeMap = $state.raw<Map<string, KaraokeLineTiming>>(new Map());
  let smoothPositionMs = $state(0);
  let karaokeRafId = 0;
  let tagModalOpen = $state(false);
  let vocalSeparating = $state(false);
  let bitmapSubFormat = $state('');
  let bitmapSubPath = $state('');
  let bitmapSubCues = $state.raw<BitmapSubtitleCuePayload[]>([]);
  let bitmapOcrRunning = $state(false);
  let coverArtFailed = $state(false);
  let audioLyricsContainerEl = $state<HTMLElement | null>(null);
  let sidebarCueListEl = $state<HTMLElement | null>(null);
  let downloadingModelId = $state('');
  let configuringWhisperEngine = $state(false);
  let autoWhisperEnsureTried = false;
  let busyModelId = $state('');
  let confirmDeleteModelId = $state<string | null>(null);
  let downloadProgress = $state<WhisperDownloadProgressPayload | null>(null);
  let translatingSubs = $state(false);

  // Word Lookup & Vocabulary Book
  let lookupResult = $state<WordLookupResult | null>(null);
  let lookupContextSentence = $state('');
  let lookupContextTranslation = $state('');
  let lookupLoadingAi = $state(false);
  let vocabCards = $state<VocabCardItem[]>([]);

  // Poster Wall, Unified Folder Queue & Cloud/NAS Sources
  let posterItems = $state<MediaPosterItem[]>([]);
  let localQueueState = $state<SavedMediaQueueState>(loadSavedMediaQueue());
  let queueSearchQuery = $state('');
  let queueScanning = $state(false);
  let shuffleDeck = $state<number[]>([]);
  let shuffleCursor = $state(-1);

  const usingLocalQueue = $derived(localQueueState.items.length > 0);
  const activeQueue = $derived<MediaQueueItem[]>(
    usingLocalQueue
      ? localQueueState.items
      : posterItems.map((p) => posterToMediaQueueItem(p))
  );
  const playbackPoolQueue = $derived<MediaQueueItem[]>(
    filterMediaQueueItems(activeQueue, localQueueState.filterKind, '')
  );
  const visibleFilteredQueue = $derived<MediaQueueItem[]>(
    filterMediaQueueItems(activeQueue, localQueueState.filterKind, queueSearchQuery)
  );
  const queueFolderBadge = $derived(
    usingLocalQueue
      ? extractFolderBaseName(localQueueState.rootFolderPath) ||
          localQueueState.items[0]?.folderName ||
          '本地队列'
      : posterItems.length > 0
        ? '海报墙队列'
        : ''
  );
  let posterFilter = $state<'all' | ScrapedMediaType>('all');
  let posterSearch = $state('');
  let sourcePresets = $state<MediaSourcePreset[]>([]);
  let mediaSources = $state<MediaSourceConfig[]>([]);
  let editingSource = $state<MediaSourceConfig>({
    id: '',
    name: '',
    kind: 'web_dav',
    presetId: 'webdav_nas',
    endpoint: '',
    rootPath: '/',
    username: '',
    hasSecret: false,
    tmdbApiKeyConfigured: false,
    autoScrape: true,
    enabled: true,
    lastScannedAt: 0,
    itemCount: 0,
  });
  let editingSecret = $state('');
  let tmdbApiKey = $state('');
  let sourceTestMessage = $state('');
  let busySourceId = $state('');
  let browsingSourceId = $state('');
  let browsingPath = $state('/');
  let browseEntries = $state<RemoteDirEntry[]>([]);

  // FFmpeg plugin status & official auto-downloader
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
  let detectingFfmpeg = $state(false);
  let downloadingFfmpeg = $state(false);
  let ffmpegDownloadProgress = $state<FfmpegDownloadProgress | null>(null);
  let ffmpegDetectMessage = $state('');

  interface VoicePackDisplayMeta {
    title: string;
    shortTitle: string;
    sizeLabel: string;
    speedLabel: string;
    accuracyLabel: string;
    recommended?: boolean;
    fallbackDesc: string;
  }

  function formatPackSizeMb(sizeMb: number, actualBytes = 0): string {
    if (actualBytes > 0) {
      return formatFileSize(actualBytes);
    }
    return sizeMb >= 1024 ? `${(sizeMb / 1024).toFixed(1)} GB` : `${sizeMb} MB`;
  }

  function getVoicePackDisplay(id: string, sizeMb: number, actualBytes = 0): VoicePackDisplayMeta {
    const sizeLabel = formatPackSizeMb(sizeMb, actualBytes);
    switch (id) {
      case 'tiny':
        return {
          title: '极速轻量包',
          shortTitle: '极速轻量',
          sizeLabel,
          speedLabel: '极快',
          accuracyLabel: '基础',
          fallbackDesc: '体积最小、响应极快，适合轻薄本实时预览与清晰网课',
        };
      case 'base':
        return {
          title: '标准均衡包',
          shortTitle: '标准均衡',
          sizeLabel,
          speedLabel: '快',
          accuracyLabel: '均衡',
          recommended: true,
          fallbackDesc: '速度与准确度均衡，日常实时歌词、播客与网课双语字幕首选',
        };
      case 'small':
        return {
          title: '高清精准包',
          shortTitle: '高清精准',
          sizeLabel,
          speedLabel: '适中',
          accuracyLabel: '高',
          fallbackDesc: '准确度更高，适合中英混说、动漫剧集与专业术语课程',
        };
      case 'large-v3-turbo-q5_0':
        return {
          title: '旗舰高精包',
          shortTitle: '旗舰高精',
          sizeLabel,
          speedLabel: '较快',
          accuracyLabel: '旗舰',
          fallbackDesc: '复杂口音、影视对白与高要求场景首选，准确度出众且流畅',
        };
      case 'medium':
        return {
          title: '专业精听包',
          shortTitle: '专业精听',
          sizeLabel,
          speedLabel: '偏慢',
          accuracyLabel: '专业',
          fallbackDesc: '适合长片电影离线精听与最高准确度字幕制作',
        };
      default:
        return {
          title: '离线语音包',
          shortTitle: '离线语音',
          sizeLabel,
          speedLabel: '适中',
          accuracyLabel: '均衡',
          fallbackDesc: '本机离线语音与双语字幕扩展包',
        };
    }
  }

  const isAudioMode = $derived(session?.assetKind === 'audio');
  const activeWhisperModelShort = $derived.by(() => {
    const id = whisperStatus.activeModelId;
    if (!id) return '';
    return getVoicePackDisplay(id, 0).shortTitle;
  });
  const mediaPackSizeLabel = $derived(
    (ffmpegGuide.estimatedSizeLabel || '约 100 MB').replace(/\s+/g, ' ').trim()
  );
  const installedVoiceModels = $derived(whisperStatus.models.filter((m) => m.installed));
  const installedPluginCount = $derived(
    (ffmpegStatus.installed ? 1 : 0) + installedVoiceModels.length
  );
  const installedPluginStorageLabel = $derived.by(() => {
    const voiceBytes = installedVoiceModels.reduce(
      (sum, m) => sum + (m.actualSizeBytes > 0 ? m.actualSizeBytes : m.sizeMb * 1024 * 1024),
      0
    );
    const mediaBytes =
      ffmpegStatus.installed && ffmpegStatus.sourceKind !== 'system' ? 105 * 1024 * 1024 : 0;
    const total = voiceBytes + mediaBytes;
    if (total <= 0) {
      return ffmpegStatus.installed ? '复用本机组件' : '0 MB';
    }
    return formatFileSize(total);
  });
  const downloadingVoiceLabel = $derived.by(() => {
    const targetId = downloadProgress?.modelId || downloadingModelId;
    if (!targetId || targetId === '__engine__') return '离线语音组件';
    const spec = whisperStatus.models.find((m) => m.id === targetId);
    return getVoicePackDisplay(targetId, spec?.sizeMb ?? 0).title;
  });
  const effectiveDurationMs = $derived(Math.max(durationMs, session?.durationMs ?? 0));
  const effectivePositionMs = $derived(Math.round(transcodeOffsetSec * 1000 + currentMs));
  const livePositionMs = $derived(isPlaying && smoothPositionMs > 0 ? smoothPositionMs : effectivePositionMs);
  const activeCue = $derived(findActiveCueAtMs(cues, livePositionMs, subtitleOffsetMs));
  const activeCueTokens = $derived(
    activeCue ? tokenizeSubtitleSentence(activeCue.primaryText) : []
  );
  const activeCueTiming = $derived.by(() => {
    if (!activeCue) return null;
    return (
      enhancedKaraokeMap.get(activeCue.id) ??
      parseEnhancedLrcLine(activeCue.primaryText, activeCue.startMs, activeCue.endMs, activeCue.id)
    );
  });
  const activeKaraokeSweep = $derived(
    activeCueTiming && karaokeSweepEnabled
      ? computeKaraokeSweepState(activeCueTiming, livePositionMs, subtitleOffsetMs)
      : null
  );
  const activeBitmapCue = $derived(
    findActiveBitmapCueAtMs(bitmapSubCues, effectivePositionMs, subtitleOffsetMs)
  );
  const effectiveHdrMode = $derived(resolveEffectiveHdrMode(enhance));
  const currentCalibratedLrcText = $derived.by(() => {
    if (cues.length === 0) return '';
    const shifted = applySubtitleOffsetToCues(cues, subtitleOffsetMs);
    return shifted
      .map((c) => {
        const mins = Math.floor(c.startMs / 60000);
        const secs = Math.floor((c.startMs % 60000) / 1000);
        const centis = Math.floor((c.startMs % 1000) / 10);
        const ts = `[${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${String(centis).padStart(2, '0')}]`;
        const primary = c.primaryText.replace(/[\r\n]+/g, ' ').trim();
        const secondary = c.secondaryText.replace(/[\r\n]+/g, ' ').trim();
        return secondary ? `${ts}${primary}\n${ts}${secondary}` : `${ts}${primary}`;
      })
      .join('\n');
  });
  const filteredCues = $derived.by(() => {
    const q = cueSearchQuery.trim().toLowerCase();
    if (!q) return cues;
    return cues.filter(
      (c) =>
        c.primaryText.toLowerCase().includes(q) ||
        c.secondaryText.toLowerCase().includes(q)
    );
  });

  const filteredPosters = $derived.by(() => {
    const q = posterSearch.trim().toLowerCase();
    return posterItems.filter((it) => {
      if (posterFilter !== 'all' && it.mediaType !== posterFilter) return false;
      if (!q) return true;
      return (
        it.title.toLowerCase().includes(q) ||
        it.originalTitle.toLowerCase().includes(q) ||
        it.fileName.toLowerCase().includes(q) ||
        it.genres.some((g) => g.toLowerCase().includes(q))
      );
    });
  });

  const videoTransformStyle = $derived(
    `transform: scale(${zoomScale}) rotate(${rotationDeg}deg) ${mirrorX ? 'scaleX(-1)' : ''};`
  );

  const videoAspectClass = $derived(
    aspectMode === 'fill'
      ? 'fit-fill'
      : aspectMode === 'stretch'
        ? 'fit-stretch'
        : aspectMode === '16:9'
          ? 'fit-16-9'
          : aspectMode === '4:3'
            ? 'fit-4-3'
            : aspectMode === '21:9'
              ? 'fit-21-9'
              : 'fit-auto'
  );

  function updatePlayerPrefs(next: MediaPlayerPreferences, broadcast = true): void {
    const prev = playerPrefs;
    const sanitized = sanitizeMediaPlayerPreferences(next, prev, true);
    const prevSleep = prev.sleepTimerMinutes;
    const prevAspect = prev.defaultAspectMode;
    const bgChanged = sanitized.uiBgTheme !== prev.uiBgTheme;
    const eqChanged =
      sanitized.audioEqPreset !== prev.audioEqPreset ||
      sanitized.customEqBands.some((v, idx) => v !== prev.customEqBands[idx]);
    playerPrefs = sanitized;
    if (broadcast) {
      if (prefsSaveTimer) clearTimeout(prefsSaveTimer);
      const commitBroadcast = () => {
        saveMediaPlayerPreferences(playerPrefs);
        lastBroadcastPrefsJson = JSON.stringify(playerPrefs);
        void broadcastMediaPlayerPrefsUpdated(playerPrefs);
        prefsSaveTimer = null;
      };
      if (bgChanged) {
        commitBroadcast();
      } else {
        prefsSaveTimer = setTimeout(commitBroadcast, 220);
      }
    }
    subtitleFontSize = sanitized.subtitleFontSizePx;
    if (sanitized.defaultAspectMode !== prevAspect) {
      aspectMode = sanitized.defaultAspectMode;
    }
    if (eqChanged) {
      applyEqFiltersFromPrefs(sanitized);
    }
    if (videoEl) {
      (videoEl as HTMLVideoElement & { preservesPitch?: boolean }).preservesPitch =
        sanitized.preservePitch;
    }
    if (sanitized.sleepTimerMinutes !== prevSleep) {
      configureSleepTimer(sanitized.sleepTimerMinutes);
    }
  }

  function updateBgPickerPosition(): void {
    if (!bgPickerTriggerEl || typeof window === 'undefined') return;
    const rect = bgPickerTriggerEl.getBoundingClientRect();
    bgPickerPos = computeClampedPopoverPosition(
      rect,
      { width: window.innerWidth, height: window.innerHeight },
      344,
      430,
      12
    );
  }

  function toggleBgPicker(): void {
    if (bgPickerOpen) {
      bgPickerOpen = false;
      return;
    }
    updateBgPickerPosition();
    bgPickerOpen = true;
  }

  function selectBgTheme(skinId: MediaBgThemeId): void {
    if (skinId === 'custom_image' && !customBgInfo.installed) {
      void handlePickCustomBackground();
      return;
    }
    if (playerPrefs.uiBgTheme === skinId) {
      bgPickerOpen = false;
      return;
    }
    updatePlayerPrefs({ ...playerPrefs, uiBgTheme: skinId }, true);
    const meta = getMediaBgThemeDef(skinId);
    flashHud(`已切换背景：${meta.label}`);
  }

  async function handlePickCustomBackground(): Promise<void> {
    if (pickingCustomBg) return;
    pickingCustomBg = true;
    try {
      const picked = await pickLocalBackgroundImage();
      if (!picked) return;
      const saved = await setMediaCustomBackground(picked);
      customBgInfo = saved;
      updatePlayerPrefs({ ...playerPrefs, uiBgTheme: 'custom_image' }, true);
      flashHud(`已应用自定义背景图片：${saved.fileName}`);
    } catch (e) {
      notify(errMsg(e));
    } finally {
      pickingCustomBg = false;
    }
  }

  async function handleClearCustomBackground(): Promise<void> {
    try {
      customBgInfo = await clearMediaCustomBackground();
      if (playerPrefs.uiBgTheme === 'custom_image') {
        updatePlayerPrefs({ ...playerPrefs, uiBgTheme: 'follow_app' }, true);
      }
      flashHud('已清除自定义背景图片');
    } catch (e) {
      notify(errMsg(e));
    }
  }

  function handleChangeSubtitleTargetLang(nextLang: SubtitleTargetLang): void {
    const nextScript: ChineseScriptMode =
      nextLang === 'zh-CN' || nextLang === 'zh-TW' ? nextLang : playerPrefs.chineseScriptMode;
    updatePlayerPrefs(
      { ...playerPrefs, translationTargetLang: nextLang, chineseScriptMode: nextScript },
      true
    );
    const label =
      SUBTITLE_TARGET_LANG_OPTIONS.find((o) => o.id === nextLang)?.label ?? nextLang;
    flashHud(`翻译目标已设为：${label}`);
  }

  function toggleSubtitleEditing(): void {
    if (!editingSubtitles) {
      editBackupCues = cues.map((c) => ({ ...c }));
      editHasChanges = false;
      focusedEditCueId = activeCue?.id ?? cues[0]?.id ?? null;
      editingSubtitles = true;
      flashHud('已开启字幕与译文编辑，修改将实时同步');
    } else {
      editBackupCues = null;
      editHasChanges = false;
      focusedEditCueId = null;
      editingSubtitles = false;
      flashHud('已完成编辑并锁定只读模式');
    }
  }

  function undoSubtitleEdits(): void {
    if (!editBackupCues) return;
    cues = editBackupCues.map((c) => ({ ...c }));
    editHasChanges = false;
    flashHud('已撤销本次字幕与译文修改');
  }

  async function handleCopyBilingualSubtitles(): Promise<void> {
    if (cues.length === 0) return;
    const text = cues
      .map((c) => (c.secondaryText.trim() ? `${c.primaryText}\n${c.secondaryText}` : c.primaryText))
      .join('\n\n');
    try {
      if (isTauriRuntime()) {
        await copyTextToClipboard(text);
      } else if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
      flashHud(`已复制 ${cues.length} 条字幕文本到剪贴板`);
    } catch {
      notify('复制字幕到剪贴板失败');
    }
  }

  function updateCueField(
    cueId: string,
    field: 'primaryText' | 'secondaryText',
    value: string
  ): void {
    const idx = cues.findIndex((c) => c.id === cueId);
    if (idx >= 0 && cues[idx][field] !== value) {
      cues[idx] = { ...cues[idx], [field]: value };
      editHasChanges = true;
    }
  }

  function deleteCueById(cueId: string): void {
    cues = cues.filter((c) => c.id !== cueId);
    editHasChanges = true;
    if (cues.length === 0) {
      editingSubtitles = false;
      editBackupCues = null;
      editHasChanges = false;
    }
  }

  function pokeFullscreenChrome(): void {
    fsChromeHidden = false;
    if (fsIdleTimer) {
      clearTimeout(fsIdleTimer);
      fsIdleTimer = null;
    }
    if (isFullscreen && isPlaying && !isAudioMode && !showQueueDrawer && !jumpModalOpen && !lookupResult) {
      fsIdleTimer = setTimeout(() => {
        if (isFullscreen && isPlaying && !isAudioMode && !showQueueDrawer && !jumpModalOpen && !lookupResult) {
          fsChromeHidden = true;
        }
      }, 2600);
    }
  }

  function persistAndSyncLocalQueue(
    next: SavedMediaQueueState,
    broadcast = true,
    resetShuffle = true
  ): void {
    const stamped: SavedMediaQueueState = {
      ...next,
      updatedAt: Date.now(),
    };
    localQueueState = stamped;
    if (resetShuffle) {
      shuffleDeck = [];
      shuffleCursor = -1;
    }
    saveMediaQueue(stamped);
    if (broadcast) {
      void broadcastMediaQueueUpdated();
    }
  }

  function isQueueItemActive(item: MediaQueueItem): boolean {
    if (!session) return false;
    if (item.source === 'poster' && item.posterId) {
      return session.posterItemId === item.posterId;
    }
    if (!item.filePath || !session.filePathOrUri) return false;
    return (
      normalizeMediaQueuePathKey(item.filePath) ===
      normalizeMediaQueuePathKey(session.filePathOrUri)
    );
  }

  function findActiveIndexInQueue(list: readonly MediaQueueItem[]): number {
    if (!session || list.length === 0) return -1;
    return list.findIndex((it) => isQueueItemActive(it));
  }

  async function playQueueItem(item: MediaQueueItem): Promise<void> {
    if (item.source === 'poster' && item.posterId) {
      const matched = posterItems.find((p) => p.id === item.posterId);
      if (matched) {
        await handleOpenPoster(matched);
        return;
      }
      const reqSeq = ++sessionLoadSeq;
      try {
        const loaded = await openPosterItemInPlayer(item.posterId, false);
        if (reqSeq !== sessionLoadSeq) return;
        await applyLoadedSession(loaded);
        flashHud(`正在播放：${item.title}`);
      } catch (e) {
        if (reqSeq === sessionLoadSeq) notify(errMsg(e));
      }
      return;
    }

    const reqSeq = ++sessionLoadSeq;
    try {
      const loaded = await openMediaFileInPlayer(item.filePath, false);
      if (reqSeq !== sessionLoadSeq) return;
      await applyLoadedSession(loaded);
      flashHud(`正在播放：${loaded.title}`);
    } catch (e) {
      if (reqSeq === sessionLoadSeq) notify(errMsg(e));
    }
  }

  function handleReshuffleQueue(): void {
    const len = playbackPoolQueue.length;
    if (len <= 1) {
      flashHud('队列至少包含 2 首音视频时可重新洗牌');
      return;
    }
    const curIdx = findActiveIndexInQueue(playbackPoolQueue);
    shuffleDeck = buildShuffledQueueOrder(len, curIdx);
    shuffleCursor = curIdx >= 0 ? 0 : -1;
    if (playerPrefs.repeatMode !== 'shuffle') {
      updatePlayerPrefs({ ...playerPrefs, repeatMode: 'shuffle' });
    }
    flashHud(`已重新洗牌（共 ${len} 项，全曲轮播无重复）`);
  }

  function handleSetQueueFilter(kind: MediaQueueFilterKind): void {
    persistAndSyncLocalQueue({ ...localQueueState, filterKind: kind }, true, true);
  }

  async function handleToggleIncludeSubfolders(nextChecked: boolean): Promise<void> {
    const rootDir = localQueueState.rootFolderPath;
    if (rootDir) {
      queueScanning = true;
      try {
        const scanned = await scanLocalMediaFolder(rootDir, nextChecked);
        const mapped = scanned.map((e) => localEntryToMediaQueueItem(e));
        persistAndSyncLocalQueue(
          {
            ...localQueueState,
            includeSubfolders: nextChecked,
            items: mapped,
          },
          true,
          true
        );
        flashHud(
          nextChecked
            ? `已递归包含子文件夹（共 ${mapped.length} 项）`
            : `仅当前目录（共 ${mapped.length} 项）`
        );
        return;
      } catch {
        // Fall through to persist flag only
      } finally {
        queueScanning = false;
      }
    }
    persistAndSyncLocalQueue(
      { ...localQueueState, includeSubfolders: nextChecked },
      true,
      false
    );
  }

  function handleRemoveQueueItem(itemId: string): void {
    if (!usingLocalQueue) return;
    const nextItems = localQueueState.items.filter((it) => it.id !== itemId);
    persistAndSyncLocalQueue(
      {
        ...localQueueState,
        items: nextItems,
        rootFolderPath: nextItems.length > 0 ? localQueueState.rootFolderPath : '',
      },
      true,
      true
    );
  }

  function handleClearLocalQueue(): void {
    persistAndSyncLocalQueue(
      {
        ...createDefaultSavedMediaQueueState(),
        includeSubfolders: localQueueState.includeSubfolders,
      },
      true,
      true
    );
    queueSearchQuery = '';
    flashHud('已清空本地播放队列');
  }

  async function handleOpenLocalFolder(append = false): Promise<void> {
    if (queueScanning) return;
    try {
      const pickedDir = await pickDirectoryPath(
        append ? '选择要追加到队列的音视频文件夹' : '选择包含音视频的文件夹'
      );
      if (!pickedDir) return;
      queueScanning = true;
      const entries = await scanLocalMediaFolder(pickedDir, localQueueState.includeSubfolders);
      if (!entries || entries.length === 0) {
        notify('所选文件夹内未找到受支持的视频或音频文件');
        return;
      }
      const incoming = entries.map((e) => localEntryToMediaQueueItem(e));
      const mergedItems = append
        ? mergeMediaQueueItems(localQueueState.items, incoming)
        : incoming;
      persistAndSyncLocalQueue(
        {
          ...localQueueState,
          items: mergedItems,
          rootFolderPath: append && localQueueState.rootFolderPath
            ? localQueueState.rootFolderPath
            : pickedDir,
          filterKind: 'all',
        },
        true,
        true
      );
      hubView = 'player';
      saveActiveHubView('player');
      if (!append || !session) {
        await playQueueItem(incoming[0]);
      }
      flashHud(
        append
          ? `已追加 ${incoming.length} 项（队列共 ${mergedItems.length} 项）`
          : `已载入文件夹队列（共 ${mergedItems.length} 项）`
      );
    } catch (e) {
      notify(errMsg(e));
    } finally {
      queueScanning = false;
    }
  }

  async function handleLoadSiblingFolderToQueue(): Promise<void> {
    const curPath = session?.filePathOrUri || '';
    const parentDir = extractParentFolderPath(curPath);
    if (!parentDir || queueScanning) {
      notify('当前没有可扫描的本地文件所在目录');
      return;
    }
    queueScanning = true;
    try {
      const entries = await scanLocalMediaFolder(parentDir, localQueueState.includeSubfolders);
      if (!entries || entries.length === 0) {
        notify('同目录下未找到其他受支持的音视频文件');
        return;
      }
      const mapped = entries.map((e) => localEntryToMediaQueueItem(e));
      persistAndSyncLocalQueue(
        {
          ...localQueueState,
          items: mapped,
          rootFolderPath: parentDir,
        },
        true,
        true
      );
      flashHud(`已载入同目录全部音视频（共 ${mapped.length} 项）`);
    } catch (e) {
      notify(errMsg(e));
    } finally {
      queueScanning = false;
    }
  }

  async function handleDroppedLocalPaths(paths: string[]): Promise<void> {
    if (!paths || paths.length === 0) return;
    let handled = 0;
    const droppedQueueItems: MediaQueueItem[] = [];
    let droppedFolderRoot = '';

    for (const rawPath of paths.slice(0, 64)) {
      const trimmedPath = rawPath.trim();
      if (!trimmedPath) continue;
      const lowerRaw = trimmedPath.toLowerCase();
      if (lowerRaw.endsWith('.sup') || lowerRaw.endsWith('.idx') || lowerRaw.endsWith('.sub')) {
        try {
          await handleLoadBitmapSubtitlePath(trimmedPath);
          handled += 1;
          continue;
        } catch (e) {
          notify(errMsg(e));
          return;
        }
      }
      const kind = classifyDroppedMediaPath(trimmedPath);
      try {
        if (kind === 'media') {
          droppedQueueItems.push(singlePathToMediaQueueItem(trimmedPath));
          handled += 1;
        } else if (kind === 'subtitle') {
          const doc = await loadSubtitleFile(trimmedPath, undefined, false);
          cues = doc.cues;
          cueSearchQuery = '';
          flashHud(`已拖入加载字幕（${doc.cues.length} 条 · ${doc.format.toUpperCase()}）`);
          handled += 1;
        } else if (kind === 'image') {
          const saved = await setMediaCustomBackground(trimmedPath);
          customBgInfo = saved;
          updatePlayerPrefs({ ...playerPrefs, uiBgTheme: 'custom_image' }, true);
          flashHud(`已应用拖入的背景图片：${saved.fileName}`);
          handled += 1;
        } else if (kind === 'font') {
          const asset = await registerExternalFontFile(trimmedPath);
          await loadExternalFontFace(asset.familyName, asset.fontUrl);
          registeredFonts = [...registeredFonts.filter((f) => f.id !== asset.id), asset];
          activeFontFamily = asset.familyName;
          flashHud(`已载入外挂字体：${asset.familyName}`);
          handled += 1;
        } else {
          // Unknown extension or folder path -> attempt recursive folder media scan
          try {
            const folderEntries = await scanLocalMediaFolder(
              trimmedPath,
              localQueueState.includeSubfolders
            );
            if (folderEntries.length > 0) {
              if (!droppedFolderRoot) droppedFolderRoot = trimmedPath;
              for (const fe of folderEntries) {
                droppedQueueItems.push(localEntryToMediaQueueItem(fe));
              }
              handled += 1;
            }
          } catch {
            // Not a media folder
          }
        }
      } catch (e) {
        notify(errMsg(e));
        return;
      }
    }

    if (droppedQueueItems.length > 0) {
      const sortedIncoming = droppedFolderRoot
        ? droppedQueueItems
        : sortMediaQueueItemsNaturally(droppedQueueItems);
      const nextItems =
        droppedFolderRoot || sortedIncoming.length > 1
          ? mergeMediaQueueItems([], sortedIncoming)
          : mergeMediaQueueItems(localQueueState.items, sortedIncoming);
      persistAndSyncLocalQueue(
        {
          ...localQueueState,
          items: nextItems,
          rootFolderPath: droppedFolderRoot || localQueueState.rootFolderPath,
        },
        true,
        true
      );
      hubView = 'player';
      saveActiveHubView('player');
      await playQueueItem(sortedIncoming[0]);
      if (sortedIncoming.length > 1) {
        flashHud(`已载入 ${sortedIncoming.length} 项音视频至播放队列`);
      }
      return;
    }

    if (handled === 0) {
      notify('支持拖入音视频文件夹、视频/音频文件、字幕歌词（SRT/ASS/LRC/VTT）、背景图片或字体文件');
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
    flashHud(
      mode === 'light' ? '已切换晴空浅色外观' : mode === 'dark' ? '已切换静谧深色外观' : '外观已跟随系统'
    );
  }

  function openPlayerModal(tab: 'playback' | 'eq' | 'subtitle' | 'shortcuts'): void {
    settingsModalTab = tab;
    settingsModalOpen = true;
  }

  function configureSleepTimer(minutes: number): void {
    if (sleepInterval) {
      clearInterval(sleepInterval);
      sleepInterval = null;
    }
    if (minutes <= 0) {
      sleepRemainingSec = 0;
      if (minutes === -1) {
        flashHud('睡眠定时：播完当前曲目 / 本集后暂停');
      }
      return;
    }
    sleepRemainingSec = minutes * 60;
    flashHud(`睡眠定时：${minutes} 分钟后自动暂停`);
    sleepInterval = setInterval(() => {
      sleepRemainingSec -= 1;
      if (sleepRemainingSec <= 0) {
        if (sleepInterval) {
          clearInterval(sleepInterval);
          sleepInterval = null;
        }
        sleepRemainingSec = 0;
        if (videoEl && !videoEl.paused) {
          videoEl.pause();
        }
        playerPrefs = { ...playerPrefs, sleepTimerMinutes: 0 };
        saveMediaPlayerPreferences(playerPrefs);
        flashHud('睡眠定时已到，已自动暂停播放');
      }
    }, 1000);
  }

  function syncOsMediaSession(): void {
    if (typeof navigator === 'undefined' || !('mediaSession' in navigator) || !session) return;
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: session.title,
        artist: session.artistTag || '瞬贴 PinShot 全能影音',
        album: session.albumTag || session.extension.toUpperCase(),
        artwork: session.coverArtUrl
          ? [{ src: session.coverArtUrl, sizes: '512x512', type: 'image/jpeg' }]
          : [],
      });
      navigator.mediaSession.setActionHandler('play', () => togglePlayPause());
      navigator.mediaSession.setActionHandler('pause', () => togglePlayPause());
      navigator.mediaSession.setActionHandler('previoustrack', () => void playAdjacentQueueItem(-1));
      navigator.mediaSession.setActionHandler('nexttrack', () => void playAdjacentQueueItem(1));
      navigator.mediaSession.setActionHandler('seekbackward', () =>
        seekToMs(effectivePositionMs - playerPrefs.seekShortSec * 1000)
      );
      navigator.mediaSession.setActionHandler('seekforward', () =>
        seekToMs(effectivePositionMs + playerPrefs.seekShortSec * 1000)
      );
      navigator.mediaSession.setActionHandler('seekto', (details) => {
        if (typeof details.seekTime === 'number') {
          seekToMs(details.seekTime * 1000);
        }
      });
    } catch {
      // MediaSession optional on older WebViews
    }
  }

  async function playAdjacentQueueItem(direction: 1 | -1, isAutoEnded = false): Promise<void> {
    const pool = playbackPoolQueue;
    if (pool.length === 0) {
      flashHud('当前播放队列为空，可点击「打开文件夹」载入音视频');
      return;
    }
    const curIdx = findActiveIndexInQueue(pool);
    if (playerPrefs.repeatMode === 'shuffle') {
      const step = stepShuffleDeck(
        shuffleDeck,
        shuffleCursor,
        direction,
        pool.length,
        Math.random,
        curIdx
      );
      shuffleDeck = step.deck;
      shuffleCursor = step.cursor;
      if (step.nextIndex === null) {
        flashHud('已到达播放队列末尾');
        return;
      }
      await playQueueItem(pool[step.nextIndex]);
      return;
    }

    const baseIdx = curIdx >= 0 ? curIdx : 0;
    const effectiveMode =
      !isAutoEnded && playerPrefs.repeatMode === 'one' ? 'list' : playerPrefs.repeatMode;
    const nextIdx = computeNextQueueIndex(baseIdx, pool.length, effectiveMode, direction);
    if (nextIdx === null) {
      flashHud('顺序播放已完成，到达队列末尾');
      return;
    }
    await playQueueItem(pool[nextIdx]);
  }

  async function toggleWindowAlwaysOnTop(): Promise<void> {
    try {
      const next = !playerPrefs.alwaysOnTop;
      await getCurrentWindow().setAlwaysOnTop(next);
      updatePlayerPrefs({ ...playerPrefs, alwaysOnTop: next });
      flashHud(next ? '窗口已置顶' : '已取消窗口置顶');
    } catch {
      flashHud('当前窗口暂不支持置顶切换');
    }
  }

  async function togglePictureInPicture(): Promise<void> {
    if (!videoEl || isAudioMode) {
      flashHud('画中画仅支持视频模式');
      return;
    }
    try {
      videoEl.disablePictureInPicture = false;
      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture();
        inPictureInPicture = false;
        onPipStateChange?.(false);
        flashHud('已退出画中画');
      } else if (typeof videoEl.requestPictureInPicture === 'function') {
        await videoEl.requestPictureInPicture();
        inPictureInPicture = true;
        onPipStateChange?.(true);
        flashHud('已进入画中画 (PiP) · 切换其他页签不会暂停播放');
      } else {
        flashHud('当前内核暂不支持画中画，可使用「独立影院窗」+ T 键置顶');
      }
    } catch {
      flashHud('画中画切换失败，可按 T 键开启窗口置顶');
    }
  }

  async function captureCurrentVideoFrame(): Promise<void> {
    if (!videoEl || isAudioMode || videoEl.videoWidth <= 0) {
      flashHud('当前无可用视频画面可截图');
      return;
    }
    try {
      const c = document.createElement('canvas');
      c.width = videoEl.videoWidth;
      c.height = videoEl.videoHeight;
      const ctx = c.getContext('2d');
      if (!ctx) return;
      ctx.drawImage(videoEl, 0, 0, c.width, c.height);
      const blob = await new Promise<Blob | null>((resolve) => c.toBlob(resolve, 'image/png'));
      const w = c.width;
      const h = c.height;
      c.width = 0;
      c.height = 0;
      if (blob && navigator.clipboard && 'ClipboardItem' in window) {
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
        flashHud(`已截取高清帧 (${w}×${h}) 并复制到剪贴板`);
      } else {
        flashHud(`已捕获当前视频帧 (${w}×${h})`);
      }
    } catch {
      flashHud('跨域视频流无法直接写入剪贴板，请使用 PinShot 快捷键截屏');
    }
  }

  function handleVideoEnded(): void {
    isPlaying = false;
    if (playerPrefs.sleepTimerMinutes === -1) {
      updatePlayerPrefs({ ...playerPrefs, sleepTimerMinutes: 0 });
      flashHud('本曲 / 本集已播完，睡眠定时已自动暂停');
      return;
    }
    if (playerPrefs.repeatMode === 'one') {
      seekToMs(playerPrefs.skipIntroSec * 1000);
      void videoEl?.play().catch(() => {});
      return;
    }
    if (playerPrefs.autoPlayNext && playbackPoolQueue.length > 0) {
      if (playerPrefs.repeatMode === 'off' && playbackPoolQueue.length <= 1) {
        flashHud('顺序播放已完成');
        return;
      }
      void playAdjacentQueueItem(1, true);
    }
  }

  function notify(msg: string): void {
    statusBanner = msg;
    onNotify?.(msg);
  }

  function flashHud(text: string): void {
    hudOverlayText = text;
    if (hudTimer) clearTimeout(hudTimer);
    hudTimer = setTimeout(() => {
      hudOverlayText = '';
    }, 1500);
  }

  function errMsg(err: unknown): string {
    return typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
  }

  async function refreshAllData(): Promise<void> {
    try {
      const [active, posters, presets, sources, vocabs] = await Promise.all([
        getActiveMediaPlayerSession(),
        listPosterWallItems(),
        getMediaSourcePresets(),
        listMediaSources(),
        listVocabCards(),
      ]);
      posterItems = posters;
      sourcePresets = presets;
      mediaSources = sources;
      vocabCards = vocabs;
      if (active) {
        await applyLoadedSession(active);
      }
      // Probe external Whisper / FFmpeg plugins asynchronously without blocking session or poster wall paint.
      void getWhisperEngineStatus()
        .then((wh) => {
          whisperStatus = wh;
          if (!wh.binaryInstalled && wh.models.some((m) => m.installed) && !autoWhisperEnsureTried) {
            autoWhisperEnsureTried = true;
            void handleAutoConfigureWhisperEngine(true);
          }
        })
        .catch(() => {});
      void getFfmpegPluginStatus()
        .then((ff) => {
          ffmpegStatus = ff;
        })
        .catch(() => {});
      void getFfmpegDownloadGuide()
        .then((g) => {
          ffmpegGuide = g;
        })
        .catch(() => {});
    } catch (e) {
      notify(errMsg(e));
    }
  }

  let sessionLoadSeq = 0;
  let translateSeq = 0;
  let lookupSeq = 0;
  let browseSeq = 0;
  let savingSource = $state(false);

  async function applyLoadedSession(next: MediaPlayerSession): Promise<void> {
    const seq = ++sessionLoadSeq;
    if (shadowPauseTimer) {
      clearTimeout(shadowPauseTimer);
      shadowPauseTimer = null;
    }
    if (hoverDebounce) {
      clearTimeout(hoverDebounce);
      hoverDebounce = null;
    }
    hoverPreviewVisible = false;
    hoverPreviewUrl = '';
    if (whisperRunning) {
      whisperRunning = false;
      void cancelWhisperTranscribe().catch(() => {});
    }
    session = next;
    coverArtFailed = false;
    whisperStatusText = '';
    whisperProgress = 0;
    usingTranscodeStream = next.playbackStrategy !== 'direct_native';
    initialAutoSeekSessionId = '';
    lastSavedProgressMs = -1;
    transcodeOffsetSec = 0;
    activeAudioTrackOrdinal = 0;
    currentMs = 0;
    smoothPositionMs = 0;
    durationMs = next.durationMs;
    cues = [];
    enhancedKaraokeMap = new Map();
    bitmapSubCues = [];
    bitmapSubFormat = '';
    bitmapSubPath = '';
    subtitleOffsetMs = loadTrackLyricsOffsetMs(next.filePathOrUri || next.title);
    cueSearchQuery = '';
    editingSubtitles = false;
    editBackupCues = null;
    editHasChanges = false;
    focusedEditCueId = null;
    lookupResult = null;
    registeredFonts = [...next.registeredFonts];
    abLoop = {
      enabled: false,
      startMs: null,
      endMs: null,
      shadowPauseMs: 0,
      studySpeed: 1.0,
      repeatCount: 0,
      maxRepeats: 0,
    };
    hubView = 'player';

    // Load sidecar external fonts automatically
    for (const f of next.registeredFonts) {
      await loadExternalFontFace(f.familyName, f.fontUrl);
      if (seq !== sessionLoadSeq) return;
    }
    if (next.registeredFonts.length > 0 && isPro && seq === sessionLoadSeq) {
      activeFontFamily = sanitizeCssFontFamily(next.registeredFonts[0].familyName);
    }

    // Auto-load first matching sidecar subtitle
    if (next.sidecarSubtitles.length > 0) {
      const preferred =
        next.sidecarSubtitles.find((s) => s.language === 'bilingual') ??
        next.sidecarSubtitles[0];
      try {
        const doc = await loadSubtitleFile(
          preferred.pathOrUrl,
          preferred.sourceId,
          preferred.isRemote
        );
        if (seq !== sessionLoadSeq || session?.sessionId !== next.sessionId) return;
        cues = doc.cues;
        flashHud(`已自动挂载外挂字幕：${preferred.label}`);
      } catch {
        // Ignore non-fatal auto-load error
      }
    }

    // Auto-match embedded or companion .lrc/.srt lyrics for local tracks when no sidecar loaded
    if (
      seq === sessionLoadSeq &&
      cues.length === 0 &&
      next.filePathOrUri &&
      !next.filePathOrUri.startsWith('http://') &&
      !next.filePathOrUri.startsWith('https://')
    ) {
      try {
        const matched = await autoMatchCompanionLyrics({
          filePath: next.filePathOrUri,
          titleHint: next.titleTag || next.title,
          artistHint: next.artistTag,
          durationMs: next.durationMs,
        });
        if (seq !== sessionLoadSeq || session?.sessionId !== next.sessionId) return;
        if (matched && matched.cues.length > 0) {
          if (matched.format === 'lrc' && matched.content.trim()) {
            const enhancedDoc = parseEnhancedLrcDocument(matched.content);
            if (enhancedDoc.cues.length > 0) {
              cues = enhancedDoc.cues;
              enhancedKaraokeMap = enhancedDoc.karaokeMap;
            } else {
              cues = matched.cues;
            }
          } else {
            cues = matched.cues;
          }
          const srcLabel =
            matched.sourceKind === 'embedded'
              ? '内嵌歌词'
              : matched.sourceKind === 'lyrics_cache'
                ? '歌词缓存'
                : '同目录伴生歌词';
          flashHud(`已自动匹配${srcLabel}（${cues.length} 句）`);
        }
      } catch {
        // Non-fatal auto-matcher fallback
      }
    }

    if (seq === sessionLoadSeq && next.requiresFfmpegPlugin) {
      notify('当前音视频格式需要安装「全格式影音扩展包」，请前往「扩展插件」一键安装。');
    }
  }

  async function handleOpenLocalMedia(): Promise<void> {
    try {
      const picked = await pickLocalMediaFile();
      if (!picked) return;
      const reqSeq = ++sessionLoadSeq;
      const loaded = await openMediaFileInPlayer(picked, false);
      if (reqSeq !== sessionLoadSeq) return;
      const singleItem = singlePathToMediaQueueItem(
        picked,
        loaded.title,
        loaded.assetKind
      );
      const mergedItems = mergeMediaQueueItems(localQueueState.items, [singleItem]);
      if (mergedItems.length !== localQueueState.items.length) {
        persistAndSyncLocalQueue(
          {
            ...localQueueState,
            items: mergedItems,
          },
          true,
          true
        );
      }
      await applyLoadedSession(loaded);
      flashHud(`已载入：${loaded.title}`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleOpenPoster(item: MediaPosterItem): Promise<void> {
    const reqSeq = ++sessionLoadSeq;
    try {
      const loaded = await openPosterItemInPlayer(item.id, false);
      if (reqSeq !== sessionLoadSeq) return;
      await applyLoadedSession(loaded);
      flashHud(`正在播放：${item.title}`);
    } catch (e) {
      if (reqSeq === sessionLoadSeq) notify(errMsg(e));
    }
  }

  function ensureAudioGraph(): void {
    if (!videoEl) return;
    if (audioCtx && audioSourceVideoEl === videoEl) return;
    // If `<video>` was recreated, cleanly tear down the detached AudioContext before rebinding
    if (audioCtx && audioSourceVideoEl !== videoEl) {
      try {
        audioSourceNode?.disconnect();
        vocalProcessor?.dispose();
        gainNode?.disconnect();
        analyserNode?.disconnect();
        eqFilters.forEach((f) => f.disconnect());
        void audioCtx.close().catch(() => {});
      } catch {
        // Ignore teardown errors
      }
      audioCtx = null;
      audioSourceNode = null;
      audioSourceVideoEl = null;
      vocalProcessor = null;
      gainNode = null;
      analyserNode = null;
      eqFilters = [];
    }
    try {
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      audioCtx = new Ctx();
      audioSourceNode = audioCtx.createMediaElementSource(videoEl);
      audioSourceVideoEl = videoEl;
      eqFilters = EQ_BAND_FREQUENCIES_HZ.map((freq, idx) => {
        const f = audioCtx!.createBiquadFilter();
        f.type = idx === 0 ? 'lowshelf' : idx === EQ_BAND_FREQUENCIES_HZ.length - 1 ? 'highshelf' : 'peaking';
        f.frequency.value = freq;
        f.Q.value = 1.15;
        f.gain.value = 0;
        return f;
      });
      vocalProcessor = new WebAudioVocalProcessor(audioCtx);
      vocalProcessor.setMode(vocalMode);
      gainNode = audioCtx.createGain();
      gainNode.gain.value = volumePct / 100;
      analyserNode = audioCtx.createAnalyser();
      analyserNode.fftSize = 128;

      let tail: AudioNode = audioSourceNode;
      for (const f of eqFilters) {
        tail.connect(f);
        tail = f;
      }
      tail.connect(vocalProcessor.input);
      vocalProcessor.output.connect(gainNode);
      gainNode.connect(analyserNode);
      analyserNode.connect(audioCtx.destination);
      applyEqFiltersFromPrefs(playerPrefs);
    } catch {
      // Fall back to standard element volume when WebAudio unavailable
    }
  }

  function setVocalAudioMode(next: VocalAudioMode): void {
    ensureAudioGraph();
    vocalMode = next;
    vocalProcessor?.setMode(next);
    const label =
      next === 'karaoke_cancel'
        ? 'K歌伴奏消音（去除中置人声）'
        : next === 'vocal_boost'
          ? '人声清唱增强（中置人声提纯）'
          : '原声立体声';
    flashHud(`人声模式：${label}`);
  }

  async function handleExportVocalAndAccompaniment(): Promise<void> {
    const src = session?.filePathOrUri?.trim() || '';
    if (!src || src.startsWith('http') || vocalSeparating) return;
    vocalSeparating = true;
    flashHud('正在离线分离人声与伴奏音轨…');
    try {
      const rep = await isolateAudioVocalsWav(src, null, { mode: 'both' });
      const msg = rep.accompanimentOutputPath
        ? `已分离人声与伴奏音轨（${Math.round(rep.durationMs / 1000)}s · ${rep.sampleRate}Hz）`
        : `已提取人声音轨（${Math.round(rep.durationMs / 1000)}s · ${rep.sampleRate}Hz）`;
      flashHud(msg);
    } catch (err) {
      flashHud(err instanceof Error ? err.message : String(err));
    } finally {
      vocalSeparating = false;
    }
  }

  function formatOffsetSecLabel(ms: number): string {
    if (ms === 0) return '0.0s';
    const sec = (ms / 1000).toFixed(1);
    return ms > 0 ? `+${sec}s` : `${sec}s`;
  }

  function adjustSubtitleOffset(deltaOrReset: number | 'reset'): void {
    const next =
      deltaOrReset === 'reset'
        ? 0
        : Math.max(-30_000, Math.min(30_000, subtitleOffsetMs + deltaOrReset));
    subtitleOffsetMs = next;
    const trackKey = session?.filePathOrUri || session?.title || '';
    if (trackKey) {
      saveTrackLyricsOffsetMs(trackKey, next);
    }
    flashHud(`歌词 / 字幕时间偏移：${formatOffsetSecLabel(next)}`);
  }

  function handleAudioMetadataSaved(saved: AudioMetadataAndLyrics): void {
    if (session) {
      const nextCoverUrl = saved.coverBase64
        ? `data:${saved.coverMime || 'image/jpeg'};base64,${saved.coverBase64}`
        : '';
      session = {
        ...session,
        title: saved.title || session.title,
        titleTag: saved.title || session.titleTag,
        artistTag: saved.artist,
        albumTag: saved.album,
        coverArtUrl: nextCoverUrl,
      };
      coverArtFailed = false;
      syncOsMediaSession();
    }
    if (saved.hasSyncedLyrics && saved.lyrics.trim()) {
      const parsed = parseEnhancedLrcDocument(saved.lyrics);
      if (parsed.cues.length > 0) {
        cues = parsed.cues;
        enhancedKaraokeMap = parsed.karaokeMap;
      }
    }
    flashHud('已离线写入音频标签、专辑封面与内嵌歌词');
  }

  async function handleLoadBitmapSubtitlePath(path: string): Promise<void> {
    const doc = await parseBitmapSubtitlesFile(path);
    bitmapSubFormat = doc.format;
    bitmapSubPath = doc.filePath;
    bitmapSubCues = doc.cues;
    const fmtLabel = doc.format === 'vobsub' ? 'DVD VobSub' : '蓝光 PGS';
    flashHud(`已加载 ${fmtLabel} 图形字幕（共 ${doc.totalCues} 条画面字幕）`);
  }

  async function handleLoadBitmapSubtitle(): Promise<void> {
    try {
      const picked = await pickLocalBitmapSubtitleFile();
      if (!picked) return;
      await handleLoadBitmapSubtitlePath(picked);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleOcrBitmapSubtitles(): Promise<void> {
    if (!bitmapSubPath || bitmapOcrRunning) return;
    bitmapOcrRunning = true;
    try {
      flashHud('正在使用本机离线识字引擎识别图形字幕…');
      const res = await ocrBitmapSubtitlesToSrt({
        filePath: bitmapSubPath,
        autoTranslate: whisperAutoTranslate,
        targetLang: playerPrefs.translationTargetLang,
        outputFormat: 'srt',
      });
      if (res.cues.length === 0) {
        notify('未能从当前图形字幕中识别出有效文字内容');
        return;
      }
      cues = res.cues;
      enhancedKaraokeMap = new Map();
      subtitleMode = 'bilingual';
      flashHud(`图形字幕已转为双语文字字幕（共 ${res.cueCount} 条，可编辑导出 SRT/ASS）`);
    } catch (e) {
      notify(errMsg(e));
    } finally {
      bitmapOcrRunning = false;
    }
  }

  async function handleSetHdrToSdrMode(mode: HdrToSdrMode): Promise<void> {
    if (mode !== 'off') {
      try {
        await checkMediaProFeature('pro_video_enhance', 'HDR 色彩还原');
      } catch (e) {
        notify(errMsg(e));
        return;
      }
    }
    enhance = {
      ...enhance,
      enabled: mode !== 'off' ? true : enhance.enabled,
      hdrToSdrMode: mode,
      hdrToneMap: mode !== 'off',
    };
    requestSingleGlFrame();
    syncRenderLoopState();
    const label =
      mode === 'hdr10_aces'
        ? 'HDR10 影院映射 (PQ · ACES)'
        : mode === 'hlg_filmic'
          ? 'HLG 柔光映射 (Filmic)'
          : '已关闭 HDR 色彩还原';
    flashHud(label);
  }

  function applyEqFiltersFromPrefs(prefs: MediaPlayerPreferences): void {
    if (eqFilters.length === 0) return;
    const gains = getEqGainsForPreferences(prefs);
    eqFilters.forEach((f, idx) => {
      f.gain.value = gains[idx] ?? 0;
    });
  }

  function selectAudioEqPresetQuick(presetId: AudioEqPresetId): void {
    ensureAudioGraph();
    const found = AUDIO_EQ_PRESETS.find((p) => p.id === presetId);
    updatePlayerPrefs({
      ...playerPrefs,
      audioEqPreset: presetId,
      customEqBands: found ? [...found.gainsDb] : [...playerPrefs.customEqBands],
    });
    flashHud(`音效均衡器：${found?.label ?? '自定义'}`);
  }

  function setVolumePercent(nextPct: number): void {
    const cap = Math.max(100, playerPrefs.maxVolumePercent || 200);
    volumePct = Math.max(0, Math.min(cap, Math.round(nextPct)));
    if (volumePct > 0) lastSavedVolumePct = volumePct;
    muted = volumePct === 0;
    if (videoEl) {
      videoEl.muted = muted;
      if (gainNode) {
        videoEl.volume = 1.0;
        gainNode.gain.value = volumePct / 100;
      } else {
        videoEl.volume = Math.min(1.0, volumePct / 100);
      }
    }
    flashHud(`音量 ${volumePct}%${volumePct > 100 ? ' (增益)' : ''}`);
  }

  function setSpeed(next: number, showHud = true): void {
    playbackSpeed = clampPlaybackSpeed(next);
    if (videoEl) {
      videoEl.playbackRate = playbackSpeed;
    }
    if (showHud) flashHud(`倍速 ${playbackSpeed.toFixed(2)}×`);
  }

  function togglePlayPause(): void {
    if (!videoEl || !session) return;
    ensureAudioGraph();
    if (audioCtx && audioCtx.state === 'suspended') {
      void audioCtx.resume();
    }
    if (videoEl.paused) {
      void videoEl.play().catch((e) => notify(`播放启动失败：${errMsg(e)}`));
    } else {
      videoEl.pause();
    }
  }

  function seekToMs(targetMs: number): void {
    if (!videoEl || !session || !Number.isFinite(targetMs)) return;
    if (shadowPauseTimer) {
      clearTimeout(shadowPauseTimer);
      shadowPauseTimer = null;
    }
    const clamped = Math.max(0, Math.min(effectiveDurationMs || targetMs, Math.round(targetMs)));
    if (!usingTranscodeStream) {
      videoEl.currentTime = clamped / 1000;
      currentMs = clamped;
    } else {
      // Live FFmpeg remux/transcode seek by reloading stream at exact ?t=<sec>
      const sec = clamped / 1000;
      transcodeOffsetSec = sec;
      currentMs = 0;
      const wasPlaying = !videoEl.paused;
      videoEl.src = `${session.transcodeBaseUrl}?t=${sec.toFixed(3)}&audio=${activeAudioTrackOrdinal}`;
      videoEl.load();
      videoEl.playbackRate = playbackSpeed;
      if (wasPlaying) {
        void videoEl.play().catch(() => {});
      }
    }
    requestSingleGlFrame();
  }

  function stepFrames(deltaFrames: number): void {
    if (!videoEl || !session) return;
    if (!videoEl.paused) videoEl.pause();
    const fps = session.fps > 0 ? session.fps : 24;
    const nextMs = stepFramePositionMs(effectivePositionMs, effectiveDurationMs || 86_400_000, fps, deltaFrames);
    seekToMs(nextMs);
    flashHud(`逐帧 ${deltaFrames > 0 ? '+1F' : '-1F'} · ${formatTimecodeWithFrames(nextMs, fps)}`);
  }

  function switchAudioTrack(ordinal: number): void {
    if (!session || !videoEl) return;
    if (!ffmpegStatus.installed) {
      notify('切换多音轨需要先在「扩展插件」一键安装全格式影音扩展包');
      return;
    }
    usingTranscodeStream = true;
    activeAudioTrackOrdinal = ordinal;
    const posSec = effectivePositionMs / 1000;
    transcodeOffsetSec = posSec;
    currentMs = 0;
    const wasPlaying = !videoEl.paused;
    videoEl.src = `${session.transcodeBaseUrl}?t=${posSec.toFixed(3)}&audio=${ordinal}`;
    videoEl.load();
    videoEl.playbackRate = playbackSpeed;
    if (wasPlaying) void videoEl.play().catch(() => {});
    flashHud(`已切换至音轨 #${ordinal + 1}`);
  }

  function handleVideoTimeUpdate(): void {
    if (!videoEl) return;
    currentMs = Math.round(videoEl.currentTime * 1000);
    if (Number.isFinite(videoEl.duration) && videoEl.duration > 0 && !usingTranscodeStream) {
      durationMs = Math.round(videoEl.duration * 1000);
    }

    // Auto skip outro for TV series / courses when configured
    if (
      session &&
      playerPrefs.skipOutroSec > 0 &&
      effectiveDurationMs > (playerPrefs.skipIntroSec + playerPrefs.skipOutroSec + 10) * 1000 &&
      effectivePositionMs >= effectiveDurationMs - playerPrefs.skipOutroSec * 1000 &&
      outroSkippedForSessionId !== session.sessionId
    ) {
      outroSkippedForSessionId = session.sessionId;
      flashHud(`已自动跳过片尾 (${playerPrefs.skipOutroSec}s)`);
      handleVideoEnded();
      return;
    }

    // Evaluate A-B Intensive Listening Loop
    const decision = evaluateAbLoopTick(effectivePositionMs, abLoop);
    if (decision.completedMaxRepeats) {
      abLoop = { ...abLoop, enabled: false, repeatCount: decision.nextRepeatCount };
      flashHud('A-B 精听复读次数已完成');
    } else if (decision.shouldSeekToStart && abLoop.startMs !== null) {
      const loopStart = abLoop.startMs;
      abLoop = { ...abLoop, repeatCount: decision.nextRepeatCount };
      if (decision.shouldShadowPause) {
        videoEl.pause();
        flashHud(`跟读停顿 ${(decision.shadowPauseMs / 1000).toFixed(1)}s…`);
        if (shadowPauseTimer) clearTimeout(shadowPauseTimer);
        shadowPauseTimer = setTimeout(() => {
          seekToMs(loopStart);
          void videoEl?.play().catch(() => {});
        }, decision.shadowPauseMs);
      } else {
        seekToMs(loopStart);
      }
    }
  }

  function handleTimelineHover(e: MouseEvent): void {
    if (!session || !effectiveDurationMs) return;
    const bar = e.currentTarget as HTMLElement;
    const rect = bar.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    hoverPreviewPct = ratio * 100;
    hoverPreviewMs = Math.round(ratio * effectiveDurationMs);
    hoverPreviewVisible = true;
    if (session.assetKind === 'video' && ffmpegStatus.installed) {
      if (hoverDebounce) clearTimeout(hoverDebounce);
      // Quantize hover timestamp to 500ms buckets so micro-jitter hits the 120s HTTP frame cache
      const targetMs = Math.round(hoverPreviewMs / 500) * 500;
      const base = session.framePreviewBaseUrl;
      hoverDebounce = setTimeout(() => {
        hoverPreviewUrl = `${base}?ms=${targetMs}&w=260`;
      }, 110);
    }
  }

  function handleTimelineClick(e: MouseEvent): void {
    if (!effectiveDurationMs) return;
    const bar = e.currentTarget as HTMLElement;
    const rect = bar.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    seekToMs(Math.round(ratio * effectiveDurationMs));
  }

  // PotPlayer-grade Stage Pointer Gestures & Hold-for-2x
  function handleStagePointerDown(e: PointerEvent): void {
    if (
      (e.target as HTMLElement)?.closest(
        'button, input, select, .sub-word, .word-popover, .transport-bar, .queue-drawer, .jump-popover, .stage-topbar, .audio-lyrics-scroll, .subtitle-overlay'
      )
    ) {
      return;
    }
    if (e.button !== 0 || !stageEl) return;
    try {
      (e.currentTarget as HTMLElement)?.setPointerCapture?.(e.pointerId);
    } catch {
      // Ignore synthetic pointer events
    }
    gestureActive = true;
    gestureIntent = 'none';
    gestureStartX = e.clientX;
    gestureStartY = e.clientY;
    gestureStartMs = effectivePositionMs;
    gestureStartVol = volumePct;
    gestureStartBright = enhance.brightness;
    gestureStartSpeed = playbackSpeed;

    if (holdTimer) clearTimeout(holdTimer);
    holdTimer = setTimeout(() => {
      if (gestureActive && gestureIntent === 'none' && videoEl && !videoEl.paused) {
        holdBoostActive = true;
        speedBeforeBoost = playbackSpeed;
        setSpeed(Math.max(playerPrefs.holdBoostSpeed, playbackSpeed * 1.5), false);
        flashHud(`长按极速 ${playbackSpeed.toFixed(1)}×`);
      }
    }, 360);
  }

  function handleStagePointerMove(e: PointerEvent): void {
    if (!gestureActive || !stageEl) return;
    const dx = e.clientX - gestureStartX;
    const dy = e.clientY - gestureStartY;
    if (gestureIntent === 'none') {
      const rect = stageEl.getBoundingClientRect();
      const startRatio = (gestureStartX - rect.left) / Math.max(1, rect.width);
      gestureIntent = classifyMediaGesture(dx, dy, startRatio, e.shiftKey);
      if (gestureIntent !== 'none' && holdTimer) {
        clearTimeout(holdTimer);
        holdTimer = null;
      }
    }
    if (gestureIntent === 'seek' && effectiveDurationMs > 0) {
      const deltaMs = Math.round(dx * 80);
      const next = Math.max(0, Math.min(effectiveDurationMs, gestureStartMs + deltaMs));
      flashHud(`手势定位 ${formatDurationMmSs(next / 1000)} (${deltaMs >= 0 ? '+' : ''}${(deltaMs / 1000).toFixed(1)}s)`);
    } else if (gestureIntent === 'speed') {
      const nextSpd = clampPlaybackSpeed(gestureStartSpeed + dx * 0.008);
      setSpeed(nextSpd);
    } else if (gestureIntent === 'volume') {
      const nextVol = gestureStartVol - dy * 0.65;
      setVolumePercent(nextVol);
    } else if (gestureIntent === 'brightness') {
      if (!isPro) {
        flashHud('画质亮度调节为 Pro 专业版功能');
        return;
      }
      const nextBright = Math.max(-0.4, Math.min(0.4, gestureStartBright - dy * 0.0025));
      enhance = { ...enhance, enabled: true, brightness: Number(nextBright.toFixed(2)) };
      requestSingleGlFrame();
      flashHud(`亮度 ${nextBright >= 0 ? '+' : ''}${Math.round(nextBright * 100)}%`);
    }
  }

  function handleStagePointerUp(e: PointerEvent): void {
    if (holdTimer) {
      clearTimeout(holdTimer);
      holdTimer = null;
    }
    if (holdBoostActive) {
      holdBoostActive = false;
      setSpeed(speedBeforeBoost, false);
      flashHud(`恢复原倍速 ${speedBeforeBoost.toFixed(2)}×`);
      gestureActive = false;
      return;
    }
    if (!gestureActive) return;
    if (gestureIntent === 'seek' && effectiveDurationMs > 0) {
      const dx = e.clientX - gestureStartX;
      seekToMs(gestureStartMs + Math.round(dx * 80));
    }
    gestureActive = false;
    gestureIntent = 'none';
  }

  function handleStageWheel(e: WheelEvent): void {
    if (!session) return;
    const target = e.target as HTMLElement | null;
    if (target) {
      const scrollable = target.closest(
        '.queue-drawer, .qd-list, .audio-lyrics-scroll, .word-popover'
      ) as HTMLElement | null;
      if (scrollable && scrollable.scrollHeight > scrollable.clientHeight + 2) {
        return;
      }
    }
    e.preventDefault();
    const dir = e.deltaY < 0 ? 1 : -1;
    if (e.ctrlKey || (!e.shiftKey && playerPrefs.mouseWheelAction === 'zoom')) {
      zoomScale = Math.max(0.5, Math.min(4.0, Number((zoomScale + dir * 0.1).toFixed(2))));
      flashHud(`画面缩放 ${Math.round(zoomScale * 100)}%`);
    } else if (e.shiftKey || playerPrefs.mouseWheelAction === 'speed') {
      setSpeed(stepPlaybackSpeed(playbackSpeed, dir * playerPrefs.speedStep));
    } else if (playerPrefs.mouseWheelAction === 'seek') {
      seekToMs(effectivePositionMs + dir * playerPrefs.seekShortSec * 1000);
      flashHud(`滚轮定位 ${dir > 0 ? '+' : '-'}${playerPrefs.seekShortSec}s`);
    } else {
      ensureAudioGraph();
      setVolumePercent(volumePct + dir * playerPrefs.volumeStep);
    }
  }

  function handleStageDoubleClick(): void {
    if (playerPrefs.doubleClickAction === 'fullscreen') {
      void toggleFullscreen();
    } else {
      togglePlayPause();
    }
  }

  function handleKeydown(e: KeyboardEvent): void {
    if (!active) return;
    if (e.isComposing || e.keyCode === 229) return;
    if (jumpModalOpen && e.key === 'Escape') {
      e.preventDefault();
      jumpModalOpen = false;
      return;
    }
    if (settingsModalOpen || jumpModalOpen) return;
    if (hubView !== 'player') return;
    if (e.key === 'Escape') {
      if (lookupResult) {
        e.preventDefault();
        lookupResult = null;
        return;
      }
      if (showQueueDrawer) {
        e.preventDefault();
        showQueueDrawer = false;
        return;
      }
    }
    const targetEl = e.target as HTMLElement | null;
    const tag = targetEl?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if ((e.key === ' ' || e.key === 'Enter') && targetEl?.closest('button, a, summary')) return;

    const combo = normalizeKeyboardEventCombo(e);
    const action = resolveShortcutAction(combo, playerPrefs.keybindings);

    // Allow global UI modal/drawer shortcuts even before a file is loaded
    if (!session) {
      if (action === 'open_player_settings') {
        e.preventDefault();
        openPlayerModal('playback');
      } else if (action === 'toggle_shortcuts_help') {
        e.preventDefault();
        openPlayerModal('shortcuts');
      } else if (action === 'toggle_eq') {
        e.preventDefault();
        openPlayerModal('eq');
      } else if (action === 'toggle_queue') {
        e.preventDefault();
        showQueueDrawer = !showQueueDrawer;
      }
      return;
    }

    // Instant 0-9 percentage seek & Home/End (PotPlayer / YouTube / VLC standard)
    if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      if (e.key >= '0' && e.key <= '9' && effectiveDurationMs > 0) {
        e.preventDefault();
        const pct = Number(e.key) * 10;
        seekToMs(Math.round((effectiveDurationMs * pct) / 100));
        flashHud(`进度跳至 ${pct}%`);
        return;
      }
      if (e.key === 'Home') {
        e.preventDefault();
        seekToMs(0);
        flashHud('跳至开头 00:00');
        return;
      }
      if (e.key === 'End' && effectiveDurationMs > 0) {
        e.preventDefault();
        seekToMs(Math.max(0, effectiveDurationMs - 3000));
        flashHud('跳至片尾');
        return;
      }
    }

    if (!action) return;

    e.preventDefault();
    switch (action) {
      case 'play_pause':
        togglePlayPause();
        break;
      case 'seek_back_short':
        seekToMs(effectivePositionMs - playerPrefs.seekShortSec * 1000);
        flashHud(`快退 -${playerPrefs.seekShortSec}s`);
        break;
      case 'seek_fwd_short':
        seekToMs(effectivePositionMs + playerPrefs.seekShortSec * 1000);
        flashHud(`快进 +${playerPrefs.seekShortSec}s`);
        break;
      case 'seek_back_fine':
        seekToMs(effectivePositionMs - playerPrefs.seekFineSec * 1000);
        flashHud(`微退 -${playerPrefs.seekFineSec}s`);
        break;
      case 'seek_fwd_fine':
        seekToMs(effectivePositionMs + playerPrefs.seekFineSec * 1000);
        flashHud(`微进 +${playerPrefs.seekFineSec}s`);
        break;
      case 'seek_back_long':
        seekToMs(effectivePositionMs - playerPrefs.seekLongSec * 1000);
        flashHud(`快退 -${playerPrefs.seekLongSec}s`);
        break;
      case 'seek_fwd_long':
        seekToMs(effectivePositionMs + playerPrefs.seekLongSec * 1000);
        flashHud(`快进 +${playerPrefs.seekLongSec}s`);
        break;
      case 'seek_back_10':
        seekToMs(effectivePositionMs - 10_000);
        flashHud('快退 -10s');
        break;
      case 'seek_fwd_10':
        seekToMs(effectivePositionMs + 10_000);
        flashHud('快进 +10s');
        break;
      case 'frame_prev':
        stepFrames(-1);
        break;
      case 'frame_next':
        stepFrames(1);
        break;
      case 'jump_timestamp':
        jumpInputText = formatDurationMmSs(effectivePositionMs / 1000);
        jumpModalOpen = true;
        break;
      case 'speed_reset':
        setSpeed(1.0);
        break;
      case 'speed_down':
        setSpeed(stepPlaybackSpeed(playbackSpeed, -playerPrefs.speedStep));
        break;
      case 'speed_up':
        setSpeed(stepPlaybackSpeed(playbackSpeed, playerPrefs.speedStep));
        break;
      case 'speed_down_big':
        setSpeed(stepPlaybackSpeed(playbackSpeed, -0.25));
        break;
      case 'speed_up_big':
        setSpeed(stepPlaybackSpeed(playbackSpeed, 0.25));
        break;
      case 'vol_up':
        ensureAudioGraph();
        setVolumePercent(volumePct + playerPrefs.volumeStep);
        break;
      case 'vol_down':
        ensureAudioGraph();
        setVolumePercent(volumePct - playerPrefs.volumeStep);
        break;
      case 'mute':
        ensureAudioGraph();
        setVolumePercent(muted ? lastSavedVolumePct || 100 : 0);
        break;
      case 'fullscreen':
        void toggleFullscreen();
        break;
      case 'pip':
        void togglePictureInPicture();
        break;
      case 'always_on_top':
        void toggleWindowAlwaysOnTop();
        break;
      case 'cycle_aspect': {
        aspectMode = cycleAspectMode(aspectMode);
        flashHud(`画面比例：${aspectMode === 'auto' ? '自适应' : aspectMode}`);
        break;
      }
      case 'rotate_90':
        rotationDeg = (rotationDeg + 90) % 360;
        flashHud(`画面旋转 ${rotationDeg}°`);
        break;
      case 'flip_h':
        mirrorX = !mirrorX;
        flashHud(mirrorX ? '水平镜像：开' : '水平镜像：关');
        break;
      case 'zoom_in':
        zoomScale = Math.min(4.0, Number((zoomScale + 0.1).toFixed(2)));
        flashHud(`画面缩放 ${Math.round(zoomScale * 100)}%`);
        break;
      case 'zoom_out':
        zoomScale = Math.max(0.5, Number((zoomScale - 0.1).toFixed(2)));
        flashHud(`画面缩放 ${Math.round(zoomScale * 100)}%`);
        break;
      case 'zoom_reset':
        zoomScale = 1.0;
        rotationDeg = 0;
        mirrorX = false;
        aspectMode = 'auto';
        flashHud('画面缩放与旋转已重置');
        break;
      case 'capture_frame':
        void captureCurrentVideoFrame();
        break;
      case 'toggle_subtitle':
        subtitleMode = subtitleMode === 'off' ? 'bilingual' : 'off';
        flashHud(subtitleMode === 'off' ? '字幕已关闭' : '字幕已开启');
        break;
      case 'cycle_sub_mode': {
        const order: SubtitleDisplayMode[] = ['bilingual', 'primary', 'secondary', 'blind_mask', 'off'];
        subtitleMode = order[(order.indexOf(subtitleMode) + 1) % order.length];
        flashHud(`字幕模式：${subtitleMode}`);
        break;
      }
      case 'sub_delay_minus':
        adjustSubtitleOffset(-100);
        break;
      case 'sub_delay_plus':
        adjustSubtitleOffset(100);
        break;
      case 'sub_size_up':
        updatePlayerPrefs({
          ...playerPrefs,
          subtitleFontSizePx: Math.min(44, playerPrefs.subtitleFontSizePx + 2),
        });
        flashHud(`字幕字号 ${playerPrefs.subtitleFontSizePx}px`);
        break;
      case 'sub_size_down':
        updatePlayerPrefs({
          ...playerPrefs,
          subtitleFontSizePx: Math.max(14, playerPrefs.subtitleFontSizePx - 2),
        });
        flashHud(`字幕字号 ${playerPrefs.subtitleFontSizePx}px`);
        break;
      case 'prev_cue': {
        const prevMs = findAdjacentCueStartMs(cues, effectivePositionMs, -1, subtitleOffsetMs);
        if (prevMs !== null) {
          seekToMs(prevMs);
          flashHud('上一句台词');
        }
        break;
      }
      case 'next_cue': {
        const nextMs = findAdjacentCueStartMs(cues, effectivePositionMs, 1, subtitleOffsetMs);
        if (nextMs !== null) {
          seekToMs(nextMs);
          flashHud('下一句台词');
        }
        break;
      }
      case 'ab_mark_a':
        void markAbPoint('a');
        break;
      case 'ab_mark_b':
        void markAbPoint('b');
        break;
      case 'ab_loop_cue':
        void loopCurrentSubtitleCue();
        break;
      case 'ab_clear':
        clearAbLoop();
        break;
      case 'prev_track':
        void playAdjacentQueueItem(-1);
        break;
      case 'next_track':
        void playAdjacentQueueItem(1);
        break;
      case 'cycle_repeat': {
        const nextMode = cycleRepeatMode(playerPrefs.repeatMode);
        updatePlayerPrefs({ ...playerPrefs, repeatMode: nextMode });
        flashHud(`循环模式：${formatRepeatModeLabel(nextMode)}`);
        break;
      }
      case 'toggle_queue':
        showQueueDrawer = !showQueueDrawer;
        break;
      case 'toggle_eq':
        openPlayerModal('eq');
        break;
      case 'toggle_sleep_timer': {
        const steps = [0, 15, 30, 60, -1];
        const nextMin = steps[(steps.indexOf(playerPrefs.sleepTimerMinutes) + 1) % steps.length];
        updatePlayerPrefs({ ...playerPrefs, sleepTimerMinutes: nextMin });
        if (nextMin === 0) flashHud('睡眠定时已关闭');
        break;
      }
      case 'open_player_settings':
        openPlayerModal('playback');
        break;
      case 'toggle_shortcuts_help':
        openPlayerModal('shortcuts');
        break;
    }
  }

  // A-B Loop & Intensive Listening Actions
  async function markAbPoint(which: 'a' | 'b'): Promise<void> {
    try {
      await checkMediaProFeature('ai_subtitle_study', 'A-B 精听复读');
      if (which === 'a') {
        abLoop = { ...abLoop, startMs: effectivePositionMs, repeatCount: 0 };
        flashHud(`已设 A 点：${formatDurationMmSs(effectivePositionMs / 1000)}`);
      } else {
        const start = abLoop.startMs ?? Math.max(0, effectivePositionMs - 4000);
        if (effectivePositionMs <= start + 150) {
          notify('B 点时间必须晚于 A 点');
          return;
        }
        abLoop = { ...abLoop, startMs: start, endMs: effectivePositionMs, enabled: true, repeatCount: 0 };
        seekToMs(start);
        flashHud(`A-B 精听循环已开启 (${formatDurationMmSs(start / 1000)} → ${formatDurationMmSs(effectivePositionMs / 1000)})`);
      }
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function loopCurrentSubtitleCue(): Promise<void> {
    if (!activeCue) {
      notify('当前时间点无激活字幕，无法单句复读');
      return;
    }
    try {
      await checkMediaProFeature('ai_subtitle_study', '单句精听复读');
      const cueStart = Math.max(0, activeCue.startMs + subtitleOffsetMs);
      const cueEnd = Math.max(cueStart + 200, activeCue.endMs + subtitleOffsetMs);
      abLoop = {
        ...abLoop,
        startMs: cueStart,
        endMs: cueEnd,
        enabled: true,
        repeatCount: 0,
      };
      seekToMs(cueStart);
      flashHud('单句精听循环中');
    } catch (e) {
      notify(errMsg(e));
    }
  }

  function clearAbLoop(): void {
    if (shadowPauseTimer) clearTimeout(shadowPauseTimer);
    abLoop = { ...abLoop, enabled: false, startMs: null, endMs: null, repeatCount: 0 };
    flashHud('已清除 A-B 复读');
  }

  // Subtitle & Whisper & Word Lookup Actions
  async function handleLoadLocalSubtitle(): Promise<void> {
    try {
      const p = await pickLocalSubtitleFile();
      if (!p) return;
      const doc = await loadSubtitleFile(p, undefined, false);
      cues = doc.cues;
      flashHud(`已加载字幕（${doc.cues.length} 条 · ${doc.format.toUpperCase()}）`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleExtractEmbeddedSub(subOrdinal: number, codec: string): Promise<void> {
    if (!session) return;
    try {
      const doc = await extractEmbeddedMediaSubtitle(session.ticketId, subOrdinal, codec);
      cues = doc.cues;
      flashHud(`已提取内嵌字幕（${doc.cues.length} 条）`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleAddExternalFont(): Promise<void> {
    try {
      const p = await pickLocalFontFile();
      if (!p) return;
      const asset = await registerExternalFontFile(p);
      await loadExternalFontFace(asset.familyName, asset.fontUrl);
      registeredFonts = [...registeredFonts.filter((f) => f.id !== asset.id), asset];
      activeFontFamily = asset.familyName;
      flashHud(`已载入外挂字体：${asset.familyName}`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleStartWhisper(): Promise<void> {
    if (!session) return;
    try {
      whisperRunning = true;
      whisperProgress = 4;
      whisperStatusText = whisperVocalIsolation
        ? '正在启用人声提纯前处理并实时提取同步歌词…'
        : isAudioMode
          ? '正在极速提取实时歌词与双语翻译…'
          : '正在启动流式语音识别…';
      if (whisperVocalIsolation) {
        await startWhisperVocalIsolatedTranscribe({
          ticketId: session.ticketId,
          sessionId: session.sessionId,
          language: whisperLanguage,
          startSec: Math.floor(effectivePositionMs / 1000),
          durationTotalSec: effectiveDurationMs > 0 ? effectiveDurationMs / 1000 : 1800,
          chunkSec: 16,
          autoTranslate: whisperAutoTranslate,
          targetLang: playerPrefs.translationTargetLang,
          chineseScript: playerPrefs.chineseScriptMode,
          enableVocalIsolation: true,
        });
        flashHud('已启用人声提纯识词（抑制伴奏干扰）…');
      } else {
        await startWhisperRealtimeTranscribe({
          ticketId: session.ticketId,
          sessionId: session.sessionId,
          language: whisperLanguage,
          startSec: Math.floor(effectivePositionMs / 1000),
          durationTotalSec: effectiveDurationMs > 0 ? effectiveDurationMs / 1000 : 1800,
          chunkSec: 14,
          autoTranslate: whisperAutoTranslate,
          targetLang: playerPrefs.translationTargetLang,
          chineseScript: playerPrefs.chineseScriptMode,
        });
        flashHud(isAudioMode ? '正在实时提取歌词并同步翻译…' : '已启动本地流式实时字幕…');
      }
    } catch (e) {
      whisperRunning = false;
      whisperStatusText = '';
      notify(errMsg(e));
    }
  }

  async function handleStopWhisper(): Promise<void> {
    try {
      await cancelWhisperTranscribe();
    } catch {
      // Ignore transient cancel failure and reset UI flag
    } finally {
      whisperRunning = false;
      whisperStatusText = '';
      flashHud('已停止实时转录');
    }
  }

  async function handleBatchTranslateSubtitles(): Promise<void> {
    if (cues.length === 0 || translatingSubs) return;
    const seq = ++translateSeq;
    const targetSessionId = session?.sessionId ?? '';
    const snapshot = [...cues];
    translatingSubs = true;
    try {
      const translated = await translateSubtitleCues(
        snapshot,
        playerPrefs.translationTargetLang,
        playerPrefs.chineseScriptMode
      );
      if (seq !== translateSeq || (session?.sessionId ?? '') !== targetSessionId) return;
      cues = translated;
      subtitleMode = 'bilingual';
      flashHud(`已完成 ${cues.length} 条双语字幕翻译`);
    } catch (e) {
      if (seq === translateSeq) notify(errMsg(e));
    } finally {
      if (seq === translateSeq) translatingSubs = false;
    }
  }

  async function handleExportSubtitles(fmt: 'srt' | 'ass' | 'lrc'): Promise<void> {
    if (cues.length === 0) return;
    try {
      const defaultName = `${(session?.title || 'subtitles').replace(/[\\/:*?"<>|]/g, '_')}.bilingual.${fmt}`;
      const label = fmt === 'lrc' ? 'LRC 同步歌词' : `${fmt.toUpperCase()} 字幕`;
      const dst = await pickSaveExportFilePath('导出双语字幕 / 歌词', defaultName, label, [fmt]);
      if (!dst) return;
      const font = activeFontFamily === 'inherit' ? 'Noto Sans SC' : activeFontFamily;
      const bakedCues = applySubtitleOffsetToCues(cues, subtitleOffsetMs);
      const saved = await exportBilingualSubtitleFile(bakedCues, fmt, font, dst);
      const offsetNote = subtitleOffsetMs !== 0 ? `（已固化 ${formatOffsetSecLabel(subtitleOffsetMs)} 时间校准）` : '';
      notify(`已导出双语${fmt === 'lrc' ? '歌词' : '字幕'}${offsetNote}：${saved}`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleWordClick(word: string, cue: BilingualSubtitleCue): Promise<void> {
    const seq = ++lookupSeq;
    if (playerPrefs.pauseOnWordLookup && videoEl && !videoEl.paused) {
      videoEl.pause();
    }
    if (playerPrefs.autoSpeakOnWordLookup) {
      speakWord(word);
    }
    lookupContextSentence = cue.primaryText;
    lookupContextTranslation = cue.secondaryText;
    try {
      const res = await lookupStudyWord(word, cue.primaryText, false);
      if (seq !== lookupSeq) return;
      lookupResult = res;
    } catch (e) {
      if (seq === lookupSeq) notify(errMsg(e));
    }
  }

  async function handleWordAiExplain(): Promise<void> {
    if (!lookupResult || lookupLoadingAi) return;
    const seq = ++lookupSeq;
    const query = lookupResult.query;
    lookupLoadingAi = true;
    try {
      const res = await lookupStudyWord(query, lookupContextSentence, true);
      if (seq !== lookupSeq) return;
      lookupResult = res;
    } catch (e) {
      if (seq === lookupSeq) notify(errMsg(e));
    } finally {
      if (seq === lookupSeq) lookupLoadingAi = false;
    }
  }

  function speakWord(word: string): void {
    if (typeof window === 'undefined' || !('speechSynthesis' in window)) return;
    try {
      window.speechSynthesis.cancel();
      const u = new SpeechSynthesisUtterance(word);
      u.lang = 'en-US';
      u.rate = 0.9;
      window.speechSynthesis.speak(u);
    } catch {
      // Ignore TTS failures
    }
  }

  async function handleSaveLookupToVocab(): Promise<void> {
    if (!lookupResult) return;
    try {
      vocabCards = await saveVocabCard({
        id: '',
        word: lookupResult.query,
        lemma: lookupResult.lemma || lookupResult.query,
        phonetic: lookupResult.phonetic,
        pos: lookupResult.pos,
        meaningZh: lookupResult.meaningZh,
        contextSentence: lookupContextSentence,
        contextTranslation: lookupContextTranslation,
        mediaTitle: session?.title ?? '',
        mediaPath: session?.filePathOrUri ?? '',
        timestampMs: effectivePositionMs,
        createdAt: Date.now(),
        reviewCount: 1,
        mastered: false,
      });
      flashHud(`已加入生词本：${lookupResult.query}`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleExportVocab(fmt: 'anki' | 'markdown'): Promise<void> {
    if (vocabCards.length === 0) return;
    try {
      const ext = fmt === 'anki' ? 'tsv' : 'md';
      const dst = await pickSaveExportFilePath(
        fmt === 'anki' ? '导出 Anki 记忆卡片' : '导出 Markdown 生词笔记',
        `PinShot_Vocab.${ext}`,
        fmt === 'anki' ? 'Anki TSV' : 'Markdown',
        [ext]
      );
      if (!dst) return;
      const saved = await exportVocabCards(fmt, dst);
      notify(`生词本已导出：${saved}`);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleSelectEnhancePreset(presetId: string): Promise<void> {
    if (presetId !== 'original') {
      try {
        await checkMediaProFeature('pro_video_enhance', '实时画质增强');
      } catch (e) {
        notify(errMsg(e));
        return;
      }
    }
    enhance = applyEnhancePreset(enhance, presetId);
    flashHud(`画质模式：${VIDEO_ENHANCE_PRESETS.find((p) => p.id === presetId)?.label ?? presetId}`);
  }

  // Cloud / NAS Source Actions
  function selectSourcePreset(preset: MediaSourcePreset): void {
    editingSource = {
      id: '',
      name: preset.name.split('（')[0],
      kind: preset.kind,
      presetId: preset.id,
      endpoint: '',
      rootPath: preset.rootPathDefault,
      username: '',
      hasSecret: false,
      tmdbApiKeyConfigured: false,
      autoScrape: true,
      enabled: true,
      lastScannedAt: 0,
      itemCount: 0,
    };
    editingSecret = '';
    sourceTestMessage = '';
  }

  async function handlePickLocalFolderForSource(): Promise<void> {
    const dir = await pickDirectoryPath('选择本地电影 / 网课 / 音乐目录');
    if (dir) {
      editingSource = { ...editingSource, endpoint: dir };
      if (!editingSource.name) {
        editingSource = { ...editingSource, name: dir.split(/[\\/]/).filter(Boolean).pop() || '本地片库' };
      }
    }
  }

  async function handleTestSource(): Promise<void> {
    sourceTestMessage = '正在连接测试…';
    try {
      sourceTestMessage = await testMediaSourceConnection(editingSource, editingSecret || undefined);
    } catch (e) {
      sourceTestMessage = `连接失败：${errMsg(e)}`;
    }
  }

  async function handleSaveSource(): Promise<void> {
    if (savingSource) return;
    if (!editingSource.name.trim() || !editingSource.endpoint.trim()) {
      notify('请填写媒体源名称与服务器地址/路径');
      return;
    }
    savingSource = true;
    try {
      mediaSources = await saveMediaSource(editingSource, editingSecret || undefined, false);
      const savedMatch = mediaSources.find(
        (s) => s.id === editingSource.id || s.name === editingSource.name.trim()
      );
      if (savedMatch) {
        editingSource = { ...savedMatch };
      }
      editingSecret = '';
      sourceTestMessage = '媒体源已保存（凭据已存入系统钥匙串）';
      notify('云盘 / NAS 媒体源已保存');
    } catch (e) {
      notify(errMsg(e));
    } finally {
      savingSource = false;
    }
  }

  async function handleScrapeSource(sourceId: string): Promise<void> {
    busySourceId = sourceId;
    try {
      posterItems = await scrapeMediaSourceLibrary(sourceId, tmdbApiKey.trim() || undefined);
      mediaSources = await listMediaSources();
      notify(`刮削完成，海报墙共 ${posterItems.length} 部片源`);
      hubView = 'posters';
    } catch (e) {
      notify(errMsg(e));
    } finally {
      busySourceId = '';
    }
  }

  async function handleBrowseSource(sourceId: string, path = '/'): Promise<void> {
    const seq = ++browseSeq;
    browsingSourceId = sourceId;
    browsingPath = path;
    try {
      const entries = await browseMediaSourceDir(sourceId, path);
      if (seq !== browseSeq) return;
      browseEntries = entries;
    } catch (e) {
      if (seq === browseSeq) notify(errMsg(e));
    }
  }

  // Plugin Manager Actions
  async function handleDetectFfmpeg(): Promise<void> {
    if (detectingFfmpeg) return;
    detectingFfmpeg = true;
    ffmpegDetectMessage = '';
    try {
      const cands = await detectSystemFfmpeg();
      ffmpegStatus = await getFfmpegPluginStatus();
      if (cands.length > 0 && !ffmpegStatus.installed) {
        ffmpegStatus = await enableSystemFfmpeg(cands[0].path);
        const lowVerWarn =
          ffmpegStatus.meetsMinVersion === false
            ? '（本机组件版本偏低，建议点击一键更新以获得更佳兼容性）'
            : '';
        ffmpegDetectMessage = `已自动启用本机影音扩展组件${lowVerWarn}`;
        notify(ffmpegDetectMessage);
      } else if (cands.length === 0) {
        ffmpegDetectMessage = '本机暂未检测到已有组件，直接点击上方「一键安装」即可自动完成。';
        notify('未检测到本机已有组件，可直接点击一键安装');
      } else {
        ffmpegDetectMessage = '全格式影音扩展包已安装并处于正常状态。';
        notify('全格式影音扩展包已就绪');
      }
    } catch (e) {
      ffmpegDetectMessage = `检测失败：${errMsg(e)}`;
      notify(errMsg(e));
    } finally {
      detectingFfmpeg = false;
    }
  }

  async function handleDownloadOfficialFfmpeg(): Promise<void> {
    if (downloadingFfmpeg) return;
    downloadingFfmpeg = true;
    ffmpegDetectMessage = '';
    ffmpegDownloadProgress = {
      stage: 'checksum',
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 2,
      message: '正在准备下载全格式影音扩展包…',
    };
    try {
      ffmpegStatus = await downloadOfficialFfmpeg();
      ffmpegDetectMessage = '全格式影音扩展包已安装完成，更多格式播放与导出已解锁。';
      notify('全格式影音扩展包已安装就绪');
    } catch (e) {
      const msg = errMsg(e);
      ffmpegDetectMessage = msg;
      notify(`安装未完成：${msg}`);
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

  async function handlePickFfmpegBinary(): Promise<void> {
    const p = await pickLocalExecutablePath();
    if (!p) return;
    try {
      ffmpegStatus = await enableSystemFfmpeg(p);
      ffmpegDetectMessage =
        ffmpegStatus.meetsMinVersion === false
          ? '已导入本地组件，但版本偏低，建议点击一键更新'
          : '已导入并启用本地影音扩展组件。';
      notify('本地影音扩展组件已启用就绪');
    } catch (e) {
      ffmpegDetectMessage = errMsg(e);
      notify(errMsg(e));
    }
  }

  async function handleAutoConfigureWhisperEngine(silent = false): Promise<void> {
    if (configuringWhisperEngine) return;
    configuringWhisperEngine = true;
    try {
      whisperStatus = await ensureWhisperEngineReady(whisperUseMirror);
      if (!silent) {
        notify('离线语音扩展已自动配置完成，可直接使用');
      } else if (whisperStatus.binaryInstalled) {
        notify('检测到已安装离线语音包，已自动为您完成后台配置');
      }
    } catch (e) {
      if (!silent) {
        notify(errMsg(e));
      }
    } finally {
      configuringWhisperEngine = false;
    }
  }

  async function handlePickWhisperBinary(): Promise<void> {
    const p = await pickLocalExecutablePath();
    if (!p) return;
    try {
      whisperStatus = await enableWhisperBinary(p);
      notify('本地离线语音扩展组件已就绪');
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function handleDownloadWhisperModel(modelId: string): Promise<void> {
    downloadingModelId = modelId;
    const packTitle = getVoicePackDisplay(modelId, 0).title;
    try {
      whisperStatus = await downloadWhisperModel(modelId, whisperUseMirror);
      notify(`「${packTitle}」已下载并自动启用，可直接开始识别`);
    } catch (e) {
      notify(errMsg(e));
      try {
        whisperStatus = await getWhisperEngineStatus();
      } catch {
        // Ignore refresh race
      }
    } finally {
      downloadingModelId = '';
    }
  }

  async function handleSetActiveWhisperModel(modelId: string): Promise<void> {
    if (busyModelId) return;
    busyModelId = modelId;
    const packTitle = getVoicePackDisplay(modelId, 0).title;
    try {
      whisperStatus = await setActiveWhisperModel(modelId);
      if (!whisperStatus.binaryInstalled) {
        void handleAutoConfigureWhisperEngine(true);
      }
      notify(`已切换为「${packTitle}」`);
    } catch (e) {
      notify(`切换语音包失败：${errMsg(e)}`);
    } finally {
      busyModelId = '';
    }
  }

  async function handleDeleteWhisperModel(modelId: string): Promise<void> {
    if (busyModelId) return;
    busyModelId = modelId;
    confirmDeleteModelId = null;
    const packTitle = getVoicePackDisplay(modelId, 0).title;
    try {
      whisperStatus = await deleteWhisperModel(modelId);
      notify(`已删除「${packTitle}」并释放磁盘空间`);
    } catch (e) {
      notify(`删除语音包失败：${errMsg(e)}`);
    } finally {
      busyModelId = '';
    }
  }

  async function toggleFullscreen(): Promise<void> {
    if (!stageEl) return;
    try {
      if (!document.fullscreenElement) {
        await stageEl.requestFullscreen();
        isFullscreen = true;
      } else {
        await document.exitFullscreen();
        isFullscreen = false;
      }
    } catch {
      isFullscreen = !isFullscreen;
    }
  }

  // Dispose WebGL context & shrink backing store whenever enhancement is toggled off.
  function releaseGlEnhancerIfDisabled(): void {
    if (enhance.enabled) return;
    if (glEnhancer) {
      glEnhancer.dispose();
      glEnhancer = null;
      glEnhancerCanvas = null;
      glReady = false;
    }
    if (enhanceCanvasEl) {
      enhanceCanvasEl.width = 0;
      enhanceCanvasEl.height = 0;
    }
  }

  $effect(() => {
    if (!enhance.enabled) {
      releaseGlEnhancerIfDisabled();
    }
  });

  // On-demand GPU video enhancement & audio spectrum renderer (zero idle 60fps CPU/GPU burn)
  function ensureGlEnhancerBound(): boolean {
    if (!enhance.enabled || !enhanceCanvasEl || !videoEl || isAudioMode) {
      return false;
    }
    if (glEnhancer && glEnhancerCanvas !== enhanceCanvasEl) {
      glEnhancer.dispose();
      glEnhancer = null;
      glEnhancerCanvas = null;
      glReady = false;
    }
    if (!glEnhancer) {
      glEnhancer = new WebGlVideoEnhancer(enhanceCanvasEl);
      glEnhancerCanvas = enhanceCanvasEl;
      glReady = glEnhancer.isReady();
    }
    return glReady;
  }

  function requestSingleGlFrame(): void {
    if (ensureGlEnhancerBound() && glEnhancer && videoEl) {
      glEnhancer.renderFrame(videoEl, enhance, true);
    }
  }

  function stopRenderLoop(): void {
    if (renderRafId) {
      cancelAnimationFrame(renderRafId);
      renderRafId = 0;
    }
  }

  function syncRenderLoopState(): void {
    const visible = isPlayerVisible;
    const activeVideoGl =
      visible && session !== null && enhance.enabled && !isAudioMode && isPlaying;
    const activeSpectrum =
      visible && session !== null && isAudioMode && isPlaying && analyserNode !== null;
    if (!isAudioMode && spectrumCanvasBound) {
      spectrumCtx = null;
      spectrumCanvasBound = null;
      spectrumGrad = null;
      spectrumGradH = 0;
    }
    if (!activeVideoGl && !activeSpectrum) {
      stopRenderLoop();
      if (visible && session !== null && enhance.enabled && !isAudioMode) {
        requestSingleGlFrame();
      }
      return;
    }
    if (renderRafId) return;

    const tick = () => {
      const stillVisible = isPlayerVisible;
      const stillVideoGl =
        stillVisible && session !== null && enhance.enabled && !isAudioMode && isPlaying;
      const stillSpectrum =
        stillVisible && session !== null && isAudioMode && isPlaying && analyserNode !== null;
      if (!stillVideoGl && !stillSpectrum) {
        renderRafId = 0;
        return;
      }

      if (stillVideoGl && ensureGlEnhancerBound() && glEnhancer && videoEl) {
        glEnhancer.renderFrame(videoEl, enhance, false);
      }

      if (stillSpectrum && spectrumCanvasEl && analyserNode) {
        if (spectrumCanvasBound !== spectrumCanvasEl) {
          spectrumCtx = spectrumCanvasEl.getContext('2d');
          spectrumCanvasBound = spectrumCanvasEl;
          spectrumGrad = null;
          spectrumGradH = 0;
        }
        if (spectrumCtx) {
          if (!spectrumBins || spectrumBins.length !== analyserNode.frequencyBinCount) {
            spectrumBins = new Uint8Array(analyserNode.frequencyBinCount);
          }
          analyserNode.getByteFrequencyData(spectrumBins);
          const w = spectrumCanvasEl.width;
          const h = spectrumCanvasEl.height;
          if (!spectrumGrad || spectrumGradH !== h) {
            spectrumGrad = spectrumCtx.createLinearGradient(0, h, 0, 4);
            spectrumGrad.addColorStop(0, 'rgba(56, 189, 248, 0.85)');
            spectrumGrad.addColorStop(0.55, 'rgba(99, 102, 241, 0.92)');
            spectrumGrad.addColorStop(1, 'rgba(192, 132, 252, 0.96)');
            spectrumGradH = h;
          }
          spectrumCtx.clearRect(0, 0, w, h);
          const barCount = Math.min(36, spectrumBins.length);
          const gap = 4;
          const totalGap = gap * (barCount - 1);
          const barW = Math.max(4, Math.floor((w - 24 - totalGap) / barCount));
          const usedW = barCount * barW + totalGap;
          const offsetX = Math.floor((w - usedW) / 2);

          // Single batched path for all bars + single batched path for specular caps
          spectrumCtx.fillStyle = spectrumGrad;
          spectrumCtx.beginPath();
          const caps: Array<[number, number, number]> = [];
          for (let i = 0; i < barCount; i++) {
            const binIdx = Math.min(
              spectrumBins.length - 1,
              Math.floor((i * spectrumBins.length * 0.78) / barCount)
            );
            const ratio = spectrumBins[binIdx] / 255;
            const barH = Math.max(4, Math.round(ratio * (h - 10)));
            const x = offsetX + i * (barW + gap);
            const y = h - barH - 2;
            const r = Math.min(barW / 2, barH / 2, 4);
            spectrumCtx.moveTo(x, y + barH);
            spectrumCtx.lineTo(x, y + r);
            spectrumCtx.quadraticCurveTo(x, y, x + r, y);
            spectrumCtx.lineTo(x + barW - r, y);
            spectrumCtx.quadraticCurveTo(x + barW, y, x + barW, y + r);
            spectrumCtx.lineTo(x + barW, y + barH);
            spectrumCtx.closePath();
            if (ratio > 0.14) {
              caps.push([x + 1, Math.max(1, y - 2), Math.max(2, barW - 2)]);
            }
          }
          spectrumCtx.fill();
          if (caps.length > 0) {
            spectrumCtx.fillStyle = 'rgba(224, 242, 254, 0.85)';
            spectrumCtx.beginPath();
            for (const [cx, cy, cw] of caps) {
              spectrumCtx.rect(cx, cy, cw, 2);
            }
            spectrumCtx.fill();
          }
        }
      }

      renderRafId = requestAnimationFrame(tick);
    };
    renderRafId = requestAnimationFrame(tick);
  }

  async function enableEnhanceManualPro(): Promise<void> {
    if (enhance.enabled && isPro) {
      requestSingleGlFrame();
      syncRenderLoopState();
      return;
    }
    try {
      await checkMediaProFeature('pro_video_enhance', '轻量画质增强');
      enhance = { ...enhance, enabled: true };
      requestSingleGlFrame();
      syncRenderLoopState();
    } catch (e) {
      enhance = { ...createDefaultEnhanceParams(), enabled: false };
      notify(errMsg(e));
    }
  }

  $effect(() => {
    const el = videoEl;
    if (!el) return;
    const onEnterPip = () => {
      inPictureInPicture = true;
      onPipStateChange?.(true);
    };
    const onLeavePip = () => {
      inPictureInPicture = false;
      onPipStateChange?.(false);
    };
    el.addEventListener('enterpictureinpicture', onEnterPip);
    el.addEventListener('leavepictureinpicture', onLeavePip);
    return () => {
      el.removeEventListener('enterpictureinpicture', onEnterPip);
      el.removeEventListener('leavepictureinpicture', onLeavePip);
    };
  });

  $effect(() => {
    if (!active) {
      bgPickerOpen = false;
      dragOverActive = false;
    }
  });

  $effect(() => {
    void isFullscreen;
    void isPlaying;
    void isAudioMode;
    void showQueueDrawer;
    void jumpModalOpen;
    void lookupResult;
    if (!isFullscreen || !isPlaying || isAudioMode) {
      fsChromeHidden = false;
      if (fsIdleTimer) {
        clearTimeout(fsIdleTimer);
        fsIdleTimer = null;
      }
    } else {
      pokeFullscreenChrome();
    }
  });

  $effect(() => {
    // Re-evaluate on-demand render loop whenever playback state, tab/window visibility, or GPU enhance changes
    void isPlayerVisible;
    void session;
    void isPlaying;
    void isAudioMode;
    void enhance.enabled;
    syncRenderLoopState();
  });

  $effect(() => {
    // 60fps smooth karaoke sweep clock (only active while playing with visible lyrics/subtitles)
    const activeKaraoke =
      isPlayerVisible && isPlaying && karaokeSweepEnabled && cues.length > 0 && videoEl !== null;
    if (!activeKaraoke) {
      if (karaokeRafId) {
        cancelAnimationFrame(karaokeRafId);
        karaokeRafId = 0;
      }
      smoothPositionMs = effectivePositionMs;
      return;
    }
    const step = () => {
      if (!videoEl || !isPlaying || !isPlayerVisible) {
        karaokeRafId = 0;
        return;
      }
      smoothPositionMs = Math.round(transcodeOffsetSec * 1000 + videoEl.currentTime * 1000);
      karaokeRafId = requestAnimationFrame(step);
    };
    karaokeRafId = requestAnimationFrame(step);
    return () => {
      if (karaokeRafId) {
        cancelAnimationFrame(karaokeRafId);
        karaokeRafId = 0;
      }
    };
  });

  $effect(() => {
    // Only run the 10s resume-progress saver while actively playing a poster-wall item (zero idle wakeups)
    const posterId = session?.posterItemId;
    if (!isPlaying || !posterId) return;
    const timer = setInterval(() => {
      if (
        effectivePositionMs > 2000 &&
        Math.abs(effectivePositionMs - lastSavedProgressMs) >= 3000
      ) {
        lastSavedProgressMs = effectivePositionMs;
        void saveMediaPlaybackProgress(posterId, effectivePositionMs, effectiveDurationMs);
      }
    }, 10000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const activeId = activeCue?.id;
    if (!activeId || !isPlayerVisible) return;
    const behavior = preferredScrollBehavior();
    if (audioLyricsContainerEl) {
      const el = audioLyricsContainerEl.querySelector('.lyric-line.active') as HTMLElement | null;
      if (el) {
        el.scrollIntoView({ behavior, block: 'center', inline: 'nearest' });
      }
    }
    if (sidebarCueListEl && sidePanelTab === 'subtitles' && !editingSubtitles) {
      const el = sidebarCueListEl.querySelector('.cue-row.active') as HTMLElement | null;
      if (el) {
        el.scrollIntoView({ behavior, block: 'nearest', inline: 'nearest' });
      }
    }
  });

  onMount(() => {
    if (standalone) {
      hubView = loadActiveHubView();
    }
    void refreshAllData();

    let disposed = false;
    let unlisteners: Array<() => void> = [];

    void getMediaCustomBackground()
      .then((info) => {
        if (!disposed && info) {
          customBgInfo = info;
        }
      })
      .catch(() => {});

    void getAppSettings()
      .then((st) => {
        if (!disposed && st?.themeMode) {
          appThemeMode = st.themeMode;
        }
      })
      .catch(() => {});

    // Register all Tauri event listeners concurrently via Promise.all so late listeners never miss early events
    const subPromises: Array<Promise<() => void>> = [
      subscribeEvent<MediaPlayerSession>('media-player-session-updated', (payload) => {
        if (!disposed && payload && payload.sessionId !== session?.sessionId) {
          void applyLoadedSession(payload);
        }
      }),
      subscribeEvent<WhisperChunkEventPayload>('media-whisper-chunk', (payload) => {
        if (disposed || !payload || payload.sessionId !== session?.sessionId) return;
        if (payload.progressPct > 0 || payload.finished) {
          whisperProgress = payload.progressPct;
        }
        if (payload.message) {
          whisperStatusText = payload.message;
        }
        if (payload.cues.length > 0) {
          cues = mergeWhisperChunkCuesClient(cues, payload.cues, payload.chunkOffsetMs);
        }
        if (payload.finished) {
          whisperRunning = false;
          flashHud(payload.message || '实时双语歌词与字幕已完成');
        }
      }),
      subscribeEvent<WhisperDownloadProgressPayload>('whisper-download-progress', (payload) => {
        if (!disposed) downloadProgress = payload;
      }),
      subscribeEvent<FfmpegDownloadProgress>('ffmpeg-download-progress', (payload) => {
        if (!disposed && payload) {
          ffmpegDownloadProgress = payload;
        }
      }),
      subscribeEvent<FfmpegPluginStatus>('ffmpeg-status-updated', (payload) => {
        if (!disposed && payload && typeof payload === 'object' && 'installed' in payload) {
          ffmpegStatus = payload;
        }
      }),
      subscribeEvent<WhisperEngineStatus>('whisper-status-updated', (payload) => {
        if (!disposed && payload && typeof payload === 'object' && 'binaryInstalled' in payload) {
          whisperStatus = payload;
        }
      }),
      subscribeEvent<Partial<MediaPlayerPreferences>>('media-player-prefs-updated', (payload) => {
        if (disposed || !payload || typeof payload !== 'object') return;
        const merged = sanitizeMediaPlayerPreferences(payload, playerPrefs, true);
        const mergedJson = JSON.stringify(merged);
        if (mergedJson === lastBroadcastPrefsJson) {
          lastBroadcastPrefsJson = '';
          return;
        }
        if (mergedJson !== JSON.stringify(playerPrefs)) {
          updatePlayerPrefs(merged, false);
        }
      }),
      subscribeEvent<AppSettings | boolean>('settings-updated', (payload) => {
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
      }),
      subscribeEvent<MediaCustomBgInfo>('media-custom-bg-updated', (payload) => {
        if (!disposed && payload && typeof payload === 'object') {
          customBgInfo = payload;
        }
      }),
      subscribeEvent<boolean>('media-queue-updated', () => {
        if (disposed) return;
        const freshQueue = loadSavedMediaQueue();
        if (JSON.stringify(freshQueue) !== JSON.stringify(localQueueState)) {
          localQueueState = freshQueue;
          shuffleDeck = [];
          shuffleCursor = -1;
        }
      }),
    ];
    if (standalone) {
      subPromises.push(
        subscribeEvent<boolean>('media-player-updated', () => {
          if (disposed) return;
          hubView = loadActiveHubView();
          playerPrefs = loadMediaPlayerPreferences();
          void getMediaCustomBackground()
            .then((info) => {
              if (!disposed && info) customBgInfo = info;
            })
            .catch(() => {});
        })
      );
    }

    void Promise.all(subPromises)
      .then((fns) => {
        if (disposed) {
          fns.forEach((fn) => fn());
        } else {
          unlisteners = fns;
        }
      })
      .catch(() => {});

    let unlistenDrop: (() => void) | null = null;
    if (isTauriRuntime()) {
      void getCurrentWindow()
        .onDragDropEvent((event) => {
          if (disposed || !active) {
            dragOverActive = false;
            return;
          }
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            dragOverActive = true;
          } else if (event.payload.type === 'leave') {
            dragOverActive = false;
          } else if (event.payload.type === 'drop') {
            dragOverActive = false;
            if (event.payload.paths && event.payload.paths.length > 0) {
              void handleDroppedLocalPaths(event.payload.paths);
            }
          }
        })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlistenDrop = fn;
          }
        })
        .catch(() => {});
    }

    const onKey = (ev: KeyboardEvent) => {
      if (!active || ev.isComposing || ev.keyCode === 229) return;
      if (bgPickerOpen && ev.key === 'Escape') {
        bgPickerOpen = false;
        return;
      }
      if (editingSubtitles && ev.key === 'Escape') {
        toggleSubtitleEditing();
        return;
      }
      if (isFullscreen) {
        pokeFullscreenChrome();
      }
      handleKeydown(ev);
    };
    const onFsChange = () => {
      isFullscreen = Boolean(document.fullscreenElement);
    };
    const onVisibilityChange = () => {
      pageHidden = document.hidden;
    };
    const onPointerDownOutside = (ev: PointerEvent) => {
      if (!bgPickerOpen) return;
      const target = ev.target as Node | null;
      const inTrigger = Boolean(bgPickerEl && target && bgPickerEl.contains(target));
      const inPopover = Boolean(bgPickerPopoverEl && target && bgPickerPopoverEl.contains(target));
      if (!inTrigger && !inPopover) {
        bgPickerOpen = false;
      }
    };
    const onViewportResize = () => {
      if (bgPickerOpen) {
        updateBgPickerPosition();
      }
    };
    const inTauri = isTauriRuntime();
    const onStorageSync = (ev: StorageEvent) => {
      if (ev.key === 'pinshot_media_player_prefs_v1' && !inTauri) {
        updatePlayerPrefs(loadMediaPlayerPreferences(), false);
      } else if (ev.key === MEDIA_PLAY_QUEUE_STORAGE_KEY) {
        localQueueState = loadSavedMediaQueue();
        shuffleDeck = [];
        shuffleCursor = -1;
      } else if (ev.key === 'pinshot.theme.v1') {
        const saved = getSavedThemePreference();
        if (saved) appThemeMode = saved;
      }
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('pointerdown', onPointerDownOutside);
    window.addEventListener('resize', onViewportResize);
    window.addEventListener('storage', onStorageSync);
    document.addEventListener('fullscreenchange', onFsChange);
    document.addEventListener('visibilitychange', onVisibilityChange);

    return () => {
      disposed = true;
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('pointerdown', onPointerDownOutside);
      window.removeEventListener('resize', onViewportResize);
      window.removeEventListener('storage', onStorageSync);
      document.removeEventListener('fullscreenchange', onFsChange);
      document.removeEventListener('visibilitychange', onVisibilityChange);
      unlistenDrop?.();
      unlisteners.forEach((fn) => fn());
    };
  });

  onDestroy(() => {
    stopRenderLoop();
    if (fsIdleTimer) {
      clearTimeout(fsIdleTimer);
      fsIdleTimer = null;
    }
    if (whisperRunning) {
      whisperRunning = false;
      void cancelWhisperTranscribe().catch(() => {});
    }
    if (videoEl) {
      videoEl.pause();
      videoEl.removeAttribute('src');
      videoEl.load();
    }
    if (hudTimer) clearTimeout(hudTimer);
    if (hoverDebounce) clearTimeout(hoverDebounce);
    if (holdTimer) clearTimeout(holdTimer);
    if (prefsSaveTimer) {
      clearTimeout(prefsSaveTimer);
      saveMediaPlayerPreferences(playerPrefs);
    }
    if (shadowPauseTimer) clearTimeout(shadowPauseTimer);
    if (sleepInterval) clearInterval(sleepInterval);
    if (karaokeRafId) {
      cancelAnimationFrame(karaokeRafId);
      karaokeRafId = 0;
    }
    glEnhancer?.dispose();
    glEnhancer = null;
    glEnhancerCanvas = null;
    vocalProcessor?.dispose();
    vocalProcessor = null;
    if (audioCtx) {
      void audioCtx.close().catch(() => {});
    }
    if (typeof navigator !== 'undefined' && 'mediaSession' in navigator) {
      try {
        navigator.mediaSession.metadata = null;
        for (const action of [
          'play',
          'pause',
          'seekbackward',
          'seekforward',
          'previoustrack',
          'nexttrack',
          'seekto',
        ] as MediaSessionAction[]) {
          navigator.mediaSession.setActionHandler(action, null);
        }
      } catch {
        // Ignore unsupported mediaSession cleanup
      }
    }
  });
</script>

<div
  class="media-hub"
  class:standalone
  class:has-custom-bg-img={hasActiveCustomBgImage}
  data-bg-skin={playerPrefs.uiBgTheme}
>
  {#if hasActiveCustomBgImage}
    <div class="hub-custom-bg-layer" aria-hidden="true">
      <img
        class="hub-custom-bg-img"
        src={customBgInfo.imageUrl}
        alt=""
        decoding="async"
        style={`filter: blur(${playerPrefs.customBgBlurPx}px); transform: scale(${playerPrefs.customBgBlurPx > 0 ? 1.07 : 1});`}
      />
      <div
        class="hub-custom-bg-scrim"
        style={`background: rgba(8, 12, 22, ${playerPrefs.customBgDimPct / 100});`}
      ></div>
      <div class="hub-custom-bg-vignette"></div>
    </div>
  {/if}
  {#if dragOverActive}
    <div class="hub-drop-overlay" role="status" aria-live="polite">
      <div class="hub-drop-card">
        <Icon name="upload" size={28} />
        <strong>释放文件立即载入</strong>
        <span>支持视频 / 无损音频 · SRT / ASS / LRC 字幕 · 自定义背景图片 · 外挂字体</span>
      </div>
    </div>
  {/if}
  <!-- Top Hub Header & Sub-View Navigation -->
  <header class="hub-header">
    <div class="hub-tabs" role="tablist" aria-label="全能影音与 AI 精听子模块">
      <button
        type="button"
        class="hub-tab"
        class:active={hubView === 'player'}
        aria-label="切换到沉浸影音与精听播放台"
        onclick={() => {
          hubView = 'player';
          saveActiveHubView('player');
        }}
      >
        <Icon name="film" size={15} />
        <span>影院与精听</span>
      </button>
      <button
        type="button"
        class="hub-tab"
        class:active={hubView === 'posters'}
        aria-label="切换到云盘 NAS 刮削海报墙"
        onclick={() => {
          hubView = 'posters';
          saveActiveHubView('posters');
        }}
      >
        <Icon name="grid" size={15} />
        <span>刮削海报墙</span>
        {#if posterItems.length > 0}
          <span class="pill-count mono">{posterItems.length}</span>
        {/if}
      </button>
      <button
        type="button"
        class="hub-tab"
        class:active={hubView === 'sources'}
        aria-label="切换到云盘 NAS 媒体源管理"
        onclick={() => {
          hubView = 'sources';
          saveActiveHubView('sources');
        }}
      >
        <Icon name="cloud" size={15} />
        <span>云盘 / NAS 源</span>
        {#if mediaSources.length > 0}
          <span class="pill-count mono">{mediaSources.length}</span>
        {/if}
      </button>
      <button
        type="button"
        class="hub-tab"
        class:active={hubView === 'engines'}
        aria-label="切换到扩展插件中心"
        onclick={() => {
          hubView = 'engines';
          saveActiveHubView('engines');
        }}
      >
        <Icon name="sparkles" size={15} />
        <span>扩展插件</span>
        {#if installedPluginCount > 0}
          <span class="pill-count mono">{installedPluginCount}</span>
        {/if}
      </button>
    </div>

    <div class="hub-actions">
      <!-- Commercial Appearance & Background Skin Switcher -->
      <div class="bg-picker-wrap" bind:this={bgPickerEl}>
        <button
          type="button"
          bind:this={bgPickerTriggerEl}
          class="btn-ghost-sm bg-picker-trigger"
          class:open={bgPickerOpen}
          aria-haspopup="dialog"
          aria-expanded={bgPickerOpen}
          aria-label="切换影音界面外观与背景皮肤"
          onclick={toggleBgPicker}
        >
          {#if hasActiveCustomBgImage}
            <img class="bg-swatch-thumb" src={customBgInfo.imageUrl} alt="" decoding="async" aria-hidden="true" />
          {:else}
            <span class="bg-swatch-dot" style={`background: ${activeBgThemeDef.swatch};`} aria-hidden="true"></span>
          {/if}
          <Icon name="palette" size={14} />
          <span>背景</span>
        </button>
      </div>

      <button
        type="button"
        class="btn-primary-sm"
        aria-label="打开本地任意视频或音频文件"
        onclick={handleOpenLocalMedia}
      >
        <Icon name="play" size={14} />
        <span>打开音视频</span>
      </button>
      <button
        type="button"
        class="btn-ghost-sm"
        disabled={queueScanning}
        aria-label="打开本地音视频文件夹并递归载入播放队列"
        onclick={() => void handleOpenLocalFolder(false)}
      >
        <Icon name="folder" size={14} />
        <span>{queueScanning ? '扫描中…' : '打开文件夹'}</span>
      </button>
      {#if !standalone}
        <button
          type="button"
          class="btn-ghost-sm"
          aria-label="弹出独立影院播放窗口"
          onclick={() => {
            if (typeof document !== 'undefined' && document.pictureInPictureElement === videoEl) {
              void document.exitPictureInPicture().catch(() => {});
            }
            if (videoEl && !videoEl.paused) {
              videoEl.pause();
            }
            saveActiveHubView(hubView);
            saveMediaPlayerPreferences(playerPrefs);
            void openMediaPlayerPopout();
          }}
        >
          <Icon name="external-link" size={14} />
          <span>独立影院窗</span>
        </button>
      {/if}
    </div>
  </header>

  {#if statusBanner}
    <div class="status-strip">
      <span>{statusBanner}</span>
      <button type="button" class="icon-x" aria-label="关闭提示" onclick={() => (statusBanner = '')}>
        <Icon name="x" size={13} />
      </button>
    </div>
  {/if}

  <!-- ==================================================================== -->
  <!-- VIEW 1: UNIVERSAL MEDIA PLAYER + AI BILINGUAL SUBTITLE STUDY STUDIO  -->
  <!-- Kept mounted across tab switches so audio & hardware video enhancement contexts never detach -->
  <!-- ==================================================================== -->
  <div
    class="player-shell"
    class:with-side={showSidePanel}
    class:tab-hidden={hubView !== 'player'}
    inert={hubView !== 'player'}
    aria-hidden={hubView !== 'player'}
  >
      <section
        class="stage-area"
        class:stage-video-active={Boolean(session) && !isAudioMode}
        class:fs-chrome-hidden={fsChromeHidden && isFullscreen && isPlaying && !isAudioMode}
        data-bg-skin={playerPrefs.uiBgTheme}
        bind:this={stageEl}
        onpointerdown={(e) => {
          pokeFullscreenChrome();
          handleStagePointerDown(e);
        }}
        onpointermove={(e) => {
          if (isFullscreen) pokeFullscreenChrome();
          handleStagePointerMove(e);
        }}
        onpointerup={handleStagePointerUp}
        onpointercancel={handleStagePointerUp}
        onwheel={handleStageWheel}
        aria-label="音视频播放舞台"
      >
        {#if playerPrefs.uiBgTheme === 'album_ambient' && !(Boolean(session) && !isAudioMode)}
          <div class="stage-cover-aura" aria-hidden="true">
            {#if session?.coverArtUrl && !coverArtFailed}
              <img class="stage-cover-aura-img" src={session.coverArtUrl} alt="" decoding="async" />
            {:else}
              <div class="stage-cover-aura-mesh" class:playing={isPlaying && isPlayerVisible}></div>
            {/if}
          </div>
        {/if}
        {#if !session}
          <div class="empty-stage">
            <div class="empty-icon"><Icon name="film" size={40} /></div>
            <h2>全格式影音播放 · 实时双语歌词与精听</h2>
            <p>
              通吃主流高清视频与无损音乐格式，支持实时歌词字幕与双语翻译、A-B 句级复读、划词秒查释义、外挂字体渲染与实时画质增强。
            </p>
            <div class="empty-cta-row">
              <button
                type="button"
                class="btn-primary"
                aria-label="选择本地视频或音频立即播放"
                onclick={handleOpenLocalMedia}
              >
                <Icon name="play" size={15} />
                <span>打开音视频</span>
              </button>
              <button
                type="button"
                class="btn-ghost"
                disabled={queueScanning}
                aria-label="选择包含音频或视频的本地文件夹组建连播队列"
                onclick={() => void handleOpenLocalFolder(false)}
              >
                <Icon name="folder" size={15} />
                <span>{queueScanning ? '扫描文件夹中…' : '打开文件夹'}</span>
              </button>
              <button
                type="button"
                class="btn-ghost"
                aria-label="前往云盘 NAS 海报墙选片"
                onclick={() => (hubView = 'posters')}
              >
                <Icon name="grid" size={15} />
                <span>打开刮削海报墙</span>
              </button>
            </div>
            <div class="shortcut-hints mono">
              <span>Space 播放/暂停</span>
              <span>C / X / Z 精细调速</span>
              <span>, / . 逐帧步进</span>
              <span>A / B / Alt+L 精听复读</span>
              <span>拖画面 定位/亮度/音量</span>
            </div>
          </div>
        {:else}
          <!-- Top Title Overlay -->
          <div class="stage-topbar">
            <div class="media-title-group">
              <span class="media-badge">{session.extension.toUpperCase()}</span>
              {#if session.width > 0}
                <span class="media-badge mono">{session.width}×{session.height} · {session.fps.toFixed(1)}fps</span>
              {/if}
              {#if session.playbackStrategy !== 'direct_native'}
                <span class="media-badge accent">增强播放</span>
              {/if}
              <strong class="media-title-text" title={session.fileName}>{session.title}</strong>
            </div>
            <div class="topbar-btns">
              <button
                type="button"
                class="hud-pill-btn"
                aria-label="展开或收起播放队列 (Q)"
                onclick={() => (showQueueDrawer = !showQueueDrawer)}
              >
                <Icon name="layers" size={14} />
                <span>队列 ({activeQueue.length})</span>
              </button>
              <button
                type="button"
                class="hud-pill-btn"
                aria-label="打开 10 段音效均衡器 (Shift+E)"
                onclick={() => openPlayerModal('eq')}
              >
                <Icon name="sliders" size={14} />
                <span>10段EQ</span>
              </button>
              <button
                type="button"
                class="hud-pill-btn"
                aria-label="打开播放操控设置与片头片尾跳过 (Ctrl+,)"
                onclick={() => openPlayerModal('playback')}
              >
                <Icon name="settings" size={14} />
                <span>播放设置</span>
              </button>
              <button
                type="button"
                class="hud-pill-btn"
                aria-label="查看播放器快捷键大全 (? / F1)"
                onclick={() => openPlayerModal('shortcuts')}
              >
                <Icon name="keyboard" size={14} />
                <span>快捷键 ?</span>
              </button>
              <button
                type="button"
                class="hud-pill-btn"
                aria-label="切换右侧精听字幕与画质面板"
                onclick={() => (showSidePanel = !showSidePanel)}
              >
                <Icon name="book-open" size={14} />
                <span>{showSidePanel ? '收起精听栏' : '展开精听栏'}</span>
              </button>
            </div>
          </div>

          <!-- Video OR Audio Vinyl Stage -->
          <div class="viewport-center">
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              bind:this={videoEl}
              src={session.streamUrl}
              crossorigin="anonymous"
              class={`media-video ${videoAspectClass}`}
              class:hidden-by-gl={enhance.enabled && glReady && !isAudioMode}
              class:hidden-audio={isAudioMode}
              style={`${videoTransformStyle} filter: ${enhance.enabled && !glReady ? buildCssEnhanceFilter(enhance) : 'none'};`}
              onplay={() => {
                isPlaying = true;
                if (audioCtx && audioCtx.state === 'suspended') {
                  void audioCtx.resume().catch(() => {});
                }
                syncOsMediaSession();
              }}
              onpause={() => {
                isPlaying = false;
                if (audioCtx && audioCtx.state === 'running') {
                  void audioCtx.suspend().catch(() => {});
                }
                if (shadowPauseTimer) {
                  clearTimeout(shadowPauseTimer);
                  shadowPauseTimer = null;
                }
                if (session?.posterItemId && effectivePositionMs > 2000 && Math.abs(effectivePositionMs - lastSavedProgressMs) >= 1500) {
                  lastSavedProgressMs = effectivePositionMs;
                  void saveMediaPlaybackProgress(session.posterItemId, effectivePositionMs, effectiveDurationMs);
                }
              }}
              onerror={() => {
                isPlaying = false;
                notify('媒体流加载或解码失败，请检查文件是否完整、网络源是否在线，或启用解码扩展后重试');
              }}
              onseeked={() => requestSingleGlFrame()}
              onended={() => {
                if (audioCtx && audioCtx.state === 'running') {
                  void audioCtx.suspend().catch(() => {});
                }
                handleVideoEnded();
              }}
              ontimeupdate={handleVideoTimeUpdate}
              onloadedmetadata={() => {
                if (videoEl) {
                  videoEl.playbackRate = playbackSpeed;
                  (videoEl as HTMLVideoElement & { preservesPitch?: boolean }).preservesPitch = playerPrefs.preservePitch;
                  syncOsMediaSession();
                  if (session && initialAutoSeekSessionId !== session.sessionId) {
                    initialAutoSeekSessionId = session.sessionId;
                    aspectMode = playerPrefs.defaultAspectMode;
                    subtitleFontSize = playerPrefs.subtitleFontSizePx;
                    outroSkippedForSessionId = '';
                    if (playerPrefs.autoResume && session.resumePositionMs > 5000 && transcodeOffsetSec === 0) {
                      seekToMs(session.resumePositionMs);
                      flashHud(`已从 ${formatDurationMmSs(session.resumePositionMs / 1000)} 断点续播`);
                    } else if (playerPrefs.skipIntroSec > 0 && transcodeOffsetSec === 0) {
                      seekToMs(playerPrefs.skipIntroSec * 1000);
                      flashHud(`已自动跳过片头 ${playerPrefs.skipIntroSec}s`);
                    }
                  }
                  requestSingleGlFrame();
                }
              }}
              ondblclick={handleStageDoubleClick}
            ></video>

            {#if !isAudioMode && enhance.enabled}
              <canvas
                bind:this={enhanceCanvasEl}
                class={`media-video ${videoAspectClass}`}
                class:hidden-by-gl={!glReady}
                style={videoTransformStyle}
                ondblclick={handleStageDoubleClick}
              ></canvas>
            {/if}

            {#if isAudioMode}
              <div class="audio-studio">
                <div class="audio-ambient-glow" class:playing={isPlaying && isPlayerVisible} aria-hidden="true"></div>

                <div class="audio-hero-row">
                  <div class="vinyl-disc" class:spinning={isPlaying && isPlayerVisible}>
                    {#if session.coverArtUrl && !coverArtFailed}
                      <img
                        src={session.coverArtUrl}
                        alt={session.title}
                        decoding="async"
                        onerror={() => (coverArtFailed = true)}
                      />
                    {:else}
                      <div class="vinyl-grooves" aria-hidden="true"></div>
                      <div class="vinyl-center-hub">
                        <Icon name="music" size={28} />
                      </div>
                    {/if}
                  </div>
                </div>

                <div class="audio-meta">
                  <h3 title={session.title}>{session.title}</h3>
                  <p class="audio-subline">
                    <span>{session.artistTag || '高清无损音频'}</span>
                    {#if session.albumTag && session.albumTag !== session.title}
                      <span class="meta-dot">·</span>
                      <span>{session.albumTag}</span>
                    {/if}
                  </p>
                  <div class="eq-pills">
                    {#each AUDIO_EQ_PRESETS.slice(0, 6) as p}
                      <button
                        type="button"
                        class="mini-chip"
                        class:active={playerPrefs.audioEqPreset === p.id}
                        aria-label={`切换到${p.label}音效预设`}
                        onclick={() => selectAudioEqPresetQuick(p.id)}
                      >
                        {p.label}
                      </button>
                    {/each}
                    <button
                      type="button"
                      class="mini-chip eq-more-chip"
                      aria-label="打开完整 10 段图形均衡器"
                      onclick={() => openPlayerModal('eq')}
                    >
                      10段精调
                    </button>
                  </div>
                  <div class="vocal-mode-bar" role="group" aria-label="实时 K 歌消音与人声增强模式">
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={vocalMode === 'normal'}
                      aria-label="切换为原声立体声模式"
                      onclick={() => setVocalAudioMode('normal')}
                    >
                      原声
                    </button>
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={vocalMode === 'karaoke_cancel'}
                      aria-label="开启 K 歌伴奏消音模式"
                      onclick={() => setVocalAudioMode('karaoke_cancel')}
                    >
                      K歌伴奏消音
                    </button>
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={vocalMode === 'vocal_boost'}
                      aria-label="开启人声清唱增强模式"
                      onclick={() => setVocalAudioMode('vocal_boost')}
                    >
                      人声清唱增强
                    </button>
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={karaokeSweepEnabled}
                      aria-label="切换逐字卡拉 OK 扫光高亮"
                      onclick={() => {
                        karaokeSweepEnabled = !karaokeSweepEnabled;
                        flashHud(karaokeSweepEnabled ? '逐字卡拉OK高亮：开' : '逐字卡拉OK高亮：关');
                      }}
                    >
                      逐字高亮
                    </button>
                    {#if session.filePathOrUri && !session.filePathOrUri.startsWith('http')}
                      <button
                        type="button"
                        class="mini-chip"
                        aria-label="编辑本地音频标签、封面与内嵌歌词"
                        onclick={() => (tagModalOpen = true)}
                      >
                        <Icon name="edit" size={11} />
                        <span>标签 / 封面</span>
                      </button>
                      <button
                        type="button"
                        class="mini-chip"
                        disabled={vocalSeparating}
                        aria-label="离线分离并导出人声与伴奏 WAV 音轨"
                        onclick={() => void handleExportVocalAndAccompaniment()}
                      >
                        <Icon name={vocalSeparating ? 'loader' : 'sparkles'} size={11} />
                        <span>{vocalSeparating ? '分离中…' : '导出人声/伴奏'}</span>
                      </button>
                    {/if}
                  </div>
                </div>

                <canvas bind:this={spectrumCanvasEl} class="spectrum-canvas" width="520" height="58"></canvas>

                {#if playerPrefs.showSyncedLyricsInAudio && cues.length > 0}
                  <div
                    bind:this={audioLyricsContainerEl}
                    class="audio-lyrics-scroll"
                    aria-label="音频同步滚动歌词"
                  >
                    {#each cues as lyric (lyric.id)}
                      {@const isCurLyric = activeCue?.id === lyric.id}
                      <button
                        type="button"
                        class="lyric-line"
                        class:active={isCurLyric}
                        aria-label={`跳转到歌词 ${lyric.primaryText}`}
                        onclick={() => seekToMs(lyric.startMs)}
                      >
                        {#if isCurLyric && activeKaraokeSweep && activeCueTiming && activeCueTiming.syllables.length > 0}
                          <span class="lyric-p karaoke-line">
                            {#each activeCueTiming.syllables as syl, sIdx}
                              <span
                                class="karaoke-syl"
                                style={`--sweep-pct: ${Math.round((activeKaraokeSweep.syllableProgress[sIdx] ?? 0) * 100)}%;`}
                              >{syl.text}</span>
                            {/each}
                          </span>
                        {:else}
                          <span class="lyric-p">{lyric.primaryText}</span>
                        {/if}
                        {#if lyric.secondaryText}
                          <small class="lyric-s">{lyric.secondaryText}</small>
                        {/if}
                      </button>
                    {/each}
                  </div>
                  <div class="lyrics-offset-bar compact" role="group" aria-label="实时歌词时间偏移校准">
                    <span class="offset-label mono">偏移 {formatOffsetSecLabel(subtitleOffsetMs)}</span>
                    <button type="button" class="mini-chip" aria-label="歌词提前 0.5 秒" onclick={() => adjustSubtitleOffset(-500)}>-0.5s</button>
                    <button type="button" class="mini-chip" aria-label="歌词提前 0.1 秒" onclick={() => adjustSubtitleOffset(-100)}>-0.1s</button>
                    <button type="button" class="mini-chip" aria-label="歌词偏移归零" onclick={() => adjustSubtitleOffset('reset')}>归零</button>
                    <button type="button" class="mini-chip" aria-label="歌词延后 0.1 秒" onclick={() => adjustSubtitleOffset(100)}>+0.1s</button>
                    <button type="button" class="mini-chip" aria-label="歌词延后 0.5 秒" onclick={() => adjustSubtitleOffset(500)}>+0.5s</button>
                  </div>
                {/if}
              </div>
            {/if}

            {#if showQueueDrawer}
              <div class="queue-drawer" role="region" aria-label="播放队列与文件夹连播列表">
                <div class="qd-head">
                  <div class="qd-title-wrap">
                    <strong>播放队列 ({activeQueue.length})</strong>
                    {#if queueFolderBadge}
                      <span class="qd-source-badge" title={localQueueState.rootFolderPath || queueFolderBadge}>
                        {queueFolderBadge}
                      </span>
                    {/if}
                  </div>
                  <div class="qd-ops">
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="切换循环或随机播放模式"
                      onclick={() => {
                        const m = cycleRepeatMode(playerPrefs.repeatMode);
                        updatePlayerPrefs({ ...playerPrefs, repeatMode: m });
                        if (m === 'shuffle') {
                          shuffleDeck = buildShuffledQueueOrder(
                            playbackPoolQueue.length,
                            findActiveIndexInQueue(playbackPoolQueue)
                          );
                          shuffleCursor = 0;
                        }
                        flashHud(`播放模式：${formatRepeatModeLabel(m)}`);
                      }}
                    >
                      {formatRepeatModeLabel(playerPrefs.repeatMode)}
                    </button>
                    <button type="button" class="mini-icon-btn" aria-label="关闭队列" onclick={() => (showQueueDrawer = false)}>
                      <Icon name="x" size={14} />
                    </button>
                  </div>
                </div>

                <div class="qd-toolbar">
                  <button
                    type="button"
                    class="mini-chip"
                    disabled={queueScanning}
                    aria-label="打开文件夹替换当前播放队列"
                    onclick={() => void handleOpenLocalFolder(false)}
                  >
                    打开文件夹
                  </button>
                  <button
                    type="button"
                    class="mini-chip"
                    disabled={queueScanning}
                    aria-label="追加另一个文件夹中的音视频到播放队列"
                    onclick={() => void handleOpenLocalFolder(true)}
                  >
                    追加文件夹
                  </button>
                  {#if session?.filePathOrUri && session.sourceKind === 'local_folder'}
                    <button
                      type="button"
                      class="mini-chip"
                      disabled={queueScanning}
                      aria-label="扫描当前播放文件所在目录加入队列"
                      onclick={() => void handleLoadSiblingFolderToQueue()}
                    >
                      加载同目录
                    </button>
                  {/if}
                  {#if activeQueue.length > 1}
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label="重新随机洗牌当前播放队列"
                      onclick={handleReshuffleQueue}
                    >
                      重新洗牌
                    </button>
                  {/if}
                  {#if usingLocalQueue}
                    <button
                      type="button"
                      class="mini-chip qd-danger-chip"
                      aria-label="清空当前本地播放队列"
                      onclick={handleClearLocalQueue}
                    >
                      清空队列
                    </button>
                  {/if}
                </div>

                <div class="qd-filter-bar">
                  <div class="qd-filter-pills" role="tablist" aria-label="按音视频类型筛选播放队列">
                    <button
                      type="button"
                      class="qd-pill"
                      class:active={localQueueState.filterKind === 'all'}
                      aria-label="显示队列全部音视频"
                      onclick={() => handleSetQueueFilter('all')}
                    >
                      全部
                    </button>
                    <button
                      type="button"
                      class="qd-pill"
                      class:active={localQueueState.filterKind === 'audio'}
                      aria-label="仅显示队列中的音频曲目"
                      onclick={() => handleSetQueueFilter('audio')}
                    >
                      仅音频
                    </button>
                    <button
                      type="button"
                      class="qd-pill"
                      class:active={localQueueState.filterKind === 'video'}
                      aria-label="仅显示队列中的视频文件"
                      onclick={() => handleSetQueueFilter('video')}
                    >
                      仅视频
                    </button>
                  </div>
                  <label class="qd-sub-toggle">
                    <input
                      type="checkbox"
                      checked={localQueueState.includeSubfolders}
                      aria-label="扫描文件夹时包含全部子文件夹"
                      onchange={(e) =>
                        void handleToggleIncludeSubfolders((e.currentTarget as HTMLInputElement).checked)}
                    />
                    <span>包含子文件夹</span>
                  </label>
                </div>

                <input
                  type="search"
                  class="qd-search-input"
                  placeholder="搜索队列曲目、目录或格式…"
                  aria-label="搜索播放队列中的音视频"
                  bind:value={queueSearchQuery}
                />

                {#if activeQueue.length === 0}
                  <p class="muted-empty">
                    点击上方「打开文件夹」即可递归载入目录内全部视频与无损音乐，也可直接把文件夹拖入播放舞台。
                  </p>
                {:else if visibleFilteredQueue.length === 0}
                  <p class="muted-empty">当前筛选条件下没有匹配的音视频曲目。</p>
                {:else}
                  <div class="qd-list">
                    {#each visibleFilteredQueue as qItem, idx (qItem.id)}
                      <div class="qd-row" class:active={isQueueItemActive(qItem)}>
                        <button
                          type="button"
                          class="qd-item"
                          class:active={isQueueItemActive(qItem)}
                          aria-label={`播放队列第 ${idx + 1} 项 ${qItem.title}`}
                          onclick={() => void playQueueItem(qItem)}
                        >
                          <span class="qd-idx mono">{idx + 1}</span>
                          <span class="qd-title-col">
                            <span class="qd-title">{qItem.title}</span>
                            {#if qItem.folderName}
                              <span class="qd-folder-sub">{qItem.folderName}</span>
                            {/if}
                          </span>
                          <span class="qd-ext mono">{qItem.extension.toUpperCase()}</span>
                        </button>
                        {#if usingLocalQueue}
                          <button
                            type="button"
                            class="qd-remove-btn"
                            title="从队列移除此项"
                            aria-label={`从播放队列移除 ${qItem.title}`}
                            onclick={() => handleRemoveQueueItem(qItem.id)}
                          >
                            ×
                          </button>
                        {/if}
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}

            {#if jumpModalOpen}
              <div class="jump-popover" role="dialog" aria-label="精准跳转到时间戳">
                <strong>精准跳转时间戳 (快捷键 G)</strong>
                <div class="jump-row">
                  <input
                    type="text"
                    placeholder="如 1:23:45、12:30 或 95"
                    aria-label="输入目标时间戳"
                    bind:value={jumpInputText}
                    onkeydown={(ev) => {
                      if (ev.key === 'Enter') {
                        const target = parseJumpTimestampToMs(jumpInputText);
                        if (target !== null) {
                          seekToMs(target);
                          flashHud(`已跳转至 ${formatDurationMmSs(target / 1000)}`);
                          jumpModalOpen = false;
                        } else {
                          flashHud('时间格式无效，请输入如 12:30 或 1:05:20');
                        }
                      } else if (ev.key === 'Escape') {
                        jumpModalOpen = false;
                      }
                    }}
                  />
                  <button
                    type="button"
                    class="btn-primary-xs"
                    aria-label="确认跳转时间戳"
                    onclick={() => {
                      const target = parseJumpTimestampToMs(jumpInputText);
                      if (target !== null) {
                        seekToMs(target);
                        flashHud(`已跳转至 ${formatDurationMmSs(target / 1000)}`);
                        jumpModalOpen = false;
                      }
                    }}
                  >
                    跳转
                  </button>
                  <button type="button" class="mini-icon-btn" aria-label="取消跳转" onclick={() => (jumpModalOpen = false)}>
                    <Icon name="x" size={14} />
                  </button>
                </div>
              </div>
            {/if}

            <!-- Center Gesture / Speed / Frame HUD -->
            {#if hudOverlayText}
              <div class="center-hud mono">{hudOverlayText}</div>
            {/if}

            <!-- Blu-ray PGS (.sup) & DVD VobSub (.idx/.sub) Bitmap Subtitle Overlay -->
            {#if activeBitmapCue && !isAudioMode && subtitleMode !== 'off'}
              <div class="bitmap-sub-overlay" aria-label="蓝光或 DVD 图形字幕叠加层">
                <img
                  class="bitmap-sub-img"
                  src={`data:image/png;base64,${activeBitmapCue.pngBase64}`}
                  alt="图形字幕画面"
                  style={`left: ${(activeBitmapCue.x / Math.max(1, activeBitmapCue.canvasWidth)) * 100}%; top: ${(activeBitmapCue.y / Math.max(1, activeBitmapCue.canvasHeight)) * 100}%; width: ${(activeBitmapCue.width / Math.max(1, activeBitmapCue.canvasWidth)) * 100}%;`}
                />
              </div>
            {/if}

            <!-- Interactive Bilingual Subtitle Overlay (External Font + Click-to-Lookup + Karaoke Sweep) -->
            {#if activeCue && subtitleMode !== 'off' && !(isAudioMode && playerPrefs.showSyncedLyricsInAudio && cues.length > 0)}
              <div
                class="subtitle-overlay"
                class:blind-masked={subtitleMode === 'blind_mask' && !blindRevealed}
                style={`font-family: ${activeFontFamily === 'inherit' ? 'inherit' : `"${sanitizeCssFontFamily(activeFontFamily)}", sans-serif`}; bottom: ${playerPrefs.subtitleBottomMarginPx + 72}px; background: rgba(2, 6, 23, ${playerPrefs.subtitleBgOpacity});`}
                onmouseenter={() => (blindRevealed = true)}
                onmouseleave={() => (blindRevealed = false)}
                role="region"
                aria-label="双语交互字幕区"
              >
                {#if subtitleMode !== 'secondary'}
                  <div class="sub-primary" style={`font-size: ${subtitleFontSize}px; color: ${playerPrefs.subtitlePrimaryColor};`}>
                    {#if karaokeSweepEnabled && activeKaraokeSweep && activeCueTiming && activeCueTiming.syllables.length > 0 && activeCueTokens.every((t) => !t.clickable)}
                      {#each activeCueTiming.syllables as syl, sIdx}
                        <span
                          class="karaoke-syl"
                          style={`--sweep-pct: ${Math.round((activeKaraokeSweep.syllableProgress[sIdx] ?? 0) * 100)}%;`}
                        >{syl.text}</span>
                      {/each}
                    {:else}
                      {#each activeCueTokens as tok, tIdx}
                        {@const tokPct =
                          karaokeSweepEnabled && activeKaraokeSweep
                            ? Math.round(
                                Math.max(
                                  0,
                                  Math.min(
                                    1,
                                    activeKaraokeSweep.lineProgress * Math.max(1, activeCueTokens.length) - tIdx
                                  )
                                ) * 100
                              )
                            : 0}
                        {#if tok.clickable}
                          <button
                            type="button"
                            class="sub-word"
                            class:karaoke-syl={karaokeSweepEnabled && Boolean(activeKaraokeSweep)}
                            style={karaokeSweepEnabled && activeKaraokeSweep ? `--sweep-pct: ${tokPct}%;` : ''}
                            aria-label={`查词 ${tok.text}`}
                            onclick={() => void handleWordClick(tok.normalizedWord, activeCue)}
                          >
                            {tok.text}
                          </button>
                        {:else}
                          <span
                            class:karaoke-syl={karaokeSweepEnabled && Boolean(activeKaraokeSweep)}
                            style={karaokeSweepEnabled && activeKaraokeSweep ? `--sweep-pct: ${tokPct}%;` : ''}
                          >{tok.text}</span>
                        {/if}
                      {/each}
                    {/if}
                  </div>
                {/if}
                {#if (subtitleMode === 'bilingual' || subtitleMode === 'secondary' || subtitleMode === 'blind_mask') && activeCue.secondaryText}
                  <div class="sub-secondary" style={`font-size: ${Math.max(14, Math.round(subtitleFontSize * 0.78))}px; color: ${playerPrefs.subtitleSecondaryColor};`}>
                    {activeCue.secondaryText}
                  </div>
                {/if}
              </div>
            {/if}

            <!-- Instant Offline Dictionary & AI Context Popover -->
            {#if lookupResult}
              <div class="word-popover" role="dialog" aria-label="划词查译词典卡片">
                <div class="wp-head">
                  <div>
                    <strong>{lookupResult.query}</strong>
                    {#if lookupResult.phonetic}
                      <span class="wp-phonetic mono">{lookupResult.phonetic}</span>
                    {/if}
                    {#if lookupResult.pos}
                      <span class="wp-pos">{lookupResult.pos}</span>
                    {/if}
                  </div>
                  <div class="wp-head-btns">
                    <button
                      type="button"
                      class="mini-icon-btn"
                      aria-label="朗读单词发音"
                      onclick={() => speakWord(lookupResult?.query || '')}
                    >
                      <Icon name="volume-2" size={14} />
                    </button>
                    <button
                      type="button"
                      class="mini-icon-btn"
                      aria-label="关闭划词词典"
                      onclick={() => (lookupResult = null)}
                    >
                      <Icon name="x" size={14} />
                    </button>
                  </div>
                </div>
                <p class="wp-meaning">{lookupResult.meaningZh}</p>
                <div class="wp-source">{lookupResult.source}</div>
                <div class="wp-actions">
                  <button
                    type="button"
                    class="btn-primary-xs"
                    aria-label="加入生词本并绑定当前视频时间点"
                    onclick={handleSaveLookupToVocab}
                  >
                    <Icon name="star" size={13} />
                    <span>加入生词本</span>
                  </button>
                  <button
                    type="button"
                    class="btn-ghost-xs"
                    disabled={lookupLoadingAi}
                    aria-label="使用 AI 结合当前台词语境精讲"
                    onclick={handleWordAiExplain}
                  >
                    <Icon name="sparkles" size={13} />
                    <span>{lookupLoadingAi ? '解析中…' : 'AI 语境精讲'}</span>
                  </button>
                </div>
              </div>
            {/if}
          </div>

          <!-- PotPlayer-Grade Transport & A-B Loop Control Bar -->
          <div class="transport-bar">
            <!-- Timeline Scrubber with Frame Hover Preview & A-B Highlight -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="timeline-track"
              onmousemove={handleTimelineHover}
              onmouseleave={() => {
                hoverPreviewVisible = false;
                if (hoverDebounce) {
                  clearTimeout(hoverDebounce);
                  hoverDebounce = null;
                }
              }}
              onclick={handleTimelineClick}
            >
              {#if hoverPreviewVisible}
                <div class="frame-hover-pop" style={`left: ${Math.max(8, Math.min(92, hoverPreviewPct))}%;`}>
                  {#if hoverPreviewUrl && !isAudioMode}
                    <img src={hoverPreviewUrl} alt="帧预览" decoding="async" />
                  {/if}
                  <span class="mono">{formatTimecodeWithFrames(hoverPreviewMs, session.fps || 24)}</span>
                </div>
              {/if}

              {#if abLoop.startMs !== null && abLoop.endMs !== null && effectiveDurationMs > 0}
                <div
                  class="ab-range-highlight"
                  style={`left: ${(abLoop.startMs / effectiveDurationMs) * 100}%; width: ${((abLoop.endMs - abLoop.startMs) / effectiveDurationMs) * 100}%;`}
                ></div>
              {/if}

              <div
                class="timeline-fill"
                style={`width: ${effectiveDurationMs > 0 ? Math.min(100, (effectivePositionMs / effectiveDurationMs) * 100) : 0}%;`}
              >
                <span class="timeline-thumb" aria-hidden="true"></span>
              </div>
            </div>

            <div class="transport-row">
              <div class="t-left">
                <button
                  type="button"
                  class="t-btn"
                  title="上一曲 / 上一集 (PageUp)"
                  aria-label="播放上一集或上一首"
                  onclick={() => void playAdjacentQueueItem(-1)}
                >
                  <Icon name="skip-back" size={14} />
                </button>
                <button
                  type="button"
                  class="t-btn play-btn"
                  aria-label={isPlaying ? '暂停播放' : '开始播放'}
                  onclick={togglePlayPause}
                >
                  <Icon name={isPlaying ? 'pause' : 'play'} size={16} />
                </button>
                <button
                  type="button"
                  class="t-btn"
                  title="下一曲 / 下一集 (PageDown)"
                  aria-label="播放下一集或下一首"
                  onclick={() => void playAdjacentQueueItem(1)}
                >
                  <Icon name="skip-forward" size={14} />
                </button>
                {#if !isAudioMode}
                  <button
                    type="button"
                    class="t-btn"
                    title="上一帧 (F / ,)"
                    aria-label="逐帧后退一帧"
                    onclick={() => stepFrames(-1)}
                  >
                    <span>-1F</span>
                  </button>
                  <button
                    type="button"
                    class="t-btn"
                    title="下一帧 (D / .)"
                    aria-label="逐帧前进一帧"
                    onclick={() => stepFrames(1)}
                  >
                    <span>+1F</span>
                  </button>
                {/if}
                <span class="time-readout mono">
                  {formatDurationMmSs(effectivePositionMs / 1000)} / {formatDurationMmSs(effectiveDurationMs / 1000)}
                </span>
              </div>

              <!-- A-B Intensive Study Strip -->
              <div class="t-mid">
                <button
                  type="button"
                  class="ab-btn"
                  class:active={abLoop.startMs !== null}
                  title="设定 A 点 (快捷键 A)"
                  aria-label="设定 A-B 复读起点 A"
                  onclick={() => void markAbPoint('a')}
                >
                  A
                </button>
                <button
                  type="button"
                  class="ab-btn"
                  class:active={abLoop.enabled}
                  title="设定 B 点并开始循环 (快捷键 B)"
                  aria-label="设定 A-B 复读终点 B"
                  onclick={() => void markAbPoint('b')}
                >
                  B
                </button>
                <button
                  type="button"
                  class="ab-btn"
                  title="单句复读当前字幕 (快捷键 Alt+L)"
                  aria-label="单句循环当前台词"
                  onclick={() => void loopCurrentSubtitleCue()}
                >
                  <Icon name="repeat" size={13} />
                  <span>单句</span>
                </button>
                {#if abLoop.enabled || abLoop.startMs !== null}
                  <button
                    type="button"
                    class="ab-btn"
                    title="句间跟读停顿"
                    aria-label="切换跟读停顿间隔"
                    onclick={() => {
                      const next = abLoop.shadowPauseMs === 0 ? 1500 : abLoop.shadowPauseMs === 1500 ? 3000 : 0;
                      abLoop = { ...abLoop, shadowPauseMs: next };
                      flashHud(next === 0 ? '关闭跟读停顿' : `跟读停顿 ${(next / 1000).toFixed(1)}s`);
                    }}
                  >
                    停顿{(abLoop.shadowPauseMs / 1000).toFixed(1)}s
                  </button>
                  <button
                    type="button"
                    class="ab-btn"
                    aria-label="清除 A-B 复读"
                    onclick={clearAbLoop}
                  >
                    <Icon name="x" size={12} />
                  </button>
                {/if}
              </div>

              <div class="t-right">
                <!-- Precision Speed Selector (0.1x - 16x) -->
                <div class="speed-group">
                  <button
                    type="button"
                    class="t-btn-xs"
                    aria-label="减速 0.1 倍"
                    onclick={() => setSpeed(stepPlaybackSpeed(playbackSpeed, -0.1))}
                  >-</button>
                  <select
                    class="speed-select mono"
                    aria-label="选择播放倍速"
                    value={playbackSpeed}
                    onchange={(e) => setSpeed(Number((e.currentTarget as HTMLSelectElement).value))}
                  >
                    {#each SPEED_PRESETS as sp}
                      <option value={sp}>{sp}×</option>
                    {/each}
                    {#if !SPEED_PRESETS.includes(playbackSpeed)}
                      <option value={playbackSpeed}>{playbackSpeed.toFixed(2)}×</option>
                    {/if}
                  </select>
                  <button
                    type="button"
                    class="t-btn-xs"
                    aria-label="加速 0.1 倍"
                    onclick={() => setSpeed(stepPlaybackSpeed(playbackSpeed, 0.1))}
                  >+</button>
                </div>

                <!-- Subtitle Mode Cycle -->
                <button
                  type="button"
                  class="t-btn"
                  aria-label="切换双语字幕显示模式"
                  onclick={() => {
                    const order: SubtitleDisplayMode[] = ['bilingual', 'primary', 'secondary', 'blind_mask', 'off'];
                    const next = order[(order.indexOf(subtitleMode) + 1) % order.length];
                    subtitleMode = next;
                    const labels: Record<SubtitleDisplayMode, string> = {
                      bilingual: '双语字幕',
                      primary: '仅原文',
                      secondary: '仅译文',
                      blind_mask: '盲听遮罩（悬停揭示）',
                      off: '字幕关闭',
                    };
                    flashHud(labels[next]);
                  }}
                >
                  <span>
                    {subtitleMode === 'bilingual'
                      ? '双语'
                      : subtitleMode === 'primary'
                        ? '原文'
                        : subtitleMode === 'secondary'
                          ? '译文'
                          : subtitleMode === 'blind_mask'
                            ? '盲听'
                            : '关字幕'}
                  </span>
                </button>

                <!-- Volume 0 - 200% -->
                <div class="vol-group">
                  <button
                    type="button"
                    class="t-btn-xs"
                    aria-label={muted ? '取消静音' : '静音'}
                    onclick={() => setVolumePercent(muted ? (lastSavedVolumePct || 100) : 0)}
                  >
                    <Icon name={muted ? 'volume-x' : 'volume-2'} size={14} />
                  </button>
                  <input
                    type="range"
                    min="0"
                    max={playerPrefs.maxVolumePercent || 200}
                    step="5"
                    aria-label="调节音量增益"
                    value={volumePct}
                    oninput={(e) => {
                      ensureAudioGraph();
                      setVolumePercent(Number((e.currentTarget as HTMLInputElement).value));
                    }}
                  />
                  <button
                    type="button"
                    class="vol-pct mono"
                    class:boosted={volumePct > 100}
                    title="点击一键恢复 100% 标准音量"
                    aria-label={`当前音量 ${volumePct}%，点击恢复 100%`}
                    onclick={() => {
                      ensureAudioGraph();
                      setVolumePercent(100);
                    }}
                  >
                    {volumePct}%
                  </button>
                </div>

                <button
                  type="button"
                  class="t-btn"
                  title={`播放模式：${formatRepeatModeLabel(playerPrefs.repeatMode)} (R)`}
                  aria-label={`切换播放循环与随机模式（当前：${formatRepeatModeLabel(playerPrefs.repeatMode)}）`}
                  onclick={() => {
                    const nextMode = cycleRepeatMode(playerPrefs.repeatMode);
                    updatePlayerPrefs({ ...playerPrefs, repeatMode: nextMode });
                    if (nextMode === 'shuffle') {
                      shuffleDeck = buildShuffledQueueOrder(
                        playbackPoolQueue.length,
                        findActiveIndexInQueue(playbackPoolQueue)
                      );
                      shuffleCursor = 0;
                    }
                    flashHud(`播放模式：${formatRepeatModeLabel(nextMode)}`);
                  }}
                >
                  <span>{formatRepeatModeLabel(playerPrefs.repeatMode)}</span>
                </button>

                {#if sleepRemainingSec > 0 || playerPrefs.sleepTimerMinutes === -1}
                  <button
                    type="button"
                    class="t-btn"
                    aria-label="查看或修改睡眠定时"
                    onclick={() => openPlayerModal('playback')}
                  >
                    <span class="mono">{playerPrefs.sleepTimerMinutes === -1 ? '播完停' : `${Math.ceil(sleepRemainingSec / 60)}m`}</span>
                  </button>
                {/if}

                {#if !isAudioMode}
                  <button
                    type="button"
                    class="t-btn"
                    class:active={inPictureInPicture}
                    title="画中画 PiP (P)"
                    aria-label="切换画中画窗口"
                    onclick={() => void togglePictureInPicture()}
                  >
                    <span>{inPictureInPicture ? '画中画中' : 'PiP'}</span>
                  </button>
                {/if}

                <button
                  type="button"
                  class="t-btn"
                  aria-label={isFullscreen ? '退出全屏' : '进入全屏'}
                  onclick={toggleFullscreen}
                >
                  <Icon name={isFullscreen ? 'minimize' : 'maximize'} size={14} />
                </button>
              </div>
            </div>
          </div>
        {/if}
      </section>

      <!-- Collapsible Right Panel: AI Bilingual Subtitles, Vocab Book, GPU Enhance & Fonts -->
      {#if showSidePanel}
        <aside class="study-sidebar" aria-label="精听字幕、生词本与画质面板">
          <div class="side-tabs">
            <button
              type="button"
              class="side-tab"
              class:active={sidePanelTab === 'subtitles'}
              aria-label="切换到字幕与离线语音转录"
              onclick={() => (sidePanelTab = 'subtitles')}
            >
              字幕 ({cues.length})
            </button>
            <button
              type="button"
              class="side-tab"
              class:active={sidePanelTab === 'vocab'}
              aria-label="切换到精听生词本"
              onclick={() => (sidePanelTab = 'vocab')}
            >
              生词本 ({vocabCards.length})
            </button>
            <button
              type="button"
              class="side-tab"
              class:active={sidePanelTab === 'enhance'}
              aria-label="切换到画质增强与外挂字体"
              onclick={() => (sidePanelTab = 'enhance')}
            >
              画质 / 字体
            </button>
          </div>

          {#if sidePanelTab === 'subtitles'}
            <div class="side-body">
              <!-- Whisper & Synced Lyrics Live AI Box -->
              <div class="whisper-box">
                <div class="wb-head">
                  <div class="wb-title-row">
                    <strong>{isAudioMode ? '实时歌词与双语翻译' : '本地离线 AI 语音双语字幕'}</strong>
                    {#if activeWhisperModelShort}
                      <button
                        type="button"
                        class="wb-model-tag"
                        title="点击切换或管理离线语音扩展包"
                        aria-label="切换离线语音扩展包"
                        onclick={() => (hubView = 'engines')}
                      >
                        {activeWhisperModelShort}
                      </button>
                    {/if}
                  </div>
                  {#if !isPro}
                    <button type="button" class="pro-badge-btn" aria-label="升级 Pro 解锁离线 AI 双语字幕" onclick={() => onOpenProTab?.()}>
                      PRO
                    </button>
                  {/if}
                </div>
                <div class="wb-controls">
                  <select aria-label="选择语音识别语言" bind:value={whisperLanguage}>
                    <option value="auto">自动检测语言</option>
                    <option value="en">英语 (English)</option>
                    <option value="ja">日语 (日本語)</option>
                    <option value="ko">韩语 (한국어)</option>
                    <option value="zh">中文 (Chinese)</option>
                  </select>
                  <select
                    aria-label="选择字幕与歌词翻译目标语言"
                    value={playerPrefs.translationTargetLang}
                    onchange={(e) =>
                      handleChangeSubtitleTargetLang(
                        (e.currentTarget as HTMLSelectElement).value as SubtitleTargetLang
                      )}
                  >
                    {#each SUBTITLE_TARGET_LANG_OPTIONS as opt (opt.id)}
                      <option value={opt.id}>{opt.shortLabel}</option>
                    {/each}
                  </select>
                  <label class="chk-inline">
                    <input type="checkbox" bind:checked={whisperAutoTranslate} aria-label="开启实时双语翻译" />
                    <span>实时双语翻译</span>
                  </label>
                  <label class="chk-inline" title="先通过中置人声分离与降伴奏滤波提纯人声，大幅提升重伴奏歌曲识词准确率">
                    <input type="checkbox" bind:checked={whisperVocalIsolation} aria-label="开启人声提纯识词" />
                    <span>人声提纯识词</span>
                  </label>
                </div>
                <div class="wb-btns">
                  {#if whisperRunning}
                    <button
                      type="button"
                      class="btn-danger-xs wb-main-btn"
                      aria-label="停止离线语音转录"
                      onclick={handleStopWhisper}
                    >
                      <Icon name="square" size={12} />
                      <span>停止 ({whisperProgress}%)</span>
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="btn-primary-xs wb-main-btn"
                      disabled={!session}
                      aria-label="启动实时歌词提取与本地语音转录"
                      onclick={handleStartWhisper}
                    >
                      <Icon name="sparkles" size={13} />
                      <span>{isAudioMode ? '实时提取歌词' : '本地实时转录'}</span>
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn-ghost-xs"
                    disabled={cues.length === 0 || translatingSubs}
                    aria-label="将当前字幕批量译成双语"
                    onclick={handleBatchTranslateSubtitles}
                  >
                    <span>{translatingSubs ? '翻译中…' : '译成双语'}</span>
                  </button>
                </div>
                {#if whisperRunning || whisperStatusText}
                  <div class="wb-progress-wrap">
                    {#if whisperRunning}
                      <div class="wb-progress-track">
                        <div class="wb-progress-bar" style={`width: ${Math.max(4, Math.min(100, whisperProgress))}%;`}></div>
                      </div>
                    {/if}
                    {#if whisperStatusText}
                      <div class="wb-status-line">{whisperStatusText}</div>
                    {/if}
                  </div>
                {/if}
              </div>

              <!-- External / Embedded / Bitmap Subtitle Actions -->
              <div class="sub-toolbar">
                <button type="button" class="btn-ghost-xs" aria-label="加载本地字幕文件" onclick={handleLoadLocalSubtitle}>
                  + 加载字幕
                </button>
                <button type="button" class="btn-ghost-xs" aria-label="加载蓝光 PGS 或 DVD VobSub 图形字幕" onclick={() => void handleLoadBitmapSubtitle()}>
                  + 图形字幕 (.sup/.idx)
                </button>
                {#if session && session.filePathOrUri && !session.filePathOrUri.startsWith('http')}
                  <button type="button" class="btn-ghost-xs" aria-label="编辑本地音频标签封面与内嵌歌词" onclick={() => (tagModalOpen = true)}>
                    标签/封面
                  </button>
                {/if}
                {#if cues.length > 0}
                  <button
                    type="button"
                    class={editingSubtitles ? 'btn-primary-xs' : 'btn-ghost-xs'}
                    aria-pressed={editingSubtitles}
                    aria-label={editingSubtitles ? '完成字幕与译文编辑' : '开启字幕与译文编辑模式'}
                    onclick={toggleSubtitleEditing}
                  >
                    <Icon name={editingSubtitles ? 'check' : 'edit'} size={12} />
                    <span>{editingSubtitles ? '完成编辑' : '编辑字幕'}</span>
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="复制全部双语字幕文本" onclick={() => void handleCopyBilingualSubtitles()}>
                    复制
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="导出双语 SRT 字幕" onclick={() => void handleExportSubtitles('srt')}>
                    SRT
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="导出双语 ASS 字幕" onclick={() => void handleExportSubtitles('ass')}>
                    ASS
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="导出双语 LRC 同步歌词" onclick={() => void handleExportSubtitles('lrc')}>
                    LRC
                  </button>
                {/if}
              </div>

              {#if bitmapSubCues.length > 0}
                <div class="bitmap-sub-bar" role="region" aria-label="图形字幕识别工具栏">
                  <div class="bsb-info">
                    <strong>{bitmapSubFormat === 'vobsub' ? 'DVD VobSub' : '蓝光 PGS'} 图形字幕</strong>
                    <span class="mono">{bitmapSubCues.length} 条</span>
                  </div>
                  <div class="bsb-ops">
                    <button
                      type="button"
                      class="btn-primary-xs"
                      disabled={bitmapOcrRunning}
                      aria-label="使用本地离线识别将图形字幕转为双语文字字幕"
                      onclick={() => void handleOcrBitmapSubtitles()}
                    >
                      <Icon name={bitmapOcrRunning ? 'loader' : 'scan-text'} size={12} />
                      <span>{bitmapOcrRunning ? '识别转换中…' : '图形字幕转双语文字字幕'}</span>
                    </button>
                    <button
                      type="button"
                      class="mini-icon-btn"
                      aria-label="清除当前图形字幕叠加层"
                      onclick={() => {
                        bitmapSubCues = [];
                        bitmapSubPath = '';
                        bitmapSubFormat = '';
                      }}
                    >
                      <Icon name="x" size={12} />
                    </button>
                  </div>
                </div>
              {/if}

              {#if cues.length > 0 || bitmapSubCues.length > 0}
                <div class="lyrics-offset-bar" role="group" aria-label="字幕与歌词时间轴实时微调校准">
                  <span class="offset-label mono">轴校准 {formatOffsetSecLabel(subtitleOffsetMs)}</span>
                  <button type="button" class="mini-chip" aria-label="提前 0.5 秒" onclick={() => adjustSubtitleOffset(-500)}>-0.5s</button>
                  <button type="button" class="mini-chip" aria-label="提前 0.1 秒" onclick={() => adjustSubtitleOffset(-100)}>-0.1s</button>
                  <button type="button" class="mini-chip" aria-label="时间偏移归零" onclick={() => adjustSubtitleOffset('reset')}>归零</button>
                  <button type="button" class="mini-chip" aria-label="延后 0.1 秒" onclick={() => adjustSubtitleOffset(100)}>+0.1s</button>
                  <button type="button" class="mini-chip" aria-label="延后 0.5 秒" onclick={() => adjustSubtitleOffset(500)}>+0.5s</button>
                </div>
              {/if}

              {#if cues.length >= 6}
                <div class="cue-search-bar">
                  <Icon name="search" size={12} />
                  <input
                    type="search"
                    placeholder="搜索歌词、台词或译文定位…"
                    aria-label="搜索字幕或歌词内容"
                    bind:value={cueSearchQuery}
                  />
                  {#if cueSearchQuery.trim()}
                    <span class="cue-search-count mono">{filteredCues.length}/{cues.length}</span>
                    <button
                      type="button"
                      class="mini-icon-btn"
                      aria-label="清空字幕搜索词"
                      onclick={() => (cueSearchQuery = '')}
                    >
                      <Icon name="x" size={11} />
                    </button>
                  {/if}
                </div>
              {/if}

              {#if editingSubtitles && cues.length > 0}
                <div class="cue-edit-banner" role="status">
                  <div class="cue-edit-banner-copy">
                    <Icon name="edit" size={12} />
                    <span>编辑模式：修改实时同步画面与导出，按 Esc 退出</span>
                  </div>
                  {#if editHasChanges && editBackupCues}
                    <button
                      type="button"
                      class="btn-ghost-xs cue-undo-btn"
                      aria-label="撤销本次编辑全部修改"
                      onclick={undoSubtitleEdits}
                    >
                      撤销修改
                    </button>
                  {/if}
                </div>
              {/if}

              {#if session && session.embeddedSubtitles.length > 0}
                <div class="embedded-tracks">
                  <span class="mini-label">内嵌字幕轨：</span>
                  {#each session.embeddedSubtitles as sub}
                    <button
                      type="button"
                      class="mini-chip"
                      aria-label={`提取内嵌字幕 ${sub.title || sub.language}`}
                      onclick={() => void handleExtractEmbeddedSub(sub.subOrdinal, sub.codec)}
                    >
                      {sub.title || sub.language} ({sub.codec})
                    </button>
                  {/each}
                </div>
              {/if}

              <!-- Clickable Cue List -->
              <div class="cue-list" bind:this={sidebarCueListEl}>
                {#if cues.length === 0}
                  <div class="empty-cues-card">
                    <Icon name={isAudioMode ? 'music' : 'sparkles'} size={22} />
                    <p class="muted-empty">
                      {isAudioMode
                        ? '点击上方「实时提取歌词」即可秒配全曲同步双语歌词（自动适配歌曲标签与流式语音识别），或直接拖入本地 LRC/SRT 歌词。'
                        : '暂无字幕。点击上方「本地实时转录」由离线语音转录引擎实时流式生成，或直接拖入 SRT / ASS / VTT / LRC 字幕。'}
                    </p>
                  </div>
                {:else if filteredCues.length === 0}
                  <div class="empty-cues-card">
                    <Icon name="search" size={20} />
                    <p class="muted-empty">未找到包含「{cueSearchQuery.trim()}」的台词或译文</p>
                  </div>
                {:else if editingSubtitles}
                  {@const compactEditMode = filteredCues.length > 160}
                  {#each filteredCues as cue (cue.id)}
                    {@const timeLabel = formatDurationMmSs(cue.startMs / 1000)}
                    {@const isCueActive = activeCue?.id === cue.id}
                    {@const showDirectInputs = !compactEditMode || focusedEditCueId === cue.id || isCueActive}
                    {#if showDirectInputs}
                      <div class="cue-edit-row" class:active={isCueActive}>
                        <div class="cue-edit-top">
                          <button
                            type="button"
                            class="cue-time cue-time-btn mono"
                            title="点击跳转到该句位置试听"
                            aria-label={`跳转试听 ${timeLabel}`}
                            onclick={() => seekToMs(cue.startMs)}
                          >
                            {timeLabel}
                          </button>
                          <button
                            type="button"
                            class="mini-icon-btn cue-del-btn"
                            title="删除这一句"
                            aria-label={`删除 ${timeLabel} 字幕行`}
                            onclick={() => deleteCueById(cue.id)}
                          >
                            <Icon name="trash" size={12} />
                          </button>
                        </div>
                        <input
                          type="text"
                          class="cue-edit-input primary"
                          value={cue.primaryText}
                          placeholder="原文歌词 / 字幕"
                          aria-label={`编辑 ${timeLabel} 原文`}
                          onfocus={() => (focusedEditCueId = cue.id)}
                          oninput={(e) =>
                            updateCueField(cue.id, 'primaryText', (e.currentTarget as HTMLInputElement).value)}
                        />
                        <input
                          type="text"
                          class="cue-edit-input secondary"
                          value={cue.secondaryText}
                          placeholder="输入或修改双语译文…"
                          aria-label={`编辑 ${timeLabel} 译文`}
                          onfocus={() => (focusedEditCueId = cue.id)}
                          oninput={(e) =>
                            updateCueField(cue.id, 'secondaryText', (e.currentTarget as HTMLInputElement).value)}
                        />
                      </div>
                    {:else}
                      <button
                        type="button"
                        class="cue-row cue-edit-compact"
                        aria-label={`点击展开编辑 ${timeLabel} 字幕行`}
                        onclick={() => (focusedEditCueId = cue.id)}
                      >
                        <span class="cue-time mono">{timeLabel}</span>
                        <div class="cue-texts">
                          <div class="cue-p">{cue.primaryText || '（空原文）'}</div>
                          {#if cue.secondaryText}
                            <div class="cue-s">{cue.secondaryText}</div>
                          {/if}
                        </div>
                        <span class="cue-edit-hint" aria-hidden="true"><Icon name="edit" size={11} /></span>
                      </button>
                    {/if}
                  {/each}
                {:else}
                  {#each filteredCues as cue (cue.id)}
                    {@const timeLabel = formatDurationMmSs(cue.startMs / 1000)}
                    <button
                      type="button"
                      class="cue-row"
                      class:active={activeCue?.id === cue.id}
                      aria-label={`跳转到字幕 ${timeLabel}`}
                      onclick={() => seekToMs(cue.startMs)}
                    >
                      <span class="cue-time mono">{timeLabel}</span>
                      <div class="cue-texts">
                        <div class="cue-p">{cue.primaryText}</div>
                        {#if cue.secondaryText}
                          <div class="cue-s">{cue.secondaryText}</div>
                        {/if}
                      </div>
                    </button>
                  {/each}
                {/if}
              </div>
            </div>
          {:else if sidePanelTab === 'vocab'}
            <div class="side-body">
              <div class="sub-toolbar">
                <button
                  type="button"
                  class="btn-primary-xs"
                  disabled={vocabCards.length === 0}
                  aria-label="导出 Anki 复习卡片 TSV"
                  onclick={() => void handleExportVocab('anki')}
                >
                  导出 Anki (.tsv)
                </button>
                <button
                  type="button"
                  class="btn-ghost-xs"
                  disabled={vocabCards.length === 0}
                  aria-label="导出 Markdown 生词笔记"
                  onclick={() => void handleExportVocab('markdown')}
                >
                  导出 Markdown
                </button>
              </div>
              <div class="vocab-list">
                {#if vocabCards.length === 0}
                  <p class="muted-empty">播放时直接点击双语字幕里的任意生词，即可离线秒查音标释义并一键加入生词本。</p>
                {:else}
                  {#each vocabCards as card (card.id)}
                    <div class="vocab-card" class:mastered={card.mastered}>
                      <div class="vc-top">
                        <div>
                          <strong>{card.word}</strong>
                          <span class="mono vc-ph">{card.phonetic}</span>
                        </div>
                        <div class="vc-ops">
                          <button
                            type="button"
                            class="mini-icon-btn"
                            aria-label={`朗读 ${card.word}`}
                            onclick={() => speakWord(card.word)}
                          >
                            <Icon name="volume-2" size={13} />
                          </button>
                          <button
                            type="button"
                            class="mini-icon-btn"
                            aria-label="标记已掌握"
                            onclick={async () => {
                              vocabCards = await toggleVocabMastered(card.id);
                            }}
                          >
                            <Icon name="check" size={13} />
                          </button>
                          <button
                            type="button"
                            class="mini-icon-btn"
                            aria-label="删除生词"
                            onclick={async () => {
                              vocabCards = await deleteVocabCard(card.id);
                            }}
                          >
                            <Icon name="trash" size={13} />
                          </button>
                        </div>
                      </div>
                      <p class="vc-mean">{card.pos} {card.meaningZh}</p>
                      {#if card.contextSentence}
                        <p class="vc-ctx">{card.contextSentence}</p>
                      {/if}
                      {#if card.timestampMs > 0}
                        <button
                          type="button"
                          class="vc-jump mono"
                          aria-label="跳回生词原句画面"
                          onclick={() => seekToMs(card.timestampMs)}
                        >
                          <Icon name="play" size={11} />
                          <span>{card.mediaTitle || '原片'} @ {formatDurationMmSs(card.timestampMs / 1000)}</span>
                        </button>
                      {/if}
                    </div>
                  {/each}
                {/if}
              </div>
            </div>
          {:else}
            <!-- GPU Video Enhancement + External Font + Geometry Panel -->
            <div class="side-body enhance-panel">
              <div class="panel-section">
                <h4>实时画质增强</h4>
                <div class="preset-chips">
                  {#each VIDEO_ENHANCE_PRESETS as preset}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={enhance.presetId === preset.id}
                      aria-label={`应用画质预设 ${preset.label}`}
                      onclick={() => void handleSelectEnhancePreset(preset.id)}
                    >
                      {preset.label}
                    </button>
                  {/each}
                </div>

                <label class="slider-row">
                  <span>画面清晰度 ({enhance.sharpen.toFixed(2)})</span>
                  <input type="range" min="0" max="1.5" step="0.05" bind:value={enhance.sharpen} oninput={() => void enableEnhanceManualPro()} />
                </label>
                <label class="slider-row">
                  <span>轻量降噪 ({enhance.denoise.toFixed(2)})</span>
                  <input type="range" min="0" max="1.0" step="0.05" bind:value={enhance.denoise} oninput={() => void enableEnhanceManualPro()} />
                </label>
                <label class="slider-row">
                  <span>对比度 ({enhance.contrast.toFixed(2)})</span>
                  <input type="range" min="0.5" max="1.8" step="0.02" bind:value={enhance.contrast} oninput={() => void enableEnhanceManualPro()} />
                </label>
                <label class="slider-row">
                  <span>饱和度 ({enhance.saturation.toFixed(2)})</span>
                  <input type="range" min="0" max="2.0" step="0.02" bind:value={enhance.saturation} oninput={() => void enableEnhanceManualPro()} />
                </label>
                <label class="slider-row">
                  <span>暗部提亮 ({enhance.gamma.toFixed(2)})</span>
                  <input type="range" min="0.6" max="1.8" step="0.02" bind:value={enhance.gamma} oninput={() => void enableEnhanceManualPro()} />
                </label>
                <div class="hdr-mode-group">
                  <span class="mini-label">HDR 色彩还原（HDR10 / HLG → SDR）：</span>
                  <div class="preset-chips" role="radiogroup" aria-label="HDR 色彩还原色调映射模式">
                    <button
                      type="button"
                      role="radio"
                      aria-checked={effectiveHdrMode === 'off'}
                      class="mini-chip"
                      class:active={effectiveHdrMode === 'off'}
                      aria-label="关闭 HDR 色彩还原"
                      onclick={() => void handleSetHdrToSdrMode('off')}
                    >
                      关闭
                    </button>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={effectiveHdrMode === 'hdr10_aces'}
                      class="mini-chip"
                      class:active={effectiveHdrMode === 'hdr10_aces'}
                      aria-label="开启 HDR10 PQ ACES 影院色彩还原"
                      onclick={() => void handleSetHdrToSdrMode('hdr10_aces')}
                    >
                      HDR10 影院 (ACES)
                    </button>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={effectiveHdrMode === 'hlg_filmic'}
                      class="mini-chip"
                      class:active={effectiveHdrMode === 'hlg_filmic'}
                      aria-label="开启 HLG Filmic 柔光色彩还原"
                      onclick={() => void handleSetHdrToSdrMode('hlg_filmic')}
                    >
                      HLG 柔光 (Filmic)
                    </button>
                  </div>
                </div>
                <div class="chk-row">
                  <label class="chk-inline">
                    <input type="checkbox" bind:checked={enhance.splitCompare} onchange={() => void enableEnhanceManualPro()} aria-label="开启原画与增强分屏对比" />
                    <span>原画/增强分屏</span>
                  </label>
                  <label class="chk-inline">
                    <input type="checkbox" bind:checked={karaokeSweepEnabled} aria-label="开启逐字卡拉 OK 扫光高亮" />
                    <span>逐字卡拉OK高亮</span>
                  </label>
                </div>
                <div class="hdr-mode-group">
                  <span class="mini-label">人声实时处理：</span>
                  <div class="preset-chips" role="group" aria-label="视频或音频人声消音与增强切换">
                    <button type="button" class="mini-chip" class:active={vocalMode === 'normal'} aria-label="恢复原声输出" onclick={() => setVocalAudioMode('normal')}>原声</button>
                    <button type="button" class="mini-chip" class:active={vocalMode === 'karaoke_cancel'} aria-label="开启 K 歌伴奏消音" onclick={() => setVocalAudioMode('karaoke_cancel')}>K歌伴奏消音</button>
                    <button type="button" class="mini-chip" class:active={vocalMode === 'vocal_boost'} aria-label="开启人声清唱增强" onclick={() => setVocalAudioMode('vocal_boost')}>人声清唱增强</button>
                  </div>
                </div>
                {#if enhance.splitCompare}
                  <label class="slider-row">
                    <span>分屏线 ({Math.round(enhance.splitRatio * 100)}%)</span>
                    <input type="range" min="0.05" max="0.95" step="0.01" bind:value={enhance.splitRatio} oninput={() => requestSingleGlFrame()} />
                  </label>
                {/if}
              </div>

              <div class="panel-section">
                <h4>外挂字幕字体渲染</h4>
                <div class="sub-toolbar">
                  <button type="button" class="btn-primary-xs" aria-label="导入外挂 TTF OTF WOFF2 字体" onclick={handleAddExternalFont}>
                    + 载入外挂字体 (.ttf/.otf)
                  </button>
                </div>
                <select aria-label="选择字幕渲染字体" bind:value={activeFontFamily}>
                  <option value="inherit">系统默认高清无衬线</option>
                  {#each registeredFonts as f}
                    <option value={f.familyName}>{f.familyName} ({f.fileName})</option>
                  {/each}
                </select>
                <label class="slider-row">
                  <span>字号 ({subtitleFontSize}px)</span>
                  <input type="range" min="16" max="46" step="1" bind:value={subtitleFontSize} />
                </label>
                <label class="slider-row">
                  <span>字幕时间偏移 ({formatOffsetSecLabel(subtitleOffsetMs)})</span>
                  <input
                    type="range"
                    min="-5000"
                    max="5000"
                    step="100"
                    aria-label="滑动微调字幕时间偏移"
                    bind:value={subtitleOffsetMs}
                    onchange={() => {
                      const trackKey = session?.filePathOrUri || session?.title || '';
                      if (trackKey) saveTrackLyricsOffsetMs(trackKey, subtitleOffsetMs);
                    }}
                  />
                </label>
              </div>

              <div class="panel-section">
                <h4>画面与多音轨控制</h4>
                <div class="preset-chips">
                  {#each ['auto', '16:9', '4:3', '21:9', 'fill'] as m}
                    <button
                      type="button"
                      class="mini-chip"
                      class:active={aspectMode === m}
                      aria-label={`设置画幅比例 ${m}`}
                      onclick={() => (aspectMode = m as typeof aspectMode)}
                    >
                      {m === 'auto' ? '自适应' : m === 'fill' ? '铺满' : m}
                    </button>
                  {/each}
                </div>
                <div class="sub-toolbar">
                  <button type="button" class="btn-ghost-xs" aria-label="旋转画面 90 度" onclick={() => (rotationDeg = (rotationDeg + 90) % 360)}>
                    旋转 {rotationDeg}°
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="水平镜像画面" onclick={() => (mirrorX = !mirrorX)}>
                    {mirrorX ? '取消镜像' : '水平镜像'}
                  </button>
                  <button type="button" class="btn-ghost-xs" aria-label="重置画面缩放旋转" onclick={() => { zoomScale = 1; rotationDeg = 0; mirrorX = false; }}>
                    复位画面
                  </button>
                </div>
                {#if session && session.audioTracks.length > 1}
                  <div class="embedded-tracks">
                    <span class="mini-label">音轨切换：</span>
                    {#each session.audioTracks as tr}
                      <button
                        type="button"
                        class="mini-chip"
                        class:active={activeAudioTrackOrdinal === tr.audioOrdinal}
                        aria-label={`切换到音轨 ${tr.title || tr.language}`}
                        onclick={() => switchAudioTrack(tr.audioOrdinal)}
                      >
                        #{tr.audioOrdinal + 1} {tr.title || tr.language} ({tr.codec})
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        </aside>
      {/if}
    </div>

  <!-- ==================================================================== -->
  <!-- VIEW 2: CLOUD DRIVE / NAS SCRAPED POSTER WALL                        -->
  <!-- ==================================================================== -->
  {#if hubView === 'posters'}
    <div class="posters-view">
      <div class="posters-toolbar">
        <div class="filter-pills">
          {#each [
            ['all', '全部片源'],
            ['movie', '电影'],
            ['tv_episode', '剧集'],
            ['course', '网课 / 精听'],
            ['music', '无损音乐'],
            ['video', '本地视频'],
          ] as [k, lbl]}
            <button
              type="button"
              class="mini-chip"
              class:active={posterFilter === k}
              aria-label={`按${lbl}筛选海报墙`}
              onclick={() => (posterFilter = k as typeof posterFilter)}
            >
              {lbl}
            </button>
          {/each}
        </div>
        <div class="poster-search-box">
          <Icon name="search" size={14} />
          <input
            type="search"
            placeholder="搜索片名、年份、类型或文件名…"
            aria-label="搜索海报墙片源"
            bind:value={posterSearch}
          />
        </div>
      </div>

      {#if filteredPosters.length === 0}
        <div class="empty-stage compact">
          <Icon name="grid" size={34} />
          <h3>海报墙暂无片源</h3>
          <p>前往「云盘 / NAS 源」接入您的 WebDAV、SMB、Emby、Jellyfin、主流网盘或本地影音目录，一键自动刮削封面、简介与外挂字幕。</p>
          <button type="button" class="btn-primary" aria-label="前往配置云盘 NAS 媒体源" onclick={() => (hubView = 'sources')}>
            配置云盘 / NAS 媒体源
          </button>
        </div>
      {:else}
        <div class="poster-grid">
          {#each filteredPosters as item (item.id)}
            <button
              type="button"
              class="poster-card"
              aria-label={`播放 ${item.title}`}
              onclick={() => void handleOpenPoster(item)}
            >
              <div class="poster-art">
                {#if item.posterUrl}
                  <img src={item.posterUrl} alt={item.title} loading="lazy" decoding="async" />
                {:else}
                  <div class="poster-fallback" class:music={item.mediaType === 'music'} class:course={item.mediaType === 'course'}>
                    <Icon name={item.mediaType === 'music' ? 'music' : 'film'} size={28} />
                    <span>{item.title}</span>
                  </div>
                {/if}
                <div class="poster-badges">
                  {#if item.resolution}<span class="pb">{item.resolution}</span>{/if}
                  {#if item.hdrTag}<span class="pb gold">{item.hdrTag}</span>{/if}
                  {#if item.sidecarSubtitles.length > 0}<span class="pb sub">字幕×{item.sidecarSubtitles.length}</span>{/if}
                </div>
                {#if item.rating}
                  <span class="poster-rating mono"><Icon name="star" size={11} /><span>{item.rating.toFixed(1)}</span></span>
                {/if}
                {#if item.resumePositionMs > 0 && item.durationMs > 0}
                  <div class="poster-progress">
                    <div style={`width: ${Math.min(100, (item.resumePositionMs / item.durationMs) * 100)}%;`}></div>
                  </div>
                {/if}
              </div>
              <div class="poster-meta">
                <div class="poster-title" title={item.title}>{item.title}</div>
                <div class="poster-sub mono">
                  {#if item.season !== null && item.episode !== null}
                    S{String(item.season).padStart(2, '0')}E{String(item.episode).padStart(2, '0')} ·
                  {:else if item.year}
                    {item.year} ·
                  {/if}
                  {item.extension.toUpperCase()}
                  {#if item.sizeBytes > 0} · {formatFileSize(item.sizeBytes)}{/if}
                </div>
              </div>
            </button>
          {/each}
        </div>
      {/if}
    </div>

  <!-- ==================================================================== -->
  <!-- VIEW 3: CLOUD DRIVE / NAS MEDIA SOURCES (WebDAV/SMB/Emby/Jellyfin)   -->
  <!-- ==================================================================== -->
  {:else if hubView === 'sources'}
    <div class="sources-view">
      <div class="sources-left">
        <h3>一键选择协议 / 网盘 / NAS 预设</h3>
        <div class="preset-grid">
          {#each sourcePresets as preset}
            <button
              type="button"
              class="preset-card"
              class:active={editingSource.presetId === preset.id}
              aria-label={`选择 ${preset.name} 预设`}
              onclick={() => selectSourcePreset(preset)}
            >
              <div class="pc-cat">{preset.category}</div>
              <strong>{preset.name}</strong>
              <p>{preset.hint}</p>
            </button>
          {/each}
        </div>

        <div class="source-form">
          <h4>{editingSource.id ? '编辑媒体源' : '新增云盘 / NAS / 媒体库'}</h4>
          <div class="form-grid">
            <label>
              <span>片库名称</span>
              <input type="text" placeholder="例如：客厅群晖电影库 / 英文网课盘" bind:value={editingSource.name} />
            </label>
            <label>
              <span>协议类型</span>
              <select bind:value={editingSource.kind}>
                <option value="local_folder">本地影音目录</option>
                <option value="web_dav">WebDAV (群晖/飞牛/坚果云/Nextcloud)</option>
                <option value="smb">SMB 局域网共享</option>
                <option value="emby">Emby 媒体服务器</option>
                <option value="jellyfin">Jellyfin 媒体服务器</option>
                <option value="cloud_alist">主流网盘聚合 (夸克/阿里/百度/115 · OpenList)</option>
                <option value="aliyun_drive">阿里云盘</option>
                <option value="baidu_netdisk">百度网盘</option>
                <option value="quark_drive">夸克网盘 (WebDAV / 本地挂载)</option>
                <option value="one_drive">OneDrive 网盘</option>
              </select>
            </label>
            <label class="full-span">
              <span>服务器地址 / SMB UNC / 本地路径</span>
              <div class="input-with-btn">
                <input
                  type="text"
                  placeholder={sourcePresets.find((p) => p.id === editingSource.presetId)?.endpointPlaceholder || 'http://192.168.1.100:5005'}
                  bind:value={editingSource.endpoint}
                />
                {#if editingSource.kind === 'local_folder' || editingSource.kind === 'aliyun_drive' || editingSource.kind === 'baidu_netdisk' || editingSource.kind === 'quark_drive' || editingSource.kind === 'one_drive'}
                  <button type="button" class="btn-ghost-sm" aria-label="选择本地目录" onclick={handlePickLocalFolderForSource}>
                    选目录
                  </button>
                {/if}
              </div>
            </label>
            {#if editingSource.kind !== 'local_folder'}
              <label>
                <span>起始路径（可选）</span>
                <input type="text" placeholder="/Movies" bind:value={editingSource.rootPath} />
              </label>
              <label>
                <span>用户名（Emby/Jellyfin 可留空）</span>
                <input type="text" placeholder="admin" bind:value={editingSource.username} />
              </label>
              <label class="full-span">
                <span>密码 / API Key / 应用专用密码（加密存入系统钥匙串）</span>
                <input type="password" placeholder={editingSource.hasSecret ? '已保存（留空保持不变）' : '请输入密码或 API Key'} bind:value={editingSecret} />
              </label>
            {/if}
            <label class="full-span">
              <span>TMDB API Key（可选，填写后自动在线刮削中文电影/剧集海报与豆瓣/TMDB 评分）</span>
              <input type="password" placeholder="可选：粘贴您的 TMDB v3 API Key" bind:value={tmdbApiKey} />
            </label>
          </div>

          {#if sourceTestMessage}
            <div class="test-msg">{sourceTestMessage}</div>
          {/if}

          <div class="form-actions">
            <button type="button" class="btn-ghost-sm" aria-label="测试媒体源连通性" onclick={handleTestSource}>
              测试连接
            </button>
            <button
              type="button"
              class="btn-primary-sm"
              disabled={savingSource}
              aria-label="保存媒体源配置"
              onclick={handleSaveSource}
            >
              {savingSource ? '保存中…' : '保存媒体源'}
            </button>
          </div>
        </div>
      </div>

      <div class="sources-right">
        <h3>已接入的媒体源 ({mediaSources.length})</h3>
        {#if mediaSources.length === 0}
          <p class="muted-empty">尚未添加任何云盘、NAS 或本地片库。在左侧选择预设并保存，即可一键刮削海报墙。</p>
        {:else}
          <div class="saved-source-list">
            {#each mediaSources as src (src.id)}
              <div class="saved-source-card">
                <div class="ssc-head">
                  <div>
                    <strong>{src.name}</strong>
                    <span class="media-badge">{src.kind}</span>
                  </div>
                  <span class="mono ssc-cnt">{src.itemCount} 项</span>
                </div>
                <div class="ssc-ep mono">{src.endpoint}{src.rootPath ? ` ${src.rootPath}` : ''}</div>
                <div class="ssc-btns">
                  <button
                    type="button"
                    class="btn-primary-xs"
                    disabled={busySourceId === src.id}
                    aria-label={`刮削 ${src.name} 到海报墙`}
                    onclick={() => void handleScrapeSource(src.id)}
                  >
                    <Icon name="refresh" size={12} />
                    <span>{busySourceId === src.id ? '刮削中…' : '扫描刮削海报墙'}</span>
                  </button>
                  <button
                    type="button"
                    class="btn-ghost-xs"
                    aria-label={`浏览 ${src.name} 目录`}
                    onclick={() => void handleBrowseSource(src.id, src.rootPath || '/')}
                  >
                    浏览文件
                  </button>
                  <button
                    type="button"
                    class="btn-ghost-xs"
                    aria-label={`删除媒体源 ${src.name}`}
                    onclick={async () => {
                      mediaSources = await deleteMediaSource(src.id);
                      posterItems = await listPosterWallItems();
                    }}
                  >
                    删除
                  </button>
                </div>
              </div>
            {/each}
          </div>
        {/if}

        {#if browsingSourceId}
          <div class="browser-box">
            <div class="bb-head">
              <strong>远程目录浏览：{browsingPath}</strong>
              <button type="button" class="mini-icon-btn" aria-label="关闭目录浏览" onclick={() => (browsingSourceId = '')}>
                <Icon name="x" size={13} />
              </button>
            </div>
            <div class="bb-list">
              {#each browseEntries as ent}
                <button
                  type="button"
                  class="bb-row"
                  aria-label={`打开 ${ent.name}`}
                  onclick={() => {
                    if (ent.isDir) {
                      void handleBrowseSource(browsingSourceId, ent.path);
                    } else if (ent.assetKind === 'video' || ent.assetKind === 'audio') {
                      const src = mediaSources.find((s) => s.id === browsingSourceId);
                      const matchedPoster = posterItems.find(
                        (p) =>
                          p.id === ent.path ||
                          (p.sourceId === browsingSourceId &&
                            (p.filePathOrUri === ent.path || p.filePathOrUri.endsWith(ent.path) || p.fileName === ent.name))
                      );
                      if (matchedPoster) {
                        void handleOpenPoster(matchedPoster);
                      } else if (src && (src.kind === 'local_folder' || src.kind === 'smb')) {
                        void openMediaFileInPlayer(ent.path, false)
                          .then((s) => applyLoadedSession(s))
                          .catch((e) => notify(errMsg(e)));
                      } else {
                        notify('请先点击「扫描刮削海报墙」同步该云盘/NAS 片源后直接点播');
                      }
                    }
                  }}
                >
                  <Icon name={ent.isDir ? 'folder' : ent.assetKind === 'audio' ? 'music' : 'film'} size={14} />
                  <span class="bb-name">{ent.name}</span>
                  {#if !ent.isDir && ent.sizeBytes > 0}
                    <span class="mono bb-size">{formatFileSize(ent.sizeBytes)}</span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    </div>

  <!-- ==================================================================== -->
  <!-- VIEW 4: CONSUMER-FRIENDLY PLUGIN & PACKAGE STORE                     -->
  <!-- ==================================================================== -->
  {:else if hubView === 'engines'}
    <div class="engines-view">
      <!-- Clean Overview Banner -->
      <section class="ext-hero" aria-label="扩展插件概览">
        <div class="ext-hero-copy">
          <h2>扩展插件中心</h2>
          <p>按需选择扩展包体积并一键安装，所有能力均在本机离线运行，随时可删除释放空间。</p>
        </div>
        <div class="ext-hero-stats">
          <div class="ext-stat">
            <span class="ext-stat-label">已安装</span>
            <strong class="ext-stat-val mono">{installedPluginCount} 项</strong>
          </div>
          <div class="ext-stat-divider" aria-hidden="true"></div>
          <div class="ext-stat">
            <span class="ext-stat-label">已占空间</span>
            <strong class="ext-stat-val mono">{installedPluginStorageLabel}</strong>
          </div>
        </div>
      </section>

      <!-- Card 1: All-Format Media Extension Package -->
      <section class="engine-card ext-card">
        <div class="ext-card-top">
          <div class="ext-card-lead">
            <div class="ext-icon-badge media-tone" aria-hidden="true">
              <Icon name="film" size={20} />
            </div>
            <div class="ext-card-titles">
              <div class="ext-title-line">
                <h3>全格式影音扩展包</h3>
                <span class="pkg-size-pill mono">{mediaPackSizeLabel}</span>
                <span
                  class="engine-pill"
                  class:ready={ffmpegStatus.installed && ffmpegStatus.meetsMinVersion !== false}
                  class:warn={ffmpegStatus.installed && ffmpegStatus.meetsMinVersion === false}
                >
                  {#if ffmpegStatus.installed && ffmpegStatus.meetsMinVersion === false}
                    建议更新
                  {:else if ffmpegStatus.installed}
                    已安装
                  {:else}
                    未安装
                  {/if}
                </span>
              </div>
              <p>安装后即可畅播更多高清视频与无损音乐格式，并解锁多音轨切换、进度条缩略图预览与更多导出格式。</p>
            </div>
          </div>

          <div class="ext-card-cta">
            {#if downloadingFfmpeg}
              <button
                type="button"
                class="btn-ghost-sm"
                aria-label="取消正在进行的扩展包下载"
                onclick={handleCancelFfmpegDownload}
              >
                取消下载
              </button>
            {:else if ffmpegStatus.installed && ffmpegStatus.meetsMinVersion !== false}
              <span class="ext-ready-chip">
                <Icon name="check" size={14} />
                <span>已就绪</span>
              </span>
            {:else if ffmpegGuide.autoDownloadSupported}
              <button
                type="button"
                class="btn-primary-sm ext-install-btn"
                disabled={downloadingFfmpeg || detectingFfmpeg}
                aria-label="一键下载并安装全格式影音扩展包"
                onclick={handleDownloadOfficialFfmpeg}
              >
                <Icon name="download" size={14} />
                <span>
                  {ffmpegStatus.installed
                    ? `一键更新 · ${mediaPackSizeLabel}`
                    : `一键安装 · ${mediaPackSizeLabel}`}
                </span>
              </button>
            {:else}
              <button
                type="button"
                class="btn-primary-sm ext-install-btn"
                disabled={detectingFfmpeg}
                aria-label="自动检测并启用本机影音扩展组件"
                onclick={handleDetectFfmpeg}
              >
                <span>{detectingFfmpeg ? '检测中…' : '自动检测启用'}</span>
              </button>
            {/if}
          </div>
        </div>

        <div class="ext-feature-chips" aria-label="扩展包解锁功能">
          <span class="ext-chip">更多视频格式</span>
          <span class="ext-chip">无损音乐播放</span>
          <span class="ext-chip">进度条悬停预览</span>
          <span class="ext-chip">多音轨切换</span>
        </div>

        {#if downloadingFfmpeg && ffmpegDownloadProgress}
          <div class="ext-progress-box" role="status" aria-live="polite">
            <div class="ext-progress-meta">
              <span>{ffmpegDownloadProgress.message || '正在下载全格式影音扩展包…'}</span>
              <strong class="mono">{Math.round(ffmpegDownloadProgress.percent)}%</strong>
            </div>
            <div class="ext-progress-track">
              <div
                class="ext-progress-fill"
                style={`width: ${Math.max(3, Math.min(100, ffmpegDownloadProgress.percent))}%;`}
              ></div>
            </div>
          </div>
        {/if}

        {#if ffmpegDetectMessage}
          <div class="ffmpeg-feedback" role="status">
            <span>{ffmpegDetectMessage}</span>
            <button
              type="button"
              class="mini-icon-btn"
              aria-label="关闭提示"
              onclick={() => (ffmpegDetectMessage = '')}
            >
              <Icon name="x" size={13} />
            </button>
          </div>
        {/if}
      </section>

      <!-- Card 2: Offline Voice & Bilingual Subtitle Packages -->
      <section class="engine-card ext-card">
        <div class="ext-card-top">
          <div class="ext-card-lead">
            <div class="ext-icon-badge voice-tone" aria-hidden="true">
              <Icon name="sparkles" size={20} />
            </div>
            <div class="ext-card-titles">
              <div class="ext-title-line">
                <h3>离线语音与双语字幕包</h3>
                <span
                  class="engine-pill"
                  class:ready={whisperStatus.binaryInstalled && installedVoiceModels.length > 0}
                >
                  {#if configuringWhisperEngine || downloadingModelId}
                    安装配置中…
                  {:else if whisperStatus.binaryInstalled && installedVoiceModels.length > 0}
                    已就绪 · 当前：{activeWhisperModelShort}
                  {:else if installedVoiceModels.length > 0}
                    正在自动启用
                  {:else}
                    按体积任选下载
                  {/if}
                </span>
              </div>
              <p>全部识别均在本机离线完成，声音绝不上传云端。按磁盘空间与识别要求任选一个体积下载，安装完成后自动生效。</p>
            </div>
          </div>

          {#if !whisperStatus.binaryInstalled && installedVoiceModels.length > 0 && !configuringWhisperEngine && !downloadingModelId}
            <div class="ext-card-cta">
              <button
                type="button"
                class="btn-primary-sm"
                aria-label="自动完成离线语音扩展配置"
                onclick={() => void handleAutoConfigureWhisperEngine(false)}
              >
                <Icon name="download" size={14} />
                <span>一键完成配置</span>
              </button>
            </div>
          {/if}
        </div>

        {#if downloadProgress && (downloadingModelId || configuringWhisperEngine)}
          <div class="ext-progress-box" role="status" aria-live="polite">
            <div class="ext-progress-meta">
              <span>
                {#if downloadProgress.modelId === '__engine__' || downloadProgress.status === 'downloading_engine' || downloadProgress.status === 'installing_engine'}
                  {downloadProgress.status === 'installing_engine'
                    ? '正在完成最后一步自动配置…'
                    : `正在自动准备基础组件（${formatFileSize(downloadProgress.downloadedBytes)} / ${formatFileSize(downloadProgress.totalBytes)}）`}
                {:else}
                  正在下载「{downloadingVoiceLabel}」（{formatFileSize(downloadProgress.downloadedBytes)} / {formatFileSize(downloadProgress.totalBytes)}）
                {/if}
              </span>
              <strong class="mono">{downloadProgress.percent}%</strong>
            </div>
            <div class="ext-progress-track">
              <div
                class="ext-progress-fill"
                style={`width: ${Math.max(3, Math.min(100, downloadProgress.percent))}%;`}
              ></div>
            </div>
          </div>
        {/if}

        <div class="pkg-list" role="list" aria-label="可下载的离线语音扩展包列表">
          {#each whisperStatus.models as m (m.id)}
            {@const meta = getVoicePackDisplay(m.id, m.sizeMb, m.actualSizeBytes)}
            {@const isActive = whisperStatus.activeModelId === m.id && m.installed}
            {@const isThisDownloading = downloadingModelId === m.id}
            <div class="pkg-card" class:active={isActive} class:installed={m.installed} role="listitem">
              <div class="pkg-main">
                <div class="pkg-head-row">
                  <strong class="pkg-name">{meta.title}</strong>
                  {#if meta.recommended}
                    <span class="pkg-rec-badge">推荐</span>
                  {/if}
                  <span class="pkg-size-pill mono">{meta.sizeLabel}</span>
                </div>
                <p class="pkg-desc">{meta.fallbackDesc}</p>
                <div class="pkg-metrics">
                  <span class="pkg-metric">速度：<strong>{meta.speedLabel}</strong></span>
                  <span class="pkg-metric-dot" aria-hidden="true">·</span>
                  <span class="pkg-metric">准确度：<strong>{meta.accuracyLabel}</strong></span>
                </div>
              </div>

              <div class="pkg-ops">
                {#if m.installed}
                  {#if isActive}
                    <span class="active-tag">
                      <Icon name="check" size={13} />
                      <span>当前使用</span>
                    </span>
                  {:else}
                    <button
                      type="button"
                      class="btn-ghost-sm"
                      disabled={Boolean(busyModelId)}
                      aria-label={`切换到 ${meta.title}`}
                      onclick={() => void handleSetActiveWhisperModel(m.id)}
                    >
                      切换使用
                    </button>
                  {/if}

                  {#if confirmDeleteModelId === m.id}
                    <button
                      type="button"
                      class="btn-danger-xs"
                      disabled={Boolean(busyModelId)}
                      aria-label={`确认删除 ${meta.title}`}
                      onclick={() => void handleDeleteWhisperModel(m.id)}
                    >
                      确认删除
                    </button>
                    <button
                      type="button"
                      class="btn-ghost-xs"
                      aria-label="取消删除"
                      onclick={() => (confirmDeleteModelId = null)}
                    >
                      取消
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="pkg-del-btn"
                      disabled={Boolean(busyModelId)}
                      title={`删除 ${meta.title} 并释放 ${meta.sizeLabel}`}
                      aria-label={`删除 ${meta.title}`}
                      onclick={() => (confirmDeleteModelId = m.id)}
                    >
                      <Icon name="trash" size={13} />
                      <span>删除</span>
                    </button>
                  {/if}
                {:else}
                  <button
                    type="button"
                    class={meta.recommended ? 'btn-primary-sm pkg-dl-btn' : 'btn-soft-sm pkg-dl-btn'}
                    disabled={Boolean(downloadingModelId) || configuringWhisperEngine}
                    aria-label={`下载并安装 ${meta.title}（${meta.sizeLabel}）`}
                    onclick={() => void handleDownloadWhisperModel(m.id)}
                  >
                    <Icon name={isThisDownloading ? 'loader' : 'download'} size={13} />
                    <span>
                      {isThisDownloading
                        ? `下载中 ${downloadProgress?.percent ?? 0}%`
                        : `下载 · ${meta.sizeLabel}`}
                    </span>
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </section>

      <!-- Subtle Collapsed Advanced Options -->
      <details class="ext-advanced">
        <summary>
          <Icon name="sliders" size={13} />
          <span>下载线路与本机组件选项</span>
        </summary>
        <div class="ext-adv-body">
          <label class="chk-inline">
            <input type="checkbox" bind:checked={whisperUseMirror} />
            <span>优先使用国内高速线路下载语音包（推荐）</span>
          </label>
          <div class="ext-adv-btns">
            <button
              type="button"
              class="btn-ghost-xs"
              disabled={detectingFfmpeg || downloadingFfmpeg}
              aria-label="重新检测本机已有影音扩展组件"
              onclick={handleDetectFfmpeg}
            >
              {detectingFfmpeg ? '检测中…' : '重新检测本机影音组件'}
            </button>
            <button
              type="button"
              class="btn-ghost-xs"
              disabled={downloadingFfmpeg}
              aria-label="手动导入本地影音扩展组件"
              onclick={handlePickFfmpegBinary}
            >
              导入本地影音组件
            </button>
            <button
              type="button"
              class="btn-ghost-xs"
              disabled={configuringWhisperEngine}
              aria-label="手动导入本地语音扩展组件"
              onclick={handlePickWhisperBinary}
            >
              导入本地语音组件
            </button>
          </div>
        </div>
      </details>
    </div>
  {/if}

  {#if bgPickerOpen}
    <div
      bind:this={bgPickerPopoverEl}
      class="bg-picker-popover"
      role="dialog"
      aria-label="影音外观与背景皮肤切换"
      style={`left: ${bgPickerPos.left}px; top: ${bgPickerPos.top}px; max-height: ${bgPickerPos.maxHeight}px;`}
    >
      <div class="bgp-section">
        <div class="bgp-sec-head">
          <strong>整体外观模式</strong>
          <span>主窗口与独立影院窗同步</span>
        </div>
        <div class="bgp-mode-seg" role="radiogroup" aria-label="切换全局明暗模式">
          {#each [
            ['system', '跟随系统'],
            ['light', '晴空浅色'],
            ['dark', '静谧深色'],
          ] as [modeId, modeLabel]}
            <button
              type="button"
              role="radio"
              aria-checked={appThemeMode === modeId}
              class="bgp-mode-btn"
              class:active={appThemeMode === modeId}
              aria-label={`切换界面外观为 ${modeLabel}`}
              onclick={() => void handleSwitchAppTheme(modeId as ThemePreference)}
            >
              {modeLabel}
            </button>
          {/each}
        </div>
      </div>

      <div class="bgp-section">
        <div class="bgp-sec-head">
          <strong>影音背景皮肤</strong>
          <span>{activeBgThemeDef.label}</span>
        </div>
        <div class="bgp-skin-grid" role="radiogroup" aria-label="选择影音背景皮肤">
          {#each MEDIA_BG_THEMES as skin (skin.id)}
            {@const selected = playerPrefs.uiBgTheme === skin.id}
            <button
              type="button"
              role="radio"
              aria-checked={selected}
              class="bgp-skin-card"
              class:active={selected}
              aria-label={`切换影音背景皮肤为 ${skin.label}`}
              onclick={() => selectBgTheme(skin.id)}
            >
              <div class="bgp-skin-preview" style={`background: ${skin.swatch};`}>
                <span class="bgp-mini-bar" aria-hidden="true"></span>
                {#if selected}
                  <span class="bgp-check" aria-hidden="true"><Icon name="check" size={11} /></span>
                {/if}
              </div>
              <div class="bgp-skin-info">
                <strong>{skin.label}</strong>
                <span>{skin.tagline}</span>
              </div>
            </button>
          {/each}
        </div>
      </div>

      <div class="bgp-section">
        <div class="bgp-sec-head">
          <strong>自定义图片背景</strong>
          <span>
            {customBgInfo.installed
              ? `${customBgInfo.fileName}${customBgInfo.sizeBytes > 0 ? ` · ${formatFileSize(customBgInfo.sizeBytes)}` : ''}`
              : '本地图片壁纸'}
          </span>
        </div>

        {#if customBgInfo.installed && customBgInfo.imageUrl}
          <div class="bgp-custom-card" class:active={playerPrefs.uiBgTheme === 'custom_image'}>
            <button
              type="button"
              class="bgp-custom-preview-btn"
              aria-label="应用自定义图片背景"
              onclick={() => selectBgTheme('custom_image')}
            >
              <img class="bgp-custom-preview-img" src={customBgInfo.imageUrl} alt="" decoding="async" />
              {#if playerPrefs.uiBgTheme === 'custom_image'}
                <span class="bgp-check" aria-hidden="true"><Icon name="check" size={11} /></span>
              {/if}
              <span class="bgp-custom-preview-label">
                {playerPrefs.uiBgTheme === 'custom_image' ? '当前使用中' : '点击应用此图片'}
              </span>
            </button>
            <div class="bgp-custom-actions">
              <button
                type="button"
                class="btn-ghost-xs"
                disabled={pickingCustomBg}
                aria-label="更换自定义背景图片"
                onclick={() => void handlePickCustomBackground()}
              >
                <Icon name="image" size={12} />
                <span>{pickingCustomBg ? '选择中…' : '更换图片'}</span>
              </button>
              <button
                type="button"
                class="btn-ghost-xs"
                aria-label="清除自定义背景图片"
                onclick={() => void handleClearCustomBackground()}
              >
                <Icon name="trash" size={12} />
                <span>清除</span>
              </button>
            </div>
          </div>

          {#if playerPrefs.uiBgTheme === 'custom_image'}
            <div class="bgp-preset-strip" role="group" aria-label="自定义背景氛围一键预设">
              {#each CUSTOM_BG_ATMOSPHERE_PRESETS as preset (preset.id)}
                <button
                  type="button"
                  class="bgp-preset-pill"
                  class:active={playerPrefs.customBgBlurPx === preset.blurPx && playerPrefs.customBgDimPct === preset.dimPct}
                  aria-label={`应用${preset.label}背景氛围`}
                  onclick={() =>
                    updatePlayerPrefs(
                      {
                        ...playerPrefs,
                        customBgBlurPx: preset.blurPx,
                        customBgDimPct: preset.dimPct,
                      },
                      true
                    )}
                >
                  {preset.label}
                </button>
              {/each}
            </div>
            <div class="bgp-custom-sliders">
              <label class="bgp-slider-row">
                <span>背景模糊</span>
                <input
                  type="range"
                  min="0"
                  max="28"
                  step="1"
                  aria-label="调节自定义背景模糊度"
                  value={playerPrefs.customBgBlurPx}
                  oninput={(e) =>
                    updatePlayerPrefs(
                      {
                        ...playerPrefs,
                        customBgBlurPx: Number((e.currentTarget as HTMLInputElement).value),
                      },
                      true
                    )}
                />
                <span class="mono">{playerPrefs.customBgBlurPx}px</span>
              </label>
              <label class="bgp-slider-row">
                <span>遮罩暗度</span>
                <input
                  type="range"
                  min="10"
                  max="85"
                  step="1"
                  aria-label="调节自定义背景遮罩暗度"
                  value={playerPrefs.customBgDimPct}
                  oninput={(e) =>
                    updatePlayerPrefs(
                      {
                        ...playerPrefs,
                        customBgDimPct: Number((e.currentTarget as HTMLInputElement).value),
                      },
                      true
                    )}
                />
                <span class="mono">{playerPrefs.customBgDimPct}%</span>
              </label>
            </div>
          {/if}
        {:else}
          <button
            type="button"
            class="bgp-upload-btn"
            disabled={pickingCustomBg}
            aria-label="从本地选择自定义背景图片"
            onclick={() => void handlePickCustomBackground()}
          >
            <Icon name="image" size={15} />
            <span>{pickingCustomBg ? '正在选择图片…' : '选择本地图片作为背景'}</span>
            <small>支持 PNG / JPG / WebP / GIF（≤16 MB）</small>
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <MediaPlayerSettingsModal
    open={settingsModalOpen}
    initialTab={settingsModalTab}
    prefs={playerPrefs}
    {customBgInfo}
    onPickCustomBg={() => void handlePickCustomBackground()}
    onClearCustomBg={() => void handleClearCustomBackground()}
    onUpdate={updatePlayerPrefs}
    onClose={() => (settingsModalOpen = false)}
  />

  <AudioTagAndLyricsModal
    open={tagModalOpen}
    filePath={session?.filePathOrUri ?? ''}
    initialTitle={session?.titleTag || session?.title || ''}
    initialArtist={session?.artistTag || ''}
    initialAlbum={session?.albumTag || ''}
    currentLyricsLrc={currentCalibratedLrcText}
    onSaved={handleAudioMetadataSaved}
    onClose={() => (tagModalOpen = false)}
  />
</div>

<style>
  .media-hub {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg-canvas);
    color: var(--text-primary);
    gap: 10px;
    transition: background 0.28s ease, color 0.2s ease;
  }

  .media-hub.has-custom-bg-img {
    overflow: hidden;
    background: #080c16;
    --bg-canvas: transparent;
    --bg-card: rgba(15, 20, 34, 0.68);
    --bg-card-hover: rgba(25, 33, 56, 0.78);
    --bg-surface-subtle: rgba(18, 25, 42, 0.58);
    --bg-input: rgba(12, 17, 30, 0.76);
    --text-primary: #f8fafc;
    --text-secondary: #e2e8f0;
    --text-muted: #cbd5e1;
    --border-subtle: rgba(255, 255, 255, 0.16);
    --border-strong: rgba(255, 255, 255, 0.28);
    --brand-soft: rgba(59, 130, 246, 0.28);
    --brand-ring: rgba(147, 197, 253, 0.48);
    --brand-text: #bfdbfe;
  }

  .hub-custom-bg-layer {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
    contain: strict;
  }

  .hub-custom-bg-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    will-change: transform;
  }

  .hub-custom-bg-scrim {
    position: absolute;
    inset: 0;
  }

  .hub-custom-bg-vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(ellipse at center, transparent 36%, rgba(4, 8, 18, 0.34) 100%);
  }

  .media-hub.has-custom-bg-img .audio-meta h3,
  .media-hub.has-custom-bg-img .audio-subline,
  .media-hub.has-custom-bg-img .lyric-p {
    text-shadow: 0 1px 10px rgba(0, 0, 0, 0.48);
  }

  .hub-drop-overlay {
    position: absolute;
    inset: 0;
    z-index: 1500;
    background: rgba(10, 15, 28, 0.68);
    backdrop-filter: blur(8px);
    display: grid;
    place-items: center;
    padding: 24px;
    pointer-events: none;
  }

  .hub-drop-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 26px 34px;
    border-radius: 18px;
    border: 2px dashed var(--brand-primary);
    background: rgba(15, 23, 42, 0.9);
    color: #f8fafc;
    text-align: center;
    box-shadow: var(--shadow-lg);
  }

  .hub-drop-card strong {
    font-size: 16px;
    font-weight: 700;
  }

  .hub-drop-card span {
    font-size: 12px;
    color: #cbd5e1;
  }

  .media-hub.has-custom-bg-img > :not(.hub-custom-bg-layer):not(.bg-picker-popover) {
    position: relative;
    z-index: 1;
  }

  .media-hub.has-custom-bg-img > .bg-picker-popover {
    background: rgba(13, 18, 32, 0.94);
  }

  /* Limit expensive backdrop-filter passes to top-level structural panes to keep 60fps smooth */
  .media-hub.has-custom-bg-img .hub-header,
  .media-hub.has-custom-bg-img .study-sidebar {
    backdrop-filter: blur(14px);
  }

  .media-hub.has-custom-bg-img .engine-card,
  .media-hub.has-custom-bg-img .ext-hero,
  .media-hub.has-custom-bg-img .source-form,
  .media-hub.has-custom-bg-img .saved-source-card,
  .media-hub.has-custom-bg-img .browser-box,
  .media-hub.has-custom-bg-img .ext-advanced {
    background: rgba(14, 19, 34, 0.78);
  }

  .media-hub.has-custom-bg-img .stage-area:not(.stage-video-active) {
    background: rgba(8, 12, 22, 0.28);
    border-color: rgba(255, 255, 255, 0.16);
  }

  .media-hub.has-custom-bg-img .stage-topbar,
  .media-hub.has-custom-bg-img .transport-bar {
    background: rgba(8, 12, 22, 0.62);
    backdrop-filter: none;
  }

  .media-hub.standalone {
    height: 100vh;
    padding: 12px 14px;
    box-sizing: border-box;
  }

  .media-hub:not(.standalone):not([data-bg-skin='follow_app']) {
    padding: 12px;
    border-radius: 16px;
    border: 1px solid var(--border-subtle);
    box-sizing: border-box;
  }

  /* ====================================================================== */
  /* Commercial AV UI Background Skins (synced Main <-> Popout Cinema)      */
  /* ====================================================================== */
  .media-hub[data-bg-skin='studio_frost'] {
    --bg-canvas: linear-gradient(155deg, #f8faff 0%, #eef2ff 52%, #f4f7ff 100%);
    --bg-card: rgba(255, 255, 255, 0.86);
    --bg-card-hover: rgba(241, 245, 255, 0.94);
    --bg-surface-subtle: rgba(238, 242, 255, 0.78);
    --bg-input: rgba(255, 255, 255, 0.92);
    --text-primary: #0f172a;
    --text-secondary: #334155;
    --text-muted: #64748b;
    --border-subtle: rgba(148, 163, 184, 0.28);
    --border-strong: rgba(100, 116, 139, 0.42);
    --brand-primary: #2563eb;
    --brand-hover: #1d4ed8;
    --brand-text: #1d4ed8;
    --brand-soft: rgba(37, 99, 235, 0.11);
    --brand-ring: rgba(37, 99, 235, 0.28);
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='cinema_obsidian'] {
    --bg-canvas: linear-gradient(160deg, #0b0c10 0%, #07080c 55%, #050608 100%);
    --bg-card: rgba(20, 22, 30, 0.88);
    --bg-card-hover: rgba(30, 34, 46, 0.94);
    --bg-surface-subtle: rgba(26, 29, 39, 0.85);
    --bg-input: rgba(14, 16, 22, 0.92);
    --text-primary: #f1f5f9;
    --text-secondary: #cbd5e1;
    --text-muted: #94a3b8;
    --border-subtle: rgba(148, 163, 184, 0.16);
    --border-strong: rgba(148, 163, 184, 0.28);
    --brand-soft: rgba(59, 130, 246, 0.18);
    --brand-ring: rgba(96, 165, 250, 0.36);
    --brand-text: #93c5fd;
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='album_ambient'] {
    --bg-canvas: radial-gradient(circle at 18% 12%, rgba(79, 70, 229, 0.34), transparent 46%),
      radial-gradient(circle at 84% 82%, rgba(219, 39, 119, 0.24), transparent 48%),
      linear-gradient(160deg, #0d1022 0%, #090b16 65%, #0c0918 100%);
    --bg-card: rgba(20, 22, 42, 0.78);
    --bg-card-hover: rgba(33, 37, 68, 0.88);
    --bg-surface-subtle: rgba(27, 31, 56, 0.72);
    --bg-input: rgba(13, 16, 32, 0.84);
    --text-primary: #f8fafc;
    --text-secondary: #cbd5e1;
    --text-muted: #94a3b8;
    --border-subtle: rgba(165, 180, 252, 0.18);
    --border-strong: rgba(165, 180, 252, 0.32);
    --brand-soft: rgba(129, 140, 248, 0.22);
    --brand-ring: rgba(165, 180, 252, 0.42);
    --brand-text: #c7d2fe;
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='aurora_midnight'] {
    --bg-canvas: radial-gradient(circle at 22% 8%, rgba(14, 116, 144, 0.34), transparent 48%),
      radial-gradient(circle at 85% 90%, rgba(37, 99, 235, 0.26), transparent 52%),
      linear-gradient(160deg, #091326 0%, #0b1930 52%, #07131e 100%);
    --bg-card: rgba(13, 28, 52, 0.8);
    --bg-card-hover: rgba(21, 42, 74, 0.88);
    --bg-surface-subtle: rgba(18, 36, 64, 0.74);
    --bg-input: rgba(9, 20, 38, 0.86);
    --text-primary: #f0f9ff;
    --text-secondary: #bae6fd;
    --text-muted: #7dd3fc;
    --border-subtle: rgba(56, 189, 248, 0.18);
    --border-strong: rgba(56, 189, 248, 0.34);
    --brand-soft: rgba(14, 165, 233, 0.2);
    --brand-ring: rgba(56, 189, 248, 0.42);
    --brand-text: #7dd3fc;
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='vinyl_warm'] {
    --bg-canvas: radial-gradient(circle at 24% 12%, rgba(180, 83, 9, 0.28), transparent 46%),
      linear-gradient(160deg, #1b120c 0%, #140d09 55%, #0e0906 100%);
    --bg-card: rgba(34, 22, 15, 0.86);
    --bg-card-hover: rgba(49, 32, 21, 0.92);
    --bg-surface-subtle: rgba(42, 27, 18, 0.78);
    --bg-input: rgba(24, 15, 10, 0.9);
    --text-primary: #fef3c7;
    --text-secondary: #e7d3b0;
    --text-muted: #bfa37a;
    --border-subtle: rgba(245, 158, 11, 0.18);
    --border-strong: rgba(245, 158, 11, 0.34);
    --brand-primary: #d97706;
    --brand-hover: #b45309;
    --brand-soft: rgba(245, 158, 11, 0.2);
    --brand-ring: rgba(251, 191, 36, 0.4);
    --brand-text: #fcd34d;
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='rose_velvet'] {
    --bg-canvas: radial-gradient(circle at 20% 10%, rgba(190, 24, 93, 0.28), transparent 48%),
      radial-gradient(circle at 85% 88%, rgba(126, 34, 206, 0.24), transparent 50%),
      linear-gradient(160deg, #1b0d1b 0%, #150b18 58%, #100814 100%);
    --bg-card: rgba(37, 18, 38, 0.84);
    --bg-card-hover: rgba(54, 26, 56, 0.9);
    --bg-surface-subtle: rgba(46, 22, 48, 0.76);
    --bg-input: rgba(26, 12, 27, 0.88);
    --text-primary: #fdf2f8;
    --text-secondary: #f5d0fe;
    --text-muted: #d8b4fe;
    --border-subtle: rgba(244, 114, 182, 0.2);
    --border-strong: rgba(244, 114, 182, 0.35);
    --brand-primary: #db2777;
    --brand-hover: #be185d;
    --brand-soft: rgba(236, 72, 153, 0.22);
    --brand-ring: rgba(244, 114, 182, 0.44);
    --brand-text: #f9a8d4;
    background: var(--bg-canvas);
  }

  .media-hub[data-bg-skin='emerald_mist'] {
    --bg-canvas: radial-gradient(circle at 22% 10%, rgba(16, 185, 129, 0.24), transparent 48%),
      linear-gradient(160deg, #071b16 0%, #061612 56%, #05110e 100%);
    --bg-card: rgba(12, 36, 30, 0.84);
    --bg-card-hover: rgba(18, 52, 43, 0.9);
    --bg-surface-subtle: rgba(15, 44, 36, 0.76);
    --bg-input: rgba(8, 25, 20, 0.88);
    --text-primary: #ecfdf5;
    --text-secondary: #a7f3d0;
    --text-muted: #6ee7b7;
    --border-subtle: rgba(52, 211, 153, 0.18);
    --border-strong: rgba(52, 211, 153, 0.34);
    --brand-primary: #059669;
    --brand-hover: #047857;
    --brand-soft: rgba(16, 185, 129, 0.2);
    --brand-ring: rgba(52, 211, 153, 0.4);
    --brand-text: #6ee7b7;
    background: var(--bg-canvas);
  }

  /* Commercial Appearance Popover Trigger & Gallery */
  .bg-picker-wrap {
    position: relative;
  }

  .bg-picker-trigger {
    gap: 6px;
  }

  .bg-picker-trigger.open {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .bg-swatch-dot,
  .bg-swatch-thumb {
    width: 13px;
    height: 13px;
    border-radius: 999px;
    border: 1.5px solid rgba(148, 163, 184, 0.45);
    flex-shrink: 0;
  }

  .bg-swatch-thumb {
    object-fit: cover;
    display: block;
  }

  .bg-picker-popover {
    position: fixed;
    width: 344px;
    max-width: calc(100vw - 24px);
    z-index: 1200;
    padding: 14px;
    border-radius: 14px;
    background: var(--bg-card);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-lg);
    backdrop-filter: blur(16px);
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    overscroll-behavior: contain;
    box-sizing: border-box;
    transform-origin: top center;
  }

  @media (prefers-reduced-motion: no-preference) {
    .bg-picker-popover {
      animation: bgpPopIn 160ms cubic-bezier(0.22, 1, 0.36, 1) both;
    }
  }

  @keyframes bgpPopIn {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.975);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .bgp-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .bgp-section + .bgp-section {
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .bgp-sec-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .bgp-sec-head strong {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .bgp-sec-head span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .bgp-mode-seg {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
    padding: 3px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .bgp-mode-btn {
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 0.14s, color 0.14s, border-color 0.14s;
  }

  .bgp-mode-btn:hover:not(.active) {
    color: var(--text-primary);
  }

  .bgp-mode-btn.active {
    background: var(--bg-card);
    color: var(--brand-text);
    border-color: var(--brand-ring);
    box-shadow: var(--shadow-sm);
  }

  .bgp-skin-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .bgp-skin-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.15s, transform 0.12s, box-shadow 0.15s;
  }

  .bgp-skin-card:hover {
    border-color: var(--border-strong);
    transform: translateY(-1px);
  }

  .bgp-skin-card.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-ring);
    background: var(--brand-soft);
  }

  .bgp-skin-preview {
    position: relative;
    height: 36px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.25);
    overflow: hidden;
  }

  .bgp-mini-bar {
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: 5px;
    height: 4px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.32);
  }

  .bgp-check {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 18px;
    height: 18px;
    border-radius: 999px;
    display: grid;
    place-items: center;
    background: var(--brand-primary);
    color: #ffffff;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.35);
  }

  .bgp-skin-info {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 0 2px;
  }

  .bgp-skin-info strong {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .bgp-skin-info span {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .bgp-custom-card {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 7px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .bgp-custom-card.active {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 1px var(--brand-ring);
    background: var(--brand-soft);
  }

  .bgp-custom-preview-btn {
    position: relative;
    height: 64px;
    width: 100%;
    padding: 0;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.26);
    overflow: hidden;
    cursor: pointer;
    display: block;
  }

  .bgp-custom-preview-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .bgp-custom-preview-label {
    position: absolute;
    left: 6px;
    bottom: 5px;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(8, 12, 22, 0.68);
    color: #f8fafc;
    font-size: 10.5px;
    font-weight: 600;
    backdrop-filter: blur(6px);
  }

  .bgp-custom-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    justify-content: flex-end;
  }

  .bgp-preset-strip {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }

  .bgp-preset-pill {
    padding: 5px 6px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s, color 0.14s;
  }

  .bgp-preset-pill:hover:not(.active) {
    background: var(--bg-card-hover);
    color: var(--text-primary);
  }

  .bgp-preset-pill.active {
    background: var(--brand-soft);
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .bgp-custom-sliders {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 9px;
    border-radius: 9px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
  }

  .bgp-slider-row {
    display: grid;
    grid-template-columns: 54px minmax(0, 1fr) 36px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .bgp-slider-row input[type='range'] {
    width: 100%;
    margin: 0;
  }

  .bgp-slider-row .mono {
    text-align: right;
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .bgp-upload-btn {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding: 12px 10px;
    border-radius: 10px;
    border: 1.5px dashed var(--border-strong);
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: border-color 0.15s, background-color 0.15s;
  }

  .bgp-upload-btn small {
    font-size: 10.5px;
    font-weight: 400;
    color: var(--text-muted);
  }

  .bgp-upload-btn:hover:not(:disabled) {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    color: var(--brand-text);
  }

  .hub-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 7px 10px;
    border-radius: 14px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    box-shadow: 0 2px 10px rgba(15, 23, 42, 0.04);
  }

  .hub-tabs {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .hub-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 9px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }

  .hub-tab:hover {
    background: var(--bg-card-hover);
    color: var(--text-primary);
  }

  .hub-tab.active {
    background: var(--brand-soft);
    color: var(--brand-text);
    border-color: var(--brand-ring);
  }

  .pill-count {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
  }

  .hub-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .status-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    background: var(--brand-soft);
    border: 1px solid var(--brand-ring);
    color: var(--brand-text);
    font-size: 12px;
    font-weight: 500;
  }

  .icon-x {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
    padding: 2px;
  }

  /* Player Shell */
  .player-shell {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
    gap: 10px;
  }

  .player-shell.with-side {
    grid-template-columns: minmax(0, 1fr) 348px;
  }

  .player-shell.tab-hidden {
    position: fixed;
    left: -99999px;
    top: -99999px;
    width: 1px;
    height: 1px;
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
    visibility: hidden;
    z-index: -1;
  }

  .stage-area {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 460px;
    border-radius: 16px;
    overflow: hidden;
    background: radial-gradient(circle at 50% 24%, #131c31 0%, #090d16 62%, #060910 100%);
    color: #f1f5f9;
    border: 1px solid rgba(148, 163, 184, 0.16);
    box-shadow: 0 12px 32px rgba(2, 6, 23, 0.22);
    user-select: none;
    transition: background 0.32s ease, border-color 0.24s ease;
  }

  /* Dynamic blurred album cover backdrop for Apple Music / NetEase style */
  .stage-cover-aura {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    z-index: 0;
  }

  .stage-cover-aura-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scale(1.38);
    filter: blur(52px) saturate(1.45) brightness(0.48);
    opacity: 0.92;
  }

  .stage-cover-aura-mesh {
    position: absolute;
    inset: -20%;
    background:
      radial-gradient(circle at 26% 24%, rgba(59, 130, 246, 0.44), transparent 45%),
      radial-gradient(circle at 76% 32%, rgba(168, 85, 247, 0.38), transparent 46%),
      radial-gradient(circle at 52% 82%, rgba(236, 72, 153, 0.32), transparent 50%);
    filter: blur(44px);
    opacity: 0.85;
  }

  .stage-cover-aura-mesh.playing {
    animation: auraDrift 14s ease-in-out infinite alternate;
  }

  @keyframes auraDrift {
    from { transform: scale(1) translate3d(-2%, -1%, 0); }
    to { transform: scale(1.08) translate3d(2%, 2%, 0); }
  }

  .stage-area[data-bg-skin='cinema_obsidian'] {
    background: radial-gradient(circle at 50% 20%, #15171f 0%, #07080b 65%, #030406 100%);
  }

  .stage-area[data-bg-skin='aurora_midnight'] {
    background: radial-gradient(circle at 50% 18%, #163a5f 0%, #0b1b34 55%, #060e1d 100%);
  }

  .stage-area[data-bg-skin='vinyl_warm'] {
    background: radial-gradient(circle at 50% 22%, #4a2410 0%, #21120a 56%, #100905 100%);
  }

  .stage-area[data-bg-skin='vinyl_warm'] .audio-ambient-glow {
    background: radial-gradient(circle, rgba(245, 158, 11, 0.28) 0%, rgba(217, 119, 6, 0.14) 48%, transparent 72%);
  }

  .stage-area[data-bg-skin='rose_velvet'] {
    background: radial-gradient(circle at 50% 22%, #4e1746 0%, #240d23 56%, #120714 100%);
  }

  .stage-area[data-bg-skin='rose_velvet'] .audio-ambient-glow {
    background: radial-gradient(circle, rgba(244, 114, 182, 0.26) 0%, rgba(168, 85, 247, 0.14) 48%, transparent 72%);
  }

  .stage-area[data-bg-skin='emerald_mist'] {
    background: radial-gradient(circle at 50% 22%, #0c4435 0%, #07221b 58%, #04130f 100%);
  }

  .stage-area[data-bg-skin='emerald_mist'] .audio-ambient-glow {
    background: radial-gradient(circle, rgba(52, 211, 153, 0.25) 0%, rgba(16, 185, 129, 0.12) 48%, transparent 72%);
  }

  /* Studio Frost & Light-Mode follow_app: Unified Frosted Pearl-White Audio/Empty Stage */
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) {
    background: radial-gradient(circle at 50% 18%, #ffffff 0%, #eef3ff 56%, #e4ebfb 100%);
    color: #0f172a;
    border-color: rgba(148, 163, 184, 0.32);
    box-shadow: 0 10px 28px rgba(15, 23, 42, 0.08);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .stage-topbar,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .transport-bar,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .stage-topbar,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .transport-bar {
    background: rgba(255, 255, 255, 0.8);
    border-color: rgba(148, 163, 184, 0.24);
    color: #0f172a;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .media-title-text,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-meta h3,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .media-title-text,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-meta h3 {
    color: #0f172a;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-subline,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .time-readout,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-subline,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .time-readout {
    color: #475569;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .media-badge,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .hud-pill-btn,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .t-btn,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .t-btn-xs,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .ab-btn:not(.active),
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .vol-pct:not(.boosted),
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .speed-select,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .shortcut-hints span,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .btn-ghost,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .media-badge,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .hud-pill-btn,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .t-btn,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .t-btn-xs,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .ab-btn:not(.active),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .vol-pct:not(.boosted),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .speed-select,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .shortcut-hints span,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .btn-ghost {
    background: rgba(241, 245, 249, 0.9);
    border-color: rgba(148, 163, 184, 0.34);
    color: #1e293b;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-studio .mini-chip:not(.active),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-studio .mini-chip:not(.active) {
    background: rgba(255, 255, 255, 0.88);
    border-color: rgba(148, 163, 184, 0.34);
    color: #334155;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-studio .mini-chip:hover:not(.active),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-studio .mini-chip:hover:not(.active) {
    background: rgba(226, 232, 240, 0.92);
    border-color: rgba(59, 130, 246, 0.44);
    color: #0f172a;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .hud-pill-btn:hover,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .t-btn:hover,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .t-btn-xs:hover,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .ab-btn:hover,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .vol-pct:hover,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .hud-pill-btn:hover,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .t-btn:hover,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .t-btn-xs:hover,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .ab-btn:hover,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .vol-pct:hover {
    background: rgba(219, 234, 254, 0.9);
    border-color: rgba(59, 130, 246, 0.45);
    color: #0f172a;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .ab-btn.active,
  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .vol-pct.boosted,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .ab-btn.active,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .vol-pct.boosted {
    background: rgba(245, 158, 11, 0.16);
    border-color: rgba(217, 119, 6, 0.52);
    color: #92400e;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .lyric-line:hover:not(.active),
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .lyric-line:hover:not(.active) {
    color: #0f172a;
    background: rgba(37, 99, 235, 0.08);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-studio .eq-more-chip,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-studio .eq-more-chip {
    color: #1d4ed8;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .audio-lyrics-scroll,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .audio-lyrics-scroll {
    background: rgba(255, 255, 255, 0.72);
    border-color: rgba(148, 163, 184, 0.28);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .lyric-line,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .lyric-line {
    color: rgba(51, 65, 85, 0.65);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .lyric-line.active,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .lyric-line.active {
    color: #0f172a;
    background: linear-gradient(135deg, rgba(37, 99, 235, 0.14), rgba(99, 102, 241, 0.12));
    border-color: rgba(37, 99, 235, 0.32);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .lyric-s,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .lyric-s {
    color: #1d4ed8;
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .lyric-line:not(.active) .lyric-s,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .lyric-line:not(.active) .lyric-s {
    color: rgba(37, 99, 235, 0.56);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .vinyl-disc,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .vinyl-disc {
    box-shadow:
      0 14px 32px rgba(37, 99, 235, 0.16),
      0 0 0 6px rgba(255, 255, 255, 0.85);
    border-color: rgba(59, 130, 246, 0.34);
  }

  .stage-area[data-bg-skin='studio_frost']:not(.stage-video-active) .timeline-track,
  :global([data-theme='light']) .stage-area[data-bg-skin='follow_app']:not(.stage-video-active) .timeline-track {
    background: rgba(148, 163, 184, 0.34);
  }

  .stage-area .btn-ghost {
    background: rgba(255, 255, 255, 0.08);
    border-color: rgba(148, 163, 184, 0.28);
    color: #f1f5f9;
  }

  .stage-area .btn-ghost:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
    border-color: rgba(148, 163, 184, 0.45);
  }

  .empty-stage {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 32px;
    gap: 12px;
    max-width: 620px;
    margin: 0 auto;
  }

  .empty-stage.compact {
    color: var(--text-primary);
  }

  .empty-icon {
    width: 68px;
    height: 68px;
    border-radius: var(--radius-xl);
    display: grid;
    place-items: center;
    background: rgba(59, 130, 246, 0.16);
    border: 1px solid rgba(96, 165, 250, 0.28);
    color: #60a5fa;
  }

  .empty-stage h2,
  .empty-stage h3 {
    margin: 0;
    font-size: 18px;
  }

  .empty-stage p {
    margin: 0;
    font-size: 13px;
    opacity: 0.78;
    line-height: 1.6;
  }

  .empty-cta-row {
    display: flex;
    gap: 10px;
    margin-top: 6px;
  }

  .shortcut-hints {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    font-size: 11px;
    opacity: 0.65;
    margin-top: 8px;
  }

  .shortcut-hints span {
    padding: 3px 8px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.08);
  }

  .stage-topbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 10px 14px;
    background: rgba(10, 15, 26, 0.86);
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
    backdrop-filter: blur(12px);
    z-index: 4;
    transition: opacity 0.24s ease;
  }

  .stage-area.fs-chrome-hidden {
    cursor: none;
  }

  .stage-area.fs-chrome-hidden .stage-topbar,
  .stage-area.fs-chrome-hidden .transport-bar {
    opacity: 0;
    pointer-events: none;
  }

  .topbar-btns {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .media-title-group {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 140px;
    flex: 1 1 160px;
  }

  .media-title-text {
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: #f8fafc;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .media-badge {
    font-size: 10px;
    padding: 2px 7px;
    border-radius: 6px;
    background: rgba(148, 163, 184, 0.16);
    border: 1px solid rgba(148, 163, 184, 0.18);
    color: #cbd5e1;
    font-weight: 700;
    letter-spacing: 0.04em;
    flex-shrink: 0;
  }

  .media-badge.accent {
    background: rgba(37, 99, 235, 0.25);
    border-color: rgba(96, 165, 250, 0.35);
    color: #93c5fd;
  }

  .hud-pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 10px;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: rgba(255, 255, 255, 0.06);
    color: #e2e8f0;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s, border-color 0.15s, color 0.15s, transform 0.12s;
  }

  .hud-pill-btn:hover {
    background: rgba(59, 130, 246, 0.24);
    border-color: rgba(96, 165, 250, 0.48);
    color: #ffffff;
  }

  .viewport-center {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    container-type: size;
    container-name: stage-viewport;
  }

  /* Compact stage heights automatically tighten vinyl & spectrum so synced lyrics get 2x space */
  @container stage-viewport (max-height: 460px) {
    .audio-studio {
      gap: 7px;
      padding: 10px 16px 8px;
    }
    .vinyl-disc {
      width: 72px;
      height: 72px;
    }
    .vinyl-center-hub {
      width: 34px;
      height: 34px;
    }
    .audio-meta h3 {
      font-size: 15px;
    }
    .audio-subline {
      margin-bottom: 6px;
      font-size: 11.5px;
    }
    .spectrum-canvas {
      height: 36px;
    }
    .audio-lyrics-scroll {
      max-height: 100%;
      padding: 10px 14px;
    }
  }

  .media-video {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    transition: transform 0.12s ease-out;
  }

  .media-video.fit-fill {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .media-video.fit-16-9 {
    aspect-ratio: 16 / 9;
    width: 100%;
    object-fit: fill;
  }

  .media-video.fit-4-3 {
    aspect-ratio: 4 / 3;
    height: 100%;
    object-fit: fill;
  }

  .media-video.fit-21-9 {
    aspect-ratio: 21 / 9;
    width: 100%;
    object-fit: fill;
  }

  .hidden-by-gl,
  .hidden-audio {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  /* Audio Vinyl Studio — Refined Dark Glass Showcase */
  .audio-studio {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 16px 20px 12px;
    box-sizing: border-box;
    overflow: hidden;
    z-index: 2;
  }

  .audio-ambient-glow {
    position: absolute;
    width: 300px;
    height: 300px;
    top: 10%;
    left: 50%;
    transform: translateX(-50%);
    border-radius: 50%;
    background: radial-gradient(circle, rgba(59, 130, 246, 0.22) 0%, rgba(139, 92, 246, 0.12) 45%, transparent 72%);
    filter: blur(22px);
    pointer-events: none;
    transition: opacity 0.4s ease;
    opacity: 0.65;
  }

  .audio-ambient-glow.playing {
    opacity: 1;
    animation: ambientPulse 5s ease-in-out infinite alternate;
  }

  @keyframes ambientPulse {
    from { transform: translateX(-50%) scale(0.95); opacity: 0.72; }
    to { transform: translateX(-50%) scale(1.08); opacity: 1; }
  }

  .audio-hero-row {
    position: relative;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .vinyl-disc {
    position: relative;
    width: clamp(104px, 18vh, 142px);
    height: clamp(104px, 18vh, 142px);
    border-radius: 50%;
    overflow: hidden;
    border: 2.5px solid rgba(147, 197, 253, 0.28);
    box-shadow:
      0 16px 38px rgba(0, 0, 0, 0.56),
      0 0 0 6px rgba(15, 23, 42, 0.55),
      inset 0 1px 0 rgba(255, 255, 255, 0.22),
      inset 0 0 24px rgba(56, 189, 248, 0.14);
    display: grid;
    place-items: center;
    background:
      radial-gradient(circle at 30% 25%, rgba(96, 165, 250, 0.18), transparent 52%),
      radial-gradient(circle at center, #1e293b 0%, #0f172a 42%, #050811 100%);
    animation: spinVinyl 20s linear infinite;
    animation-play-state: paused;
  }

  .vinyl-grooves {
    position: absolute;
    inset: 6px;
    border-radius: 50%;
    background: repeating-radial-gradient(
      circle at center,
      rgba(255, 255, 255, 0.03) 0px,
      rgba(255, 255, 255, 0.03) 1px,
      transparent 1px,
      transparent 5px
    );
    pointer-events: none;
  }

  .vinyl-center-hub {
    position: relative;
    z-index: 1;
    width: 54px;
    height: 54px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: linear-gradient(135deg, rgba(37, 99, 235, 0.42), rgba(124, 58, 237, 0.42));
    border: 1.5px solid rgba(147, 197, 253, 0.45);
    box-shadow: 0 0 18px rgba(59, 130, 246, 0.35);
    color: #e0f2fe;
  }

  .vinyl-disc.spinning {
    animation-play-state: running;
  }

  @keyframes spinVinyl {
    from { transform: rotate(0deg); }
    to { transform: rotate(360deg); }
  }

  .vinyl-disc img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .audio-meta {
    position: relative;
    z-index: 1;
    text-align: center;
    max-width: min(560px, 94%);
    flex-shrink: 0;
  }

  .audio-meta h3 {
    margin: 0 0 4px;
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: #f8fafc;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .audio-subline {
    margin: 0 0 12px;
    font-size: 12.5px;
    color: rgba(148, 163, 184, 0.9);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }

  .meta-dot {
    opacity: 0.5;
  }

  .eq-pills {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    justify-content: center;
    max-width: 100%;
  }

  .audio-studio .mini-chip {
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(15, 23, 42, 0.36);
    color: rgba(226, 232, 240, 0.88);
    font-size: 11px;
    font-weight: 500;
    transition: background-color 0.15s, border-color 0.15s, color 0.15s, box-shadow 0.15s, transform 0.1s;
  }

  .audio-studio .mini-chip:hover:not(.active) {
    background: rgba(255, 255, 255, 0.13);
    border-color: rgba(147, 197, 253, 0.36);
    color: #ffffff;
  }

  .audio-studio .mini-chip.active {
    background: linear-gradient(135deg, #2563eb, #4f46e5);
    border-color: rgba(147, 197, 253, 0.55);
    color: #ffffff;
    box-shadow: 0 4px 14px rgba(37, 99, 235, 0.38);
  }

  .audio-studio .eq-more-chip {
    border-style: dashed;
    border-color: rgba(148, 163, 184, 0.28);
    color: #93c5fd;
  }

  .spectrum-canvas {
    position: relative;
    z-index: 1;
    width: min(500px, 92%);
    height: 54px;
    flex-shrink: 0;
  }

  .center-hud {
    position: absolute;
    top: 16%;
    left: 50%;
    transform: translateX(-50%);
    padding: 6px 14px;
    border-radius: 10px;
    background: rgba(2, 6, 23, 0.82);
    border: 1px solid rgba(56, 189, 248, 0.4);
    color: #e0f2fe;
    font-size: 13px;
    pointer-events: none;
    z-index: 6;
  }

  /* Interactive Bilingual Subtitle Overlay */
  .subtitle-overlay {
    position: absolute;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 90%;
    padding: 8px 16px;
    border-radius: 10px;
    background: rgba(2, 6, 23, 0.72);
    text-align: center;
    z-index: 5;
    transition: filter 0.15s;
  }

  .subtitle-overlay.blind-masked {
    filter: blur(8px);
  }

  .sub-primary {
    color: #ffffff;
    font-weight: 600;
    line-height: 1.35;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9);
  }

  .sub-secondary {
    color: #bae6fd;
    margin-top: 3px;
    line-height: 1.3;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9);
  }

  .sub-word {
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    padding: 0 1px;
    border-radius: 4px;
    cursor: pointer;
  }

  .sub-word:hover {
    background: rgba(56, 189, 248, 0.35);
    color: #fef08a;
  }

  .word-popover {
    position: absolute;
    bottom: 92px;
    left: 50%;
    transform: translateX(-50%);
    width: min(380px, 88%);
    padding: 12px 14px;
    border-radius: 12px;
    background: rgba(15, 23, 42, 0.96);
    border: 1px solid rgba(56, 189, 248, 0.45);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.65);
    color: #f8fafc;
    z-index: 8;
  }

  .wp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .wp-phonetic {
    margin-left: 6px;
    color: #7dd3fc;
    font-size: 12px;
  }

  .wp-pos {
    margin-left: 6px;
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(56, 189, 248, 0.2);
  }

  .wp-meaning {
    margin: 8px 0 4px;
    font-size: 13px;
    line-height: 1.5;
  }

  .wp-source {
    font-size: 11px;
    color: #94a3b8;
    margin-bottom: 8px;
  }

  .wp-actions {
    display: flex;
    gap: 8px;
  }

  /* Transport Bar */
  .transport-bar {
    flex-shrink: 0;
    padding: 10px 14px 12px;
    background: rgba(7, 11, 20, 0.92);
    border-top: 1px solid rgba(255, 255, 255, 0.07);
    backdrop-filter: blur(12px);
    z-index: 6;
    transition: opacity 0.24s ease;
  }

  .timeline-track {
    position: relative;
    direction: ltr;
    height: 5px;
    border-radius: 999px;
    background: rgba(148, 163, 184, 0.24);
    cursor: pointer;
    margin: 4px 0 11px;
    transition: height 0.14s ease;
  }

  /* Generous invisible vertical hit target so scrubbing is effortless while keeping the bar sleek */
  .timeline-track::before {
    content: '';
    position: absolute;
    inset: -8px 0;
  }

  .timeline-track:hover {
    height: 7px;
  }

  .timeline-fill {
    position: relative;
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #3b82f6, #60a5fa, #a78bfa);
    pointer-events: none;
  }

  .timeline-thumb {
    position: absolute;
    right: -5px;
    top: 50%;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    transform: translateY(-50%) scale(0.85);
    background: #ffffff;
    box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.45), 0 2px 6px rgba(0, 0, 0, 0.5);
    transition: transform 0.14s ease;
  }

  .timeline-track:hover .timeline-thumb {
    transform: translateY(-50%) scale(1.08);
  }

  .ab-range-highlight {
    position: absolute;
    top: -2px;
    bottom: -2px;
    background: rgba(250, 204, 21, 0.45);
    border-left: 2px solid #facc15;
    border-right: 2px solid #facc15;
    pointer-events: none;
  }

  .frame-hover-pop {
    position: absolute;
    bottom: 16px;
    transform: translateX(-50%);
    padding: 4px;
    border-radius: 8px;
    background: rgba(2, 6, 23, 0.94);
    border: 1px solid rgba(148, 163, 184, 0.35);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    pointer-events: none;
    z-index: 9;
  }

  .frame-hover-pop img {
    width: 170px;
    height: 96px;
    object-fit: cover;
    border-radius: 5px;
  }

  .frame-hover-pop span {
    font-size: 11px;
    color: #e2e8f0;
  }

  .transport-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .t-left,
  .t-mid,
  .t-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .t-btn,
  .t-btn-xs,
  .ab-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: rgba(255, 255, 255, 0.06);
    color: #f1f5f9;
    border-radius: 8px;
    padding: 4px 9px;
    min-height: 30px;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s, color 0.14s, box-shadow 0.14s;
  }

  .t-btn:hover,
  .t-btn-xs:hover,
  .ab-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    border-color: rgba(147, 197, 253, 0.36);
  }

  .t-btn:active:not(:disabled),
  .t-btn-xs:active:not(:disabled),
  .ab-btn:active:not(:disabled),
  .hud-pill-btn:active:not(:disabled),
  .hub-tab:active:not(:disabled) {
    transform: scale(0.96);
  }

  .play-btn {
    background: linear-gradient(135deg, #2563eb, #3b82f6);
    border-color: rgba(147, 197, 253, 0.45);
    color: #ffffff;
    padding: 4px 12px;
    box-shadow: 0 4px 14px rgba(37, 99, 235, 0.42);
  }

  .play-btn:hover {
    background: linear-gradient(135deg, #1d4ed8, #2563eb);
    border-color: rgba(147, 197, 253, 0.65);
  }

  .ab-btn.active {
    background: rgba(245, 158, 11, 0.22);
    border-color: rgba(251, 191, 36, 0.65);
    color: #fcd34d;
  }

  .time-readout {
    font-size: 12px;
    color: rgba(203, 213, 225, 0.88);
    padding: 0 4px;
  }

  .speed-group {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .speed-select {
    background: rgba(255, 255, 255, 0.07);
    color: #f8fafc;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 7px;
    padding: 4px 6px;
    min-height: 30px;
    font-size: 12px;
  }

  .vol-group {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .vol-group input {
    width: 66px;
    accent-color: #3b82f6;
  }

  .vol-pct {
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 6px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(255, 255, 255, 0.06);
    color: rgba(226, 232, 240, 0.88);
    min-width: 38px;
    text-align: center;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s, color 0.14s;
  }

  .vol-pct:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .vol-pct.boosted {
    background: rgba(245, 158, 11, 0.22);
    border-color: rgba(251, 191, 36, 0.56);
    color: #fcd34d;
  }

  /* Right Study Sidebar */
  .study-sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-radius: 16px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    box-shadow: 0 4px 20px rgba(15, 23, 42, 0.05);
    overflow: hidden;
  }

  .side-tabs {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .side-tab {
    padding: 10px 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    transition: color 0.14s, background-color 0.14s;
  }

  .side-tab:hover {
    color: var(--text-primary);
    background: var(--bg-card-hover);
  }

  .side-tab.active {
    color: var(--brand-text);
    background: var(--bg-card);
    box-shadow: inset 0 -2px 0 var(--brand-primary);
  }

  .side-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .whisper-box {
    padding: 12px;
    border-radius: 12px;
    background: linear-gradient(180deg, var(--bg-surface-subtle), var(--bg-card));
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .wb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12.5px;
  }

  .wb-title-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-width: 0;
  }

  .wb-model-tag {
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--brand-soft);
    color: var(--brand-text);
    border: 1px solid var(--brand-ring);
    cursor: pointer;
    transition: background-color 0.14s, color 0.14s;
  }

  .wb-model-tag:hover {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .wb-controls {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: center;
    gap: 7px 8px;
  }

  .wb-controls select {
    width: 100%;
    height: 30px;
  }

  .wb-controls .chk-inline {
    grid-column: 1 / -1;
  }

  .wb-btns,
  .sub-toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .wb-main-btn {
    flex: 1;
    min-height: 30px;
    padding: 5px 10px;
    font-size: 12px;
  }

  .wb-progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .wb-progress-track {
    width: 100%;
    height: 5px;
    border-radius: 999px;
    background: var(--border-subtle);
    overflow: hidden;
  }

  .wb-progress-bar {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #2563eb, #6366f1, #38bdf8);
    transition: width 0.25s ease;
  }

  .wb-status-line {
    font-size: 11px;
    color: var(--brand-text);
    line-height: 1.45;
  }

  .wb-controls select,
  .enhance-panel select {
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
  }

  .chk-inline {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .pro-badge-btn {
    border: 1px solid var(--pro-badge-border);
    border-radius: 999px;
    padding: 2px 8px;
    background: var(--pro-badge-bg);
    color: var(--pro-badge-text);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    cursor: pointer;
  }

  .pro-badge-btn:hover {
    filter: brightness(1.08);
  }

  .cue-list,
  .vocab-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-right: 2px;
  }

  .empty-cues-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 24px 14px;
    border-radius: 12px;
    border: 1px dashed var(--border-subtle);
    background: var(--bg-surface-subtle);
    color: var(--text-muted);
  }

  .empty-cues-card .muted-empty {
    padding: 4px 0 0;
  }

  .cue-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 9px;
    text-align: left;
    padding: 8px 10px;
    border-radius: 10px;
    border: 1px solid transparent;
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-size: auto 56px;
    transition: background-color 0.14s, border-color 0.14s, box-shadow 0.14s;
  }

  .cue-row:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-subtle);
  }

  .cue-row.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    box-shadow: 0 0 0 1px var(--brand-ring);
  }

  .cue-time {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
    margin-top: 1px;
  }

  .cue-row.active .cue-time {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .cue-search-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 9px;
    border-radius: 9px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    transition: border-color 0.14s, box-shadow 0.14s;
  }

  .cue-search-bar:focus-within {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-soft);
    color: var(--brand-text);
  }

  .cue-search-bar input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    outline: none;
  }

  .cue-search-count {
    font-size: 10px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .cue-edit-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 9px;
    background: var(--brand-soft);
    border: 1px solid var(--brand-ring);
    color: var(--brand-text);
    font-size: 11px;
    line-height: 1.45;
  }

  .cue-edit-banner-copy {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .cue-undo-btn {
    flex-shrink: 0;
  }

  .cue-edit-compact {
    align-items: center;
  }

  .cue-edit-hint {
    color: var(--text-muted);
    opacity: 0.65;
    flex-shrink: 0;
    margin-left: auto;
  }

  .cue-edit-compact:hover .cue-edit-hint {
    color: var(--brand-text);
    opacity: 1;
  }

  .cue-edit-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 9px 10px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    content-visibility: auto;
    contain-intrinsic-size: auto 96px;
  }

  .cue-edit-row.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
    box-shadow: 0 0 0 1px var(--brand-ring);
  }

  .cue-edit-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .cue-time-btn {
    border: 1px solid var(--border-subtle);
    cursor: pointer;
  }

  .cue-time-btn:hover {
    border-color: var(--brand-primary);
    color: var(--brand-text);
  }

  .cue-del-btn {
    color: var(--text-muted);
  }

  .cue-del-btn:hover {
    color: var(--status-danger);
    background: var(--status-danger-bg);
  }

  .cue-edit-input {
    width: 100%;
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 12px;
    line-height: 1.4;
    box-sizing: border-box;
    user-select: text;
    -webkit-user-select: text;
  }

  .cue-edit-input.primary {
    font-weight: 600;
  }

  .cue-edit-input.secondary {
    color: var(--brand-text);
    font-size: 11.5px;
  }

  .cue-edit-input:focus {
    outline: none;
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px var(--brand-soft);
  }

  .cue-texts {
    min-width: 0;
    flex: 1;
  }

  .cue-p {
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.45;
    word-break: break-word;
  }

  .cue-s {
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.4;
    margin-top: 3px;
    word-break: break-word;
  }

  .vocab-card {
    padding: 9px 10px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-subtle);
  }

  .vocab-card.mastered {
    opacity: 0.65;
  }

  .vc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .vc-ph {
    font-size: 11px;
    color: var(--brand-text);
    margin-left: 5px;
  }

  .vc-ops {
    display: flex;
    gap: 4px;
  }

  .vc-mean {
    margin: 5px 0 3px;
    font-size: 12px;
  }

  .vc-ctx {
    margin: 0 0 5px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .vc-jump {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: none;
    background: transparent;
    color: var(--brand-text);
    font-size: 11px;
    padding: 0;
    cursor: pointer;
  }

  .vc-jump:hover {
    text-decoration: underline;
  }

  .panel-section {
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .panel-section h4 {
    margin: 0;
    font-size: 12px;
    color: var(--text-primary);
  }

  .preset-chips,
  .embedded-tracks {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .mini-label {
    font-size: 11px;
    color: var(--text-secondary);
    width: 100%;
  }

  .mini-chip {
    padding: 4px 9px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s, color 0.14s;
  }

  .mini-chip:hover:not(.active) {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }

  .mini-chip.active {
    background: var(--brand-primary);
    border-color: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .chk-row {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  /* Poster Wall */
  .posters-view {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .posters-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .filter-pills {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .poster-search-box {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .poster-search-box:focus-within {
    border-color: var(--brand-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--brand-primary) 20%, transparent);
  }

  .poster-search-box input {
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    outline: none;
    width: 210px;
  }

  .poster-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 14px;
    padding-bottom: 16px;
  }

  .poster-card {
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    padding: 0;
    text-align: left;
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-size: auto 280px;
    transition: transform 0.15s, border-color 0.15s, box-shadow 0.15s;
  }

  .poster-card:hover {
    transform: translateY(-3px);
    border-color: var(--brand-primary);
    box-shadow: var(--shadow-md);
  }

  .poster-art {
    position: relative;
    aspect-ratio: 2 / 3;
    background: #0f172a;
    overflow: hidden;
  }

  .poster-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .poster-fallback {
    width: 100%;
    height: 100%;
    padding: 14px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    background: linear-gradient(145deg, #1e293b, #0f172a);
    color: #e2e8f0;
    font-size: 13px;
    font-weight: 600;
  }

  .poster-fallback.music {
    background: linear-gradient(145deg, #312e81, #0f172a);
  }

  .poster-fallback.course {
    background: linear-gradient(145deg, #0c4a6e, #0f172a);
  }

  .poster-badges {
    position: absolute;
    top: 7px;
    left: 7px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .pb {
    font-size: 10px;
    padding: 2px 5px;
    border-radius: 4px;
    background: rgba(2, 6, 23, 0.78);
    color: #f8fafc;
    font-weight: 700;
  }

  .pb.gold {
    background: rgba(217, 119, 6, 0.9);
  }

  .pb.sub {
    background: rgba(37, 99, 235, 0.9);
  }

  .poster-rating {
    position: absolute;
    top: 7px;
    right: 7px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 5px;
    background: rgba(11, 14, 20, 0.84);
    color: #fcd34d;
  }

  .poster-progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 4px;
    background: rgba(255, 255, 255, 0.25);
  }

  .poster-progress > div {
    height: 100%;
    background: var(--brand-primary);
  }

  .poster-meta {
    padding: 8px 10px;
  }

  .poster-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .poster-sub {
    font-size: 11px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  /* Cloud / NAS Sources */
  .sources-view {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: 1.25fr 1fr;
    gap: 14px;
  }

  .sources-left,
  .sources-right {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sources-left h3,
  .sources-right h3 {
    margin: 0;
    font-size: 14px;
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .preset-card {
    text-align: left;
    padding: 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s;
  }

  .preset-card:hover:not(.active) {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
  }

  .preset-card.active {
    border-color: var(--brand-primary);
    background: var(--brand-soft);
  }

  .pc-cat {
    font-size: 10px;
    color: var(--brand-text);
    font-weight: 700;
    margin-bottom: 3px;
  }

  .preset-card strong {
    display: block;
    font-size: 12px;
    margin-bottom: 4px;
  }

  .preset-card p {
    margin: 0;
    font-size: 11px;
    color: var(--text-secondary);
    line-height: 1.4;
  }

  .source-form,
  .saved-source-card,
  .browser-box,
  .engine-card {
    padding: 12px;
    border-radius: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .source-form h4 {
    margin: 0 0 10px;
    font-size: 13px;
  }

  .form-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .form-grid label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .form-grid label.full-span {
    grid-column: 1 / -1;
  }

  .form-grid input,
  .form-grid select {
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
  }

  .input-with-btn {
    display: flex;
    gap: 6px;
  }

  .input-with-btn input {
    flex: 1;
  }

  .test-msg {
    margin-top: 8px;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
    color: var(--text-primary);
  }

  .form-actions {
    margin-top: 10px;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .saved-source-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ssc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .ssc-ep {
    font-size: 11px;
    color: var(--text-secondary);
    margin: 5px 0 8px;
    word-break: break-all;
  }

  .ssc-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .bb-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
    font-size: 12px;
  }

  .bb-list {
    max-height: 260px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .bb-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: var(--bg-surface-subtle);
    color: var(--text-primary);
    font-size: 12px;
    cursor: pointer;
    text-align: left;
    transition: background-color 0.14s, border-color 0.14s;
  }

  .bb-row:hover {
    background: var(--bg-card-hover);
    border-color: var(--border-subtle);
  }

  .bb-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bb-size {
    font-size: 11px;
    color: var(--text-muted);
  }

  /* Plugin Center View */
  .engines-view {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 2px 2px 14px;
  }

  .ext-hero {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    padding: 16px 18px;
    border-radius: 14px;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--brand-soft) 72%, var(--bg-card)),
      var(--bg-card) 68%
    );
    border: 1px solid var(--border-subtle);
  }

  .ext-hero-copy h2 {
    margin: 0 0 4px;
    font-size: 16px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text-primary);
  }

  .ext-hero-copy p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .ext-hero-stats {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    padding: 8px 14px;
    border-radius: 11px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .ext-stat {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .ext-stat-label {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .ext-stat-val {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .ext-stat-divider {
    width: 1px;
    height: 22px;
    background: var(--border-subtle);
  }

  .ext-card {
    padding: 16px 18px;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: 0 2px 10px rgba(15, 23, 42, 0.03);
  }

  .ext-card-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .ext-card-lead {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    flex: 1;
    min-width: 240px;
  }

  .ext-icon-badge {
    width: 40px;
    height: 40px;
    border-radius: 11px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .ext-icon-badge.media-tone {
    background: color-mix(in srgb, var(--brand-soft) 90%, transparent);
    color: var(--brand-primary);
    border: 1px solid var(--brand-ring);
  }

  .ext-icon-badge.voice-tone {
    background: rgba(99, 102, 241, 0.12);
    color: #6366f1;
    border: 1px solid rgba(99, 102, 241, 0.24);
  }

  .ext-card-titles {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .ext-title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ext-title-line h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .ext-card-titles p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .ext-card-cta {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .ext-install-btn {
    padding: 7px 14px;
    border-radius: 9px;
  }

  .ext-ready-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 6px 12px;
    border-radius: 9px;
    background: var(--status-success-bg);
    color: var(--status-success);
    font-size: 12px;
    font-weight: 700;
  }

  .engine-pill {
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .engine-pill.ready {
    background: var(--status-success-bg);
    color: var(--status-success);
  }

  .engine-pill.warn {
    background: var(--status-warning-bg);
    color: var(--status-warning);
  }

  .ext-feature-chips {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
    padding-left: 52px;
  }

  .ext-chip {
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .ext-progress-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--brand-ring);
  }

  .ext-progress-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .ext-progress-track {
    height: 6px;
    border-radius: 999px;
    background: var(--border-subtle);
    overflow: hidden;
  }

  .ext-progress-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, var(--brand-primary), #6366f1);
    transition: width 160ms ease;
  }

  .ffmpeg-feedback {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    border-radius: 9px;
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 12px;
    line-height: 1.5;
  }

  .pkg-list {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .pkg-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-subtle);
    transition: border-color 0.16s ease, background-color 0.16s ease, box-shadow 0.16s ease;
  }

  .pkg-card:hover {
    border-color: var(--border-strong);
    background: var(--bg-card-hover);
  }

  .pkg-card.active {
    border-color: var(--brand-primary);
    background: color-mix(in srgb, var(--brand-soft) 52%, var(--bg-card));
    box-shadow: 0 0 0 1px var(--brand-ring);
  }

  .pkg-main {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .pkg-head-row {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .pkg-name {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .pkg-rec-badge {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-size: 10.5px;
    font-weight: 700;
  }

  .pkg-size-pill {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .pkg-desc {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.45;
  }

  .pkg-metrics {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 1px;
  }

  .pkg-metric strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .pkg-metric-dot {
    opacity: 0.5;
  }

  .pkg-ops {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-shrink: 0;
  }

  .pkg-dl-btn {
    min-width: 118px;
    border-radius: 9px;
  }

  .btn-soft-sm {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 6px 12px;
    border-radius: 9px;
    border: 1px solid var(--brand-ring);
    background: var(--brand-soft);
    color: var(--brand-text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s;
  }

  .btn-soft-sm:hover:not(:disabled) {
    background: var(--brand-primary);
    color: var(--text-on-brand);
    border-color: var(--brand-primary);
  }

  .pkg-del-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 5px 9px;
    border-radius: 8px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 11.5px;
    cursor: pointer;
    transition: background-color 0.14s, color 0.14s, border-color 0.14s;
  }

  .pkg-del-btn:hover:not(:disabled) {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border-color: rgba(248, 113, 113, 0.28);
  }

  .active-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--status-success-bg);
    color: var(--status-success);
    font-size: 11.5px;
    font-weight: 700;
  }

  .ext-advanced {
    padding: 10px 14px;
    border-radius: 12px;
    border: 1px dashed var(--border-subtle);
    background: var(--bg-card);
  }

  .ext-advanced summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    list-style: none;
  }

  .ext-advanced summary::-webkit-details-marker {
    display: none;
  }

  .ext-adv-body {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ext-adv-btns {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  /* Shared Buttons */
  .btn-primary,
  .btn-primary-sm,
  .btn-primary-xs {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    border: none;
    border-radius: var(--radius-sm);
    background: var(--brand-primary);
    color: var(--text-on-brand);
    font-weight: 600;
    cursor: pointer;
    transition: background-color 0.14s, box-shadow 0.14s;
  }

  .btn-primary:hover:not(:disabled),
  .btn-primary-sm:hover:not(:disabled),
  .btn-primary-xs:hover:not(:disabled) {
    background: var(--brand-hover);
  }

  .btn-primary { padding: 8px 16px; font-size: 13px; }
  .btn-primary-sm { padding: 6px 12px; font-size: 12px; }
  .btn-primary-xs { padding: 4px 9px; font-size: 11px; }

  .btn-ghost,
  .btn-ghost-sm,
  .btn-ghost-xs,
  .btn-danger-xs {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    color: var(--text-primary);
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s, color 0.14s;
  }

  .btn-ghost:hover:not(:disabled),
  .btn-ghost-sm:hover:not(:disabled),
  .btn-ghost-xs:hover:not(:disabled) {
    background: var(--bg-card-hover);
    border-color: var(--border-strong);
  }

  .btn-ghost { padding: 8px 16px; font-size: 13px; }
  .btn-ghost-sm { padding: 6px 12px; font-size: 12px; }
  .btn-ghost-xs { padding: 4px 9px; font-size: 11px; }
  .btn-danger-xs {
    padding: 4px 9px;
    font-size: 11px;
    border-color: rgba(248, 113, 113, 0.38);
    background: var(--status-danger-bg);
    color: var(--status-danger);
  }

  .btn-danger-xs:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  .mini-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: transparent;
    color: inherit;
    padding: 4px;
    border-radius: var(--radius-xs);
    cursor: pointer;
    transition: background-color 0.14s;
  }

  .mini-icon-btn:hover {
    background: rgba(148, 163, 184, 0.16);
  }

  .muted-empty {
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.6;
    text-align: center;
    padding: 16px 8px;
  }

  .media-video.fit-stretch {
    width: 100%;
    height: 100%;
    object-fit: fill;
  }

  .audio-lyrics-scroll {
    position: relative;
    z-index: 1;
    width: min(560px, 94%);
    flex: 1 1 108px;
    min-height: 84px;
    max-height: 210px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 18px 16px;
    border-radius: 16px;
    background: rgba(15, 23, 42, 0.44);
    border: 1px solid rgba(255, 255, 255, 0.09);
    mask-image: linear-gradient(to bottom, transparent 0%, #000 13%, #000 87%, transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 13%, #000 87%, transparent 100%);
    scrollbar-width: thin;
  }

  .lyric-line {
    border: 1px solid transparent;
    background: transparent;
    color: rgba(203, 213, 225, 0.56);
    font-size: 13px;
    text-align: center;
    padding: 7px 12px;
    border-radius: 11px;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
    content-visibility: auto;
    contain-intrinsic-size: auto 48px;
    transition: color 0.18s ease, background-color 0.18s ease, transform 0.18s ease, border-color 0.18s ease;
  }

  .lyric-line:hover:not(.active) {
    color: rgba(241, 245, 249, 0.85);
    background: rgba(255, 255, 255, 0.05);
  }

  .lyric-line.active {
    color: #ffffff;
    font-size: 14.5px;
    font-weight: 700;
    background: linear-gradient(135deg, rgba(37, 99, 235, 0.24), rgba(99, 102, 241, 0.2));
    border-color: rgba(96, 165, 250, 0.34);
  }

  .lyric-p {
    line-height: 1.4;
  }

  .lyric-s {
    font-size: 12px;
    font-weight: 500;
    color: #7dd3fc;
    line-height: 1.35;
  }

  .lyric-line:not(.active) .lyric-s {
    color: rgba(125, 211, 252, 0.58);
  }

  .queue-drawer {
    position: absolute;
    top: 52px;
    right: 14px;
    bottom: 92px;
    width: 336px;
    max-width: calc(100% - 28px);
    z-index: 25;
    background: rgba(15, 23, 42, 0.95);
    border: 1px solid rgba(148, 163, 184, 0.26);
    border-radius: 12px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    color: #f8fafc;
    box-shadow: 0 18px 42px rgba(2, 6, 23, 0.45);
  }

  .qd-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
  }

  .qd-title-wrap {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .qd-source-badge {
    font-size: 10.5px;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(59, 130, 246, 0.2);
    border: 1px solid rgba(96, 165, 250, 0.35);
    color: #93c5fd;
    max-width: 112px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qd-ops {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .qd-toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .qd-danger-chip {
    color: #fca5a5;
  }

  .qd-filter-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    flex-wrap: wrap;
  }

  .qd-filter-pills {
    display: inline-flex;
    gap: 3px;
    padding: 2px;
    border-radius: 7px;
    background: rgba(30, 41, 59, 0.8);
  }

  .qd-pill {
    border: none;
    background: transparent;
    color: #cbd5e1;
    font-size: 11px;
    padding: 3px 8px;
    border-radius: 5px;
    cursor: pointer;
  }

  .qd-pill.active {
    background: var(--brand-primary);
    color: #fff;
    font-weight: 600;
  }

  .qd-sub-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: #cbd5e1;
    cursor: pointer;
  }

  .qd-search-input {
    height: 28px;
    padding: 0 9px;
    border-radius: 7px;
    border: 1px solid rgba(148, 163, 184, 0.28);
    background: rgba(15, 23, 42, 0.78);
    color: #f8fafc;
    font-size: 12px;
  }

  .qd-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .qd-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .qd-item {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    border: 1px solid transparent;
    background: rgba(27, 36, 54, 0.72);
    color: #e2e8f0;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.14s, border-color 0.14s;
  }

  .qd-item:hover:not(.active) {
    background: rgba(37, 99, 235, 0.18);
    border-color: rgba(96, 165, 250, 0.35);
  }

  .qd-item.active {
    background: var(--brand-primary);
    color: var(--text-on-brand);
  }

  .qd-idx {
    opacity: 0.7;
    width: 20px;
    flex-shrink: 0;
  }

  .qd-title-col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .qd-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qd-folder-sub {
    font-size: 10px;
    opacity: 0.68;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .qd-ext {
    font-size: 10.5px;
    opacity: 0.75;
    flex-shrink: 0;
  }

  .qd-remove-btn {
    width: 24px;
    height: 28px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: #94a3b8;
    font-size: 14px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .qd-remove-btn:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #fca5a5;
  }

  .jump-popover {
    position: absolute;
    top: 64px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 30;
    background: var(--bg-card);
    color: var(--text-primary);
    border: 1px solid var(--border-strong);
    border-radius: 12px;
    padding: 12px 14px;
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 290px;
    font-size: 12.5px;
  }

  .jump-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .jump-row input {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  /* Themed thin scrollbars & custom range sliders across all Media Hub surfaces */
  .side-body,
  .cue-list,
  .vocab-list,
  .audio-lyrics-scroll,
  .bg-picker-popover,
  .posters-view,
  .engines-view,
  .qd-list,
  .bb-list {
    scrollbar-width: thin;
    scrollbar-color: var(--border-strong) transparent;
  }

  .side-body::-webkit-scrollbar,
  .cue-list::-webkit-scrollbar,
  .vocab-list::-webkit-scrollbar,
  .audio-lyrics-scroll::-webkit-scrollbar,
  .bg-picker-popover::-webkit-scrollbar,
  .posters-view::-webkit-scrollbar,
  .engines-view::-webkit-scrollbar,
  .qd-list::-webkit-scrollbar,
  .bb-list::-webkit-scrollbar {
    width: 6px;
    height: 6px;
  }

  .side-body::-webkit-scrollbar-track,
  .cue-list::-webkit-scrollbar-track,
  .vocab-list::-webkit-scrollbar-track,
  .audio-lyrics-scroll::-webkit-scrollbar-track,
  .bg-picker-popover::-webkit-scrollbar-track,
  .posters-view::-webkit-scrollbar-track,
  .engines-view::-webkit-scrollbar-track,
  .qd-list::-webkit-scrollbar-track,
  .bb-list::-webkit-scrollbar-track {
    background: transparent;
  }

  .side-body::-webkit-scrollbar-thumb,
  .cue-list::-webkit-scrollbar-thumb,
  .vocab-list::-webkit-scrollbar-thumb,
  .audio-lyrics-scroll::-webkit-scrollbar-thumb,
  .bg-picker-popover::-webkit-scrollbar-thumb,
  .posters-view::-webkit-scrollbar-thumb,
  .engines-view::-webkit-scrollbar-thumb,
  .qd-list::-webkit-scrollbar-thumb,
  .bb-list::-webkit-scrollbar-thumb {
    border-radius: 999px;
    background: rgba(148, 163, 184, 0.34);
  }

  .side-body::-webkit-scrollbar-thumb:hover,
  .cue-list::-webkit-scrollbar-thumb:hover,
  .vocab-list::-webkit-scrollbar-thumb:hover,
  .audio-lyrics-scroll::-webkit-scrollbar-thumb:hover,
  .bg-picker-popover::-webkit-scrollbar-thumb:hover,
  .posters-view::-webkit-scrollbar-thumb:hover,
  .engines-view::-webkit-scrollbar-thumb:hover,
  .qd-list::-webkit-scrollbar-thumb:hover,
  .bb-list::-webkit-scrollbar-thumb:hover {
    background: rgba(148, 163, 184, 0.56);
  }

  .media-hub input[type='range'] {
    -webkit-appearance: none;
    appearance: none;
    height: 4px;
    border-radius: 999px;
    background: rgba(148, 163, 184, 0.28);
    outline: none;
    cursor: pointer;
  }

  .media-hub input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--brand-primary);
    border: 2px solid #ffffff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.32);
    transition: transform 0.12s ease;
  }

  .media-hub input[type='range']::-webkit-slider-thumb:hover {
    transform: scale(1.14);
  }

  @media (prefers-reduced-motion: reduce) {
    .vinyl-disc,
    .stage-cover-aura-mesh.playing,
    .audio-ambient-glow.playing {
      animation: none;
    }
    .bgp-skin-card,
    .poster-card,
    .lyric-line,
    .t-btn,
    .t-btn-xs,
    .ab-btn,
    .hud-pill-btn {
      transition: none;
    }
  }

  @media (max-width: 980px) {
    .player-shell.with-side,
    .sources-view {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 720px) {
    .ext-feature-chips {
      padding-left: 0;
    }

    .pkg-card {
      flex-direction: column;
      align-items: stretch;
    }

    .pkg-ops {
      justify-content: flex-end;
    }
  }

  /* v1.17.0 Karaoke Progressive Sweep, Vocal Mode Bar, Offset Calibration, Bitmap Subtitles & HDR */
  .vocal-mode-bar {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin-top: 6px;
  }

  .karaoke-line {
    display: inline;
  }

  .karaoke-syl {
    display: inline;
    background-image: linear-gradient(
      90deg,
      #38bdf8 0%,
      #a855f7 var(--sweep-pct, 0%),
      rgba(241, 245, 249, 0.88) var(--sweep-pct, 0%),
      rgba(241, 245, 249, 0.88) 100%
    );
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent !important;
  }

  .lyrics-offset-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding: 6px 8px;
    border-radius: 9px;
    background: rgba(148, 163, 184, 0.1);
    border: 1px solid var(--border-subtle);
  }

  .lyrics-offset-bar.compact {
    justify-content: center;
    margin-top: 6px;
    background: rgba(15, 23, 42, 0.45);
    border-color: rgba(148, 163, 184, 0.22);
  }

  .offset-label {
    font-size: 11px;
    color: var(--text-secondary);
    margin-right: 4px;
  }

  .bitmap-sub-overlay {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 11;
  }

  .bitmap-sub-img {
    position: absolute;
    height: auto;
    pointer-events: none;
    image-rendering: auto;
  }

  .bitmap-sub-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 7px 9px;
    border-radius: 9px;
    background: rgba(37, 99, 235, 0.12);
    border: 1px solid rgba(59, 130, 246, 0.3);
    font-size: 12px;
  }

  .bsb-info,
  .bsb-ops {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .hdr-mode-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 4px 0;
  }
</style>
