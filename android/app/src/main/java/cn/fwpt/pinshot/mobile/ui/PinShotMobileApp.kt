package cn.fwpt.pinshot.mobile.ui

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.provider.Settings
import android.speech.tts.TextToSpeech
import android.view.LayoutInflater
import android.view.WindowManager
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bookmark
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Cloud
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Subtitles
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.PlayerView
import cn.fwpt.pinshot.mobile.BuildConfig
import cn.fwpt.pinshot.mobile.R
import cn.fwpt.pinshot.mobile.billing.PlayBillingManager
import cn.fwpt.pinshot.mobile.billing.StoreProductOffer
import cn.fwpt.pinshot.mobile.capture.FloatingPinOverlayService
import cn.fwpt.pinshot.mobile.capture.ScreenCaptureBridge
import cn.fwpt.pinshot.mobile.capture.ScreenCaptureEvent
import cn.fwpt.pinshot.mobile.capture.ScreenCaptureService
import cn.fwpt.pinshot.mobile.core.AbLoopState
import cn.fwpt.pinshot.mobile.core.HdrTransferMode
import cn.fwpt.pinshot.mobile.core.KaraokeWordSweepEngine
import cn.fwpt.pinshot.mobile.core.ToneMapCurvePreset
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode
import cn.fwpt.pinshot.mobile.core.AnnotationItem
import cn.fwpt.pinshot.mobile.core.BilingualSubtitleCue
import cn.fwpt.pinshot.mobile.core.ClipboardEntryItem
import cn.fwpt.pinshot.mobile.core.ClipboardStudioEngine
import cn.fwpt.pinshot.mobile.core.ClipboardTextTransform
import cn.fwpt.pinshot.mobile.core.CloudUploadAndTranslateClient
import cn.fwpt.pinshot.mobile.core.CloudUploadConfig
import cn.fwpt.pinshot.mobile.core.CloudVaultAndKaraokeV17Engine
import cn.fwpt.pinshot.mobile.core.ColorSwatchItem
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.FREE_PIN_LIMIT
import cn.fwpt.pinshot.mobile.core.FilenameTemplateEngine
import cn.fwpt.pinshot.mobile.core.FwptTelemetryService
import cn.fwpt.pinshot.mobile.core.HardwareShortcutAction
import cn.fwpt.pinshot.mobile.core.HistoryItemKind
import cn.fwpt.pinshot.mobile.core.HistoryRecordItem
import cn.fwpt.pinshot.mobile.core.MediaAssetKind
import cn.fwpt.pinshot.mobile.core.MediaFormatCatalog
import cn.fwpt.pinshot.mobile.core.MediaPosterItem
import cn.fwpt.pinshot.mobile.core.MediaQueueKindFilter
import cn.fwpt.pinshot.mobile.core.MediaRepeatMode
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MediaSourceConfig
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.MobileOrientationMode
import cn.fwpt.pinshot.mobile.core.MobilePlayerPreferences
import cn.fwpt.pinshot.mobile.core.MobileRepeatMode
import cn.fwpt.pinshot.mobile.core.PinCardItem
import cn.fwpt.pinshot.mobile.core.PinGroupItem
import cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.ScrapedMediaType
import cn.fwpt.pinshot.mobile.core.SecureSecretStore
import cn.fwpt.pinshot.mobile.core.StagingShelfItem
import cn.fwpt.pinshot.mobile.core.StudioAppPreferences
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.StudioRepository
import cn.fwpt.pinshot.mobile.core.SubtitleStudyEngine
import cn.fwpt.pinshot.mobile.core.SwipeGestureAction
import cn.fwpt.pinshot.mobile.core.TouchGestureIntent
import cn.fwpt.pinshot.mobile.core.VocabCardItem
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import cn.fwpt.pinshot.mobile.core.WhisperModelSpec
import cn.fwpt.pinshot.mobile.core.WordLookupResult
import cn.fwpt.pinshot.mobile.player.UniversalPlayerController
import cn.fwpt.pinshot.mobile.player.VideoEnhancePreset
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Locale

private object PinShotColors {
    val Canvas = Color(0xFF0B0E14)
    val NavBar = Color(0xFF0F141E)
    val Card = Color(0xFF141A26)
    val Elevated = Color(0xFF1B2436)
    val Stage = Color(0xFF080C13)
    val BorderSubtle = Color(0xFF222D40)
    val BorderStrong = Color(0xFF33435E)
    val BrandPrimary = Color(0xFF2563EB)
    val BrandText = Color(0xFF60A5FA)
    val BrandSoft = Color(0x243B82F6)
    val BrandRing = Color(0x5760A5FA)
    val ProBg = Color(0x29F59E0B)
    val ProText = Color(0xFFFCD34D)
    val ProBorder = Color(0x61FBBF24)
    val Success = Color(0xFF34D399)
    val Danger = Color(0xFFF87171)
    val TextPrimary = Color(0xFFF1F5F9)
    val TextSecondary = Color(0xFFCBD5E1)
    val TextMuted = Color(0xFF94A3B8)
}

private val PinShotDarkPalette = darkColorScheme(
    primary = PinShotColors.BrandPrimary,
    onPrimary = Color.White,
    secondary = PinShotColors.BrandText,
    tertiary = PinShotColors.ProText,
    background = PinShotColors.Canvas,
    surface = PinShotColors.Card,
    surfaceVariant = PinShotColors.Elevated,
    outline = PinShotColors.BorderSubtle,
    outlineVariant = PinShotColors.BorderStrong,
    onBackground = PinShotColors.TextPrimary,
    onSurface = PinShotColors.TextPrimary,
    onSurfaceVariant = PinShotColors.TextSecondary
)

@OptIn(UnstableApi::class)
@Composable
fun PinShotMobileApp(
    initialMediaUri: Uri? = null,
    initialImageUri: Uri? = null,
    initialPdfUri: Uri? = null,
    incomingSharedUris: List<Uri> = emptyList(),
    incomingSharedMime: String = "",
    incomingSharedTick: Int = 0,
    quickCaptureHubTick: Int = 0,
    startStandaloneViewer: Boolean = false,
    startDocScanner: Boolean = false,
    docScannerLaunchTick: Int = 0,
    shortcutTick: Int = 0,
    shortcutAction: HardwareShortcutAction? = null,
    percentJump: Int? = null,
    isInPipMode: Boolean = false,
    onPlayerScreenActiveChanged: (Boolean) -> Unit = {},
    onVideoSizeChanged: (Int, Int) -> Unit = { _, _ -> },
    onEnterPip: () -> Boolean = { false }
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val activity = context as? Activity
    val lifecycleOwner = context as? LifecycleOwner
    val scope = rememberCoroutineScope()
    val prefs = remember { appContext.getSharedPreferences("pinshot_mobile_v1", Context.MODE_PRIVATE) }
    val secretStore = remember { SecureSecretStore(appContext) }
    val studioRepo = remember { StudioRepository(appContext, prefs, secretStore) }
    val playerController = remember { UniversalPlayerController(appContext) }

    var selectedTab by remember { mutableIntStateOf(if (startStandaloneViewer) 1 else 0) } // 0=Studio, 1=PhotoViewer, 2=Pins/History, 3=MediaHub, 4=Settings/Pro
    var standalonePhotoViewerMode by remember { mutableStateOf(startStandaloneViewer) }
    var showDocScannerHub by remember { mutableStateOf(startDocScanner) }
    var docScannerInitialTab by remember { mutableIntStateOf(0) }
    var docScannerStandaloneMode by remember { mutableStateOf(startDocScanner) }
    var showSharedQuickRouteDialog by remember { mutableStateOf(false) }
    var showQuickCaptureHubDialog by remember { mutableStateOf(false) }
    var showMediaKaraokeV17Dialog by remember { mutableStateOf(false) }
    var vocalIsolationMode by remember { mutableStateOf(VocalIsolationMode.ORIGINAL) }
    var lyricsOffsetMs by remember { mutableLongStateOf(0L) }
    var hdrTransferMode by remember { mutableStateOf(HdrTransferMode.HDR10_PQ) }
    var toneCurvePreset by remember { mutableStateOf(ToneMapCurvePreset.ACES_FILMIC) }
    var pinsHistorySubTab by remember { mutableIntStateOf(0) } // 0=Pins/Clipboard, 1=History/Shelf
    var mediaSubTab by remember { mutableIntStateOf(0) } // 0=Player, 1=Posters, 2=Sources

    // Full Desktop-Parity Studio State
    var studioHistory by remember { mutableStateOf<List<HistoryRecordItem>>(emptyList()) }
    var stagingShelf by remember { mutableStateOf<List<StagingShelfItem>>(emptyList()) }
    var pins by remember { mutableStateOf<List<PinCardItem>>(emptyList()) }
    var pinGroups by remember { mutableStateOf<List<PinGroupItem>>(listOf(PinGroupItem("default", "默认分组", true))) }
    var clipboardEntries by remember { mutableStateOf<List<ClipboardEntryItem>>(emptyList()) }
    var pasteQueue by remember { mutableStateOf<List<ClipboardEntryItem>>(emptyList()) }
    var pasteQueueLifo by remember { mutableStateOf(false) }
    var swatches by remember { mutableStateOf<List<ColorSwatchItem>>(emptyList()) }
    var cloudUploadConfig by remember { mutableStateOf(CloudUploadConfig()) }
    var studioPrefs by remember { mutableStateOf(StudioAppPreferences()) }

    // Active Studio Editor Sheets
    var activeStudioSheet by remember { mutableStateOf(StudioToolSheet.NONE) }
    var pendingSingleImageTarget by remember { mutableStateOf(StudioToolSheet.ANNOTATE) }
    var pendingMultiImageTarget by remember { mutableStateOf(StudioToolSheet.MULTI_STITCH) }
    var studioBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var studioInitialAnnotations by remember { mutableStateOf<List<AnnotationItem>>(emptyList()) }
    var studioBaseImagePath by remember { mutableStateOf("") }
    var studioMultiFiles by remember { mutableStateOf<List<File>>(emptyList()) }
    var studioVideoUri by remember { mutableStateOf<Uri?>(null) }

    // Screen Capture / Screen Record State
    val isRecordingScreen by ScreenCaptureBridge.isRecording.collectAsState()
    val recordingStartMs by ScreenCaptureBridge.recordingStartMs.collectAsState()
    val captureEvent by ScreenCaptureBridge.lastEvent.collectAsState()
    var recordingElapsedSec by remember { mutableLongStateOf(0L) }
    var pendingCaptureMode by remember { mutableStateOf("screenshot") }
    var pendingCaptureDelayMs by remember { mutableLongStateOf(350L) }
    var pendingRecordAudio by remember { mutableStateOf(true) }
    var entitlement by remember { mutableStateOf(EntitlementSnapshot()) }
    var playerPrefs by remember { mutableStateOf(MobilePlayerPreferences()) }
    var activeItem by remember { mutableStateOf<MediaPosterItem?>(null) }
    var posters by remember { mutableStateOf<List<MediaPosterItem>>(emptyList()) }
    var queueKindFilter by remember { mutableStateOf(MediaQueueKindFilter.ALL) }
    var queueSearchQuery by remember { mutableStateOf("") }
    var includeSubfoldersInScan by remember { mutableStateOf(true) }
    var shuffleDeck by remember { mutableStateOf<List<Int>>(emptyList()) }
    var shuffleCursor by remember { mutableIntStateOf(-1) }
    var sources by remember { mutableStateOf<List<MediaSourceConfig>>(emptyList()) }
    var vocabCards by remember { mutableStateOf<List<VocabCardItem>>(emptyList()) }
    var subtitles by remember { mutableStateOf<List<BilingualSubtitleCue>>(emptyList()) }
    var statusBanner by remember { mutableStateOf("") }
    var storeOffers by remember { mutableStateOf<List<StoreProductOffer>>(emptyList()) }

    var whisperBridgeUrl by remember { mutableStateOf("") }
    var telemetryOptOut by remember { mutableStateOf(false) }
    var translateEndpoint by remember { mutableStateOf("") }
    var translateApiKey by remember { mutableStateOf("") }
    var translateModel by remember { mutableStateOf("qwen2.5:7b") }
    var installedWhisperModels by remember { mutableStateOf<Set<String>>(emptySet()) }
    var modelDownloadPct by remember { mutableStateOf<Pair<String, Int>?>(null) }

    var customSubtitleFont by remember { mutableStateOf<FontFamily?>(null) }
    var customSubtitleFontName by remember { mutableStateOf("") }

    // Hoisted playback state so switching tabs never resets A-B loop, speed, sleep timer, or playback listener
    var isPlaying by remember { mutableStateOf(playerController.exoPlayer.isPlaying) }
    var currentMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var isScrubbing by remember { mutableStateOf(false) }
    var speed by remember { mutableFloatStateOf(1.0f) }
    var preBoostSpeed by remember { mutableFloatStateOf(1.0f) }
    var volumePercent by remember { mutableIntStateOf(100) }
    var lastUnmutedVolume by remember { mutableIntStateOf(100) }
    var enhancePreset by remember { mutableStateOf(VideoEnhancePreset.ORIGINAL) }
    var subtitleMode by remember { mutableStateOf("bilingual") }
    var abLoop by remember { mutableStateOf(AbLoopState()) }
    var screenLocked by remember { mutableStateOf(false) }
    var sleepTimerDeadlineMs by remember { mutableLongStateOf(0L) }
    var sleepRemainingSec by remember { mutableIntStateOf(0) }
    var playbackError by remember { mutableStateOf<String?>(null) }
    var hudText by remember { mutableStateOf("") }

    LaunchedEffect(selectedTab, mediaSubTab) {
        onPlayerScreenActiveChanged(selectedTab == 3 && mediaSubTab == 0)
    }

    LaunchedEffect(isRecordingScreen, recordingStartMs) {
        if (!isRecordingScreen || recordingStartMs <= 0L) {
            recordingElapsedSec = 0L
            return@LaunchedEffect
        }
        while (isRecordingScreen) {
            recordingElapsedSec = ((System.currentTimeMillis() - recordingStartMs) / 1000L).coerceAtLeast(0L)
            delay(500L)
        }
    }

    fun captureSystemClipboardText(silent: Boolean = false) {
        val cm = appContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
        val clip = cm.primaryClip ?: return
        if (clip.itemCount <= 0) return
        val raw = clip.getItemAt(0).coerceToText(appContext)?.toString()?.trim().orEmpty()
        if (raw.isEmpty()) {
            if (!silent) statusBanner = "当前系统剪贴板没有可记录的文本内容"
            return
        }
        val entry = ClipboardStudioEngine.createTextEntry(raw, studioPrefs.clipboardAutoBurnSec)
        val existingIdx = clipboardEntries.indexOfFirst { it.contentHash == entry.contentHash }
        val next = if (existingIdx >= 0) {
            val prev = clipboardEntries[existingIdx]
            listOf(prev.copy(copyCount = prev.copyCount + 1, createdAt = System.currentTimeMillis())) +
                clipboardEntries.filterIndexed { i, _ -> i != existingIdx }
        } else {
            listOf(entry) + clipboardEntries
        }.take(studioPrefs.clipboardMaxItems)
        clipboardEntries = next
        studioRepo.saveClipboardEntries(next)
        if (!silent) statusBanner = "已抓取剪贴板条目${if (entry.isSensitive) "（敏感内容将自动阅后即焚）" else ""}"
    }

    fun addHistoryRecord(item: HistoryRecordItem) {
        val next = listOf(item) + studioHistory.filterNot { it.id == item.id }
        studioHistory = next
        studioRepo.saveHistory(next)
    }

    fun addPinCard(pin: PinCardItem) {
        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.UNLIMITED_PIN, entitlement) && pins.size >= FREE_PIN_LIMIT) {
            statusBanner = "免费版最多置顶 $FREE_PIN_LIMIT 张贴图，升级 Pro 解锁无限贴图与高级分组"
            selectedTab = 4
            return
        }
        val next = listOf(pin) + pins
        pins = next
        studioRepo.savePins(next)
        statusBanner = "已置顶贴图「${pin.title}」（可在「贴图·剪贴」中弹出跨应用悬浮窗）"
    }

    // Offload synchronous startup SharedPreferences / Android Keystore / disk reads off the first Compose frame
    LaunchedEffect(Unit) {
        val loaded = withContext(Dispatchers.IO) {
            StartupAppData(
                entitlement = WhisperAndEntitlementCore.loadEntitlement(prefs, secretStore),
                playerPrefs = PlayerPreferencesStore.load(prefs),
                sources = loadSavedSources(prefs, secretStore),
                vocabCards = loadSavedVocab(prefs),
                whisperBridgeUrl = prefs.getString("whisper_bridge_url", "") ?: "",
                telemetryOptOut = FwptTelemetryService.isOptedOut(prefs),
                translateEndpoint = prefs.getString("translate_endpoint", "") ?: "",
                translateApiKey = loadAndMigrateSecret(prefs, secretStore, "translate_api_key"),
                translateModel = prefs.getString("translate_model", "qwen2.5:7b") ?: "qwen2.5:7b",
                installedModels = WhisperAndEntitlementCore.getInstalledModels(appContext),
                studioHistory = studioRepo.loadHistory(),
                stagingShelf = studioRepo.loadStagingShelf(),
                pins = studioRepo.loadPins(),
                pinGroups = studioRepo.loadPinGroups(),
                clipboardEntries = studioRepo.loadClipboardEntries(),
                swatches = studioRepo.loadSwatches(),
                cloudUploadConfig = studioRepo.loadCloudUploadConfig(),
                studioPrefs = studioRepo.loadStudioPrefs()
            )
        }
        entitlement = loaded.entitlement
        playerPrefs = loaded.playerPrefs
        sources = loaded.sources
        vocabCards = loaded.vocabCards
        whisperBridgeUrl = loaded.whisperBridgeUrl
        telemetryOptOut = loaded.telemetryOptOut
        translateEndpoint = loaded.translateEndpoint
        translateApiKey = loaded.translateApiKey
        translateModel = loaded.translateModel
        installedWhisperModels = loaded.installedModels
        studioHistory = loaded.studioHistory
        stagingShelf = loaded.stagingShelf
        pins = loaded.pins
        pinGroups = loaded.pinGroups
        clipboardEntries = loaded.clipboardEntries
        swatches = loaded.swatches
        cloudUploadConfig = loaded.cloudUploadConfig
        studioPrefs = loaded.studioPrefs
        playerController.applyAudioEqPreset(loaded.playerPrefs.eqPreset)
        playerController.setBackgroundPlaybackEnabled(loaded.playerPrefs.backgroundAudioEnabled)
    }

    // Handle system screenshot / recording completion events from ScreenCaptureService
    LaunchedEffect(captureEvent) {
        val ev = captureEvent ?: return@LaunchedEffect
        ScreenCaptureBridge.consumeEvent()
        when (ev) {
            is ScreenCaptureEvent.ScreenshotReady -> {
                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(ev.filePath) }
                if (bmp != null) {
                    val f = File(ev.filePath)
                    addHistoryRecord(
                        HistoryRecordItem(
                            id = "h_${UUID.randomUUID().toString().take(8)}",
                            kind = HistoryItemKind.SCREENSHOT,
                            title = FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Screen", seq = studioPrefs.filenameSeq),
                            filePath = ev.filePath,
                            baseImagePath = ev.filePath,
                            width = ev.width,
                            height = ev.height,
                            fileSizeBytes = f.length()
                        )
                    )
                    studioBitmap = bmp
                    studioBaseImagePath = ev.filePath
                    studioInitialAnnotations = emptyList()
                    activeStudioSheet = StudioToolSheet.ANNOTATE
                    statusBanner = "截屏完成 (${ev.width}×${ev.height})，已进入 15 项标注与打码工作台"
                }
            }
            is ScreenCaptureEvent.RecordingFinished -> {
                val f = File(ev.filePath)
                addHistoryRecord(
                    HistoryRecordItem(
                        id = "h_${UUID.randomUUID().toString().take(8)}",
                        kind = HistoryItemKind.VIDEO,
                        title = f.name,
                        filePath = ev.filePath,
                        fileSizeBytes = f.length()
                    )
                )
                statusBanner = "高清录屏已保存（${ev.durationMs / 1000}s），可在「历史·中转」分享或转为循环 GIF"
            }
            is ScreenCaptureEvent.Error -> {
                statusBanner = ev.message
            }
        }
    }

    // Auto-dismiss informational (non-error) status banners after 3.5s
    LaunchedEffect(statusBanner) {
        if (statusBanner.isNotBlank()) {
            val isError = statusBanner.contains("失败") ||
                statusBanner.contains("出错") ||
                statusBanner.contains("错误") ||
                statusBanner.contains("未授予") ||
                statusBanner.contains("无效")
            if (!isError) {
                delay(3500L)
                statusBanner = ""
            }
        }
    }

    LaunchedEffect(hudText) {
        if (hudText.isNotEmpty()) {
            delay(1800L)
            hudText = ""
        }
    }

    val billingManager = remember {
        if (BuildConfig.IS_PLAY_STORE) {
            PlayBillingManager(appContext, prefs) { snap, msg ->
                entitlement = snap
                if (msg.isNotBlank()) statusBanner = msg
            }
        } else {
            null
        }
    }

    // Lazy TextToSpeech initialization only when pronunciation is actually tapped
    var ttsEngine by remember { mutableStateOf<TextToSpeech?>(null) }
    var ttsReady by remember { mutableStateOf(false) }
    var pendingSpeakWord by remember { mutableStateOf<String?>(null) }

    fun speakWordLazily(word: String) {
        val existing = ttsEngine
        if (existing != null) {
            if (ttsReady) {
                existing.speak(word, TextToSpeech.QUEUE_FLUSH, null, "pinshot_word")
            } else {
                pendingSpeakWord = word
            }
            return
        }
        pendingSpeakWord = word
        var created: TextToSpeech? = null
        created = TextToSpeech(appContext) { status ->
            if (status == TextToSpeech.SUCCESS) {
                created?.language = Locale.US
                ttsReady = true
                pendingSpeakWord?.let { pending ->
                    pendingSpeakWord = null
                    created?.speak(pending, TextToSpeech.QUEUE_FLUSH, null, "pinshot_word")
                }
            }
        }
        ttsEngine = created
    }

    LaunchedEffect(billingManager) {
        billingManager?.connect { offers -> storeOffers = offers }
    }

    val filteredQueueItems = remember(posters, queueKindFilter, queueSearchQuery) {
        MediaFormatCatalog.filterPosterQueueItems(posters, queueKindFilter, queueSearchQuery)
    }

    val latestInPip by rememberUpdatedState(isInPipMode)
    val latestPlayerPrefs by rememberUpdatedState(playerPrefs)
    val latestActiveItem by rememberUpdatedState(activeItem)
    val latestPosters by rememberUpdatedState(posters)
    val latestFilteredQueue by rememberUpdatedState(filteredQueueItems)
    val latestShuffleDeck by rememberUpdatedState(shuffleDeck)
    val latestShuffleCursor by rememberUpdatedState(shuffleCursor)
    val latestOnVideoSizeChanged by rememberUpdatedState(onVideoSizeChanged)

    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_STOP -> {
                    latestActiveItem?.let { item ->
                        val dur = playerController.exoPlayer.duration
                        if (dur != C.TIME_UNSET && dur > 0L) {
                            PlayerPreferencesStore.saveResumePosition(
                                prefs,
                                item.id,
                                playerController.exoPlayer.currentPosition,
                                dur
                            )
                        }
                    }
                    if (!latestInPip && !latestPlayerPrefs.backgroundAudioEnabled) {
                        playerController.exoPlayer.pause()
                    }
                }
                Lifecycle.Event.ON_RESUME -> {
                    if (BuildConfig.IS_PLAY_STORE) {
                        billingManager?.restorePurchases(silent = true)
                    }
                    if (studioPrefs.autoCaptureClipboardOnResume) {
                        captureSystemClipboardText(silent = true)
                    }
                }
                else -> Unit
            }
        }
        lifecycleOwner?.lifecycle?.addObserver(observer)
        onDispose {
            lifecycleOwner?.lifecycle?.removeObserver(observer)
        }
    }

    LaunchedEffect(playerPrefs.keepScreenOn, playerPrefs.orientationMode) {
        activity?.window?.let { win ->
            if (playerPrefs.keepScreenOn) {
                win.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                win.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        }
        activity?.requestedOrientation = when (playerPrefs.orientationMode) {
            MobileOrientationMode.AUTO -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            MobileOrientationMode.LANDSCAPE -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            MobileOrientationMode.PORTRAIT -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        }
    }

    LaunchedEffect(playerPrefs.backgroundAudioEnabled) {
        playerController.setBackgroundPlaybackEnabled(playerPrefs.backgroundAudioEnabled)
    }

    fun updatePrefs(next: MobilePlayerPreferences) {
        playerPrefs = next
        PlayerPreferencesStore.save(prefs, next)
        playerController.applyAudioEqPreset(next.eqPreset)
        playerController.setBackgroundPlaybackEnabled(next.backgroundAudioEnabled)
    }

    fun setSleepTimerMinutes(minutes: Int) {
        sleepTimerDeadlineMs = if (minutes > 0) System.currentTimeMillis() + minutes * 60_000L else 0L
        if (minutes <= 0) sleepRemainingSec = 0
        updatePrefs(playerPrefs.copy(sleepTimerMinutes = minutes))
    }

    // Hoisted sleep timer countdown survives tab switching
    LaunchedEffect(sleepTimerDeadlineMs) {
        if (sleepTimerDeadlineMs <= 0L) {
            sleepRemainingSec = 0
            return@LaunchedEffect
        }
        while (true) {
            val remMs = sleepTimerDeadlineMs - System.currentTimeMillis()
            if (remMs <= 0L) {
                sleepRemainingSec = 0
                sleepTimerDeadlineMs = 0L
                playerController.exoPlayer.pause()
                hudText = "睡眠定时已到，已自动暂停"
                statusBanner = "睡眠定时已到，已自动暂停"
                updatePrefs(latestPlayerPrefs.copy(sleepTimerMinutes = 0))
                break
            }
            sleepRemainingSec = ((remMs + 999L) / 1000L).toInt()
            delay(1000L)
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching {
                latestActiveItem?.let { item ->
                    val dur = playerController.exoPlayer.duration
                    if (dur != C.TIME_UNSET && dur > 0L) {
                        PlayerPreferencesStore.saveResumePosition(
                            prefs,
                            item.id,
                            playerController.exoPlayer.currentPosition,
                            dur
                        )
                    }
                }
            }
            runCatching { billingManager?.endConnection() }
            runCatching { ttsEngine?.stop() }
            runCatching { ttsEngine?.shutdown() }
            ttsEngine = null
            runCatching { playerController.release() }
        }
    }

    fun openMedia(item: MediaPosterItem, switchToPlayerTab: Boolean = true) {
        activeItem?.let { prev ->
            val dur = playerController.exoPlayer.duration
            if (dur != C.TIME_UNSET && dur > 0L) {
                PlayerPreferencesStore.saveResumePosition(
                    prefs,
                    prev.id,
                    playerController.exoPlayer.currentPosition,
                    dur
                )
            }
        }
        activeItem = item
        playbackError = null
        subtitles = emptyList()
        abLoop = AbLoopState()
        val resumeMs = if (playerPrefs.autoResume) {
            PlayerPreferencesStore.getResumePosition(prefs, item.id)
        } else {
            0L
        }
        val startMs = if (resumeMs > 5_000L) resumeMs else playerPrefs.skipIntroSec * 1000L
        currentMs = startMs
        playerController.playItem(item, startMs)
        playerController.setPlaybackSpeed(speed, playerPrefs.preservePitch)
        playerController.applyAudioEqPreset(playerPrefs.eqPreset)
        if (resumeMs > 5_000L) {
            statusBanner = "已从 ${SubtitleStudyEngine.formatMsToClock(resumeMs)} 断点续播"
        } else if (playerPrefs.skipIntroSec > 0) {
            statusBanner = "已自动跳过片头 ${playerPrefs.skipIntroSec} 秒"
        }
        if (switchToPlayerTab) {
            selectedTab = 3
            mediaSubTab = 0
        }
    }

    fun retryCurrentPlayback() {
        val item = activeItem ?: return
        playbackError = null
        playerController.playItem(item, currentMs.coerceAtLeast(0L))
        playerController.setPlaybackSpeed(speed, playerPrefs.preservePitch)
        playerController.applyAudioEqPreset(playerPrefs.eqPreset)
        hudText = "正在重试播放..."
    }

    fun reshuffleActiveQueue() {
        val queue = latestFilteredQueue.ifEmpty { latestPosters }
        if (queue.isEmpty()) {
            statusBanner = "当前播放队列为空，请先打开文件夹或媒体文件"
            return
        }
        val curIdx = queue.indexOfFirst { it.id == latestActiveItem?.id }.takeIf { it >= 0 } ?: 0
        shuffleDeck = MediaFormatCatalog.buildShuffledOrder(queue.size, anchorIndex = curIdx)
        shuffleCursor = 0
        hudText = "已重新洗牌 (${queue.size} 首)"
        statusBanner = "已重新洗牌播放队列，共 ${queue.size} 个音视频"
    }

    fun playAdjacentTrack(direction: Int, switchToPlayerTab: Boolean = false, manualSkip: Boolean = true) {
        val queue = latestFilteredQueue.ifEmpty { latestPosters }
        if (queue.isEmpty()) {
            statusBanner = "播放队列为空，请先点击「打开文件夹」或扫描本机片源"
            return
        }
        val curIdx = queue.indexOfFirst { it.id == latestActiveItem?.id }.takeIf { it >= 0 } ?: 0
        val step = MediaFormatCatalog.stepQueueIndex(
            currentIndex = curIdx,
            queueSize = queue.size,
            repeatMode = MediaRepeatMode.fromMobileRepeatMode(latestPlayerPrefs.repeatMode),
            direction = direction,
            shuffleDeck = latestShuffleDeck,
            shuffleCursor = latestShuffleCursor,
            manualSkip = manualSkip
        )
        shuffleDeck = step.shuffleDeck
        shuffleCursor = step.shuffleCursor
        val nextIdx = step.nextIndex
        if (nextIdx == null) {
            playerController.exoPlayer.pause()
            hudText = "顺序播放已完成"
            statusBanner = "已到达播放列表末尾"
        } else {
            openMedia(queue[nextIdx], switchToPlayerTab = switchToPlayerTab)
        }
    }

    // Hoisted Player.Listener: keeps auto-next, video size, and playback error handling active across all tabs
    DisposableEffect(playerController) {
        val player = playerController.exoPlayer
        val listener = object : Player.Listener {
            override fun onIsPlayingChanged(playing: Boolean) {
                isPlaying = playing
                if (playing) playbackError = null
                currentMs = player.currentPosition.coerceAtLeast(0L)
                val rawDur = player.duration
                if (rawDur != C.TIME_UNSET && rawDur > 0L) durationMs = rawDur
            }

            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.width > 0 && videoSize.height > 0) {
                    latestOnVideoSizeChanged(videoSize.width, videoSize.height)
                }
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int
            ) {
                if (!isScrubbing) {
                    currentMs = newPosition.positionMs.coerceAtLeast(0L)
                }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                val rawDur = player.duration
                if (rawDur != C.TIME_UNSET && rawDur > 0L) durationMs = rawDur
                if (!isScrubbing) currentMs = player.currentPosition.coerceAtLeast(0L)
                if (playbackState == Player.STATE_READY) {
                    playbackError = null
                } else if (playbackState == Player.STATE_ENDED) {
                    val curPrefs = latestPlayerPrefs
                    if (curPrefs.sleepTimerMinutes == -1) {
                        updatePrefs(curPrefs.copy(sleepTimerMinutes = 0))
                        hudText = "本曲 / 本集已播完，已定时暂停"
                        statusBanner = "本曲 / 本集已播完，已定时暂停"
                    } else if (curPrefs.repeatMode == MobileRepeatMode.ONE) {
                        player.seekTo(curPrefs.skipIntroSec * 1000L)
                        player.play()
                    } else if (
                        (curPrefs.autoPlayNext ||
                            curPrefs.repeatMode == MobileRepeatMode.LIST ||
                            curPrefs.repeatMode == MobileRepeatMode.SHUFFLE) &&
                        latestPosters.isNotEmpty()
                    ) {
                        playAdjacentTrack(1, switchToPlayerTab = false, manualSkip = false)
                    }
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                isPlaying = false
                val detail = error.localizedMessage?.takeIf { it.isNotBlank() } ?: error.errorCodeName
                playbackError = "播放失败：$detail"
                statusBanner = "播放出错：$detail"
            }
        }
        player.addListener(listener)
        onDispose { player.removeListener(listener) }
    }

    // Hoisted A-B loop & skip-outro polling: continues running even when user visits other tabs
    LaunchedEffect(playerController, isPlaying, abLoop, playerPrefs.skipOutroSec) {
        if (!isPlaying) return@LaunchedEffect
        val player = playerController.exoPlayer
        var outroSkippedForItemId: String? = null
        while (isPlaying) {
            val pos = player.currentPosition.coerceAtLeast(0L)
            if (!isScrubbing) currentMs = pos
            val rawDur = player.duration
            if (rawDur != C.TIME_UNSET && rawDur > 0L) durationMs = rawDur
            val curPrefs = latestPlayerPrefs
            val curItemId = latestActiveItem?.id
            if (curPrefs.skipOutroSec > 0 && durationMs > (curPrefs.skipIntroSec + curPrefs.skipOutroSec + 10) * 1000L) {
                if (pos >= durationMs - curPrefs.skipOutroSec * 1000L && outroSkippedForItemId != curItemId) {
                    outroSkippedForItemId = curItemId
                    if (latestPosters.size > 1) {
                        hudText = "已自动跳过片尾 (${curPrefs.skipOutroSec}s)"
                        playAdjacentTrack(1, switchToPlayerTab = false)
                    } else {
                        player.pause()
                        hudText = "已到达片尾并暂停"
                    }
                }
            }
            if (abLoop.enabled && abLoop.startMs >= 0L && abLoop.endMs > abLoop.startMs) {
                if (pos >= abLoop.endMs) {
                    if (abLoop.shadowingPauseMs > 0L) {
                        player.pause()
                        delay(abLoop.shadowingPauseMs)
                        player.seekTo(abLoop.startMs)
                        player.play()
                    } else {
                        player.seekTo(abLoop.startMs)
                    }
                    abLoop = abLoop.copy(repeatCount = abLoop.repeatCount + 1)
                }
            }
            delay(200L)
        }
    }

    fun runLocalDeviceMediaScan() {
        scope.launch {
            statusBanner = "正在扫描本机视频与无损音乐..."
            val localItems = MediaSourceClient.scanLocalDeviceMedia(appContext)
            posters = (localItems + posters.filterNot { it.sourceId == "local" })
            statusBanner = if (localItems.isEmpty()) {
                "未扫描到本机媒体库文件，可点击「打开」直接选择文件"
            } else {
                "已索引本机 ${localItems.size} 个音视频文件"
            }
        }
    }

    val mediaPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { grants ->
        if (grants.values.any { it }) {
            runLocalDeviceMediaScan()
        } else {
            statusBanner = "未授予本机音视频读取权限，请在系统设置中授权，或点击「打开」手动选择文件"
        }
    }

    fun requestPermissionsAndScanLocalMedia() {
        val perms = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            arrayOf(Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_AUDIO)
        } else {
            arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
        }
        val hasAny = perms.any {
            ContextCompat.checkSelfPermission(appContext, it) == PackageManager.PERMISSION_GRANTED
        }
        if (hasAny) {
            runLocalDeviceMediaScan()
        } else {
            mediaPermissionLauncher.launch(perms)
        }
    }

    LaunchedEffect(initialMediaUri) {
        if (initialMediaUri != null) {
            val fname = queryUriDisplayName(appContext, initialMediaUri)
                ?: MediaFormatCatalog.extractFileName(initialMediaUri.toString()).ifEmpty { "本地音视频.mp4" }
            val parsed = MediaFormatCatalog.parseMediaFilename(fname)
            openMedia(
                MediaPosterItem(
                    id = "intent_${System.currentTimeMillis()}",
                    sourceId = "local",
                    sourceKind = MediaSourceKind.LOCAL_DEVICE,
                    title = parsed.cleanTitle,
                    mediaType = parsed.mediaType,
                    assetKind = MediaFormatCatalog.classifyAssetKind(fname).let {
                        if (it == MediaAssetKind.UNKNOWN) MediaAssetKind.VIDEO else it
                    },
                    playUri = initialMediaUri.toString(),
                    fileName = fname,
                    extension = MediaFormatCatalog.extractExtension(fname).ifEmpty { "mp4" },
                    resolution = parsed.resolution,
                    hdrTag = parsed.hdrTag,
                    audioTag = parsed.audioTag
                )
            )
        }
    }

    val mediaPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val fname = queryUriDisplayName(appContext, uri)
                ?: MediaFormatCatalog.extractFileName(uri.lastPathSegment ?: uri.toString()).ifEmpty { "local_media.mkv" }
            val parsed = MediaFormatCatalog.parseMediaFilename(fname)
            val pickedItem = MediaPosterItem(
                id = "pick_${uri.toString().hashCode()}",
                sourceId = "local",
                sourceKind = MediaSourceKind.LOCAL_DEVICE,
                title = parsed.cleanTitle,
                mediaType = parsed.mediaType,
                assetKind = MediaFormatCatalog.classifyAssetKind(fname).let {
                    if (it == MediaAssetKind.UNKNOWN) MediaAssetKind.VIDEO else it
                },
                playUri = uri.toString(),
                fileName = fname,
                extension = MediaFormatCatalog.extractExtension(fname).ifEmpty { "mp4" },
                resolution = parsed.resolution,
                hdrTag = parsed.hdrTag,
                audioTag = parsed.audioTag
            )
            if (posters.none { it.id == pickedItem.id }) {
                val merged = listOf(pickedItem) + posters
                posters = merged
                shuffleDeck = MediaFormatCatalog.buildShuffledOrder(merged.size, anchorIndex = 0)
                shuffleCursor = 0
            }
            openMedia(pickedItem)
        }
    }

    val mediaFolderTreeLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { treeUri ->
        if (treeUri != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(treeUri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            scope.launch {
                statusBanner = "正在递归扫描文件夹内的音频与视频..."
                val folderEntries = MediaSourceClient.scanDocumentTreeMediaRecursive(
                    context = appContext,
                    treeUri = treeUri,
                    recursive = includeSubfoldersInScan
                )
                if (folderEntries.isEmpty()) {
                    statusBanner = "所选文件夹内未找到受支持的音频或视频文件"
                } else {
                    val folderPosters = folderEntries.map { it.toMediaPosterItem() }
                    val merged = folderPosters + posters.filterNot { it.sourceId == "folder_local" }
                    posters = merged
                    queueKindFilter = MediaQueueKindFilter.ALL
                    queueSearchQuery = ""
                    shuffleDeck = MediaFormatCatalog.buildShuffledOrder(folderPosters.size, anchorIndex = 0)
                    shuffleCursor = 0
                    openMedia(folderPosters.first(), switchToPlayerTab = true)
                    statusBanner = "已从文件夹载入 ${folderPosters.size} 个音视频（支持列表循环 / 单曲循环 / 随机播放 / 顺序播放）"
                }
            }
        }
    }

    val subtitlePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                val res = withContext(Dispatchers.IO) {
                    runCatching {
                        val displayName = queryUriDisplayName(appContext, uri) ?: uri.lastPathSegment ?: "sub.srt"
                        val text = readBoundedUriText(appContext, uri, maxBytes = 4 * 1024 * 1024)
                        val ext = MediaFormatCatalog.extractExtension(displayName).ifEmpty { "srt" }
                        SubtitleStudyEngine.parseSubtitleText(text, ext)
                    }
                }
                res.onSuccess { cues ->
                    subtitles = cues
                    statusBanner = "已挂载 ${cues.size} 条双语字幕 / LRC 歌词"
                }.onFailure {
                    statusBanner = "字幕读取失败：${it.message}"
                }
            }
        }
    }

    LaunchedEffect(initialImageUri, initialPdfUri, startStandaloneViewer) {
        if (startStandaloneViewer || initialImageUri != null || initialPdfUri != null) {
            showDocScannerHub = false
            docScannerStandaloneMode = false
            selectedTab = 1
            standalonePhotoViewerMode = true
            statusBanner = if (initialPdfUri != null) {
                "已进入独立极速看图 · PDF 文档阅读模式"
            } else if (initialImageUri != null) {
                "已进入独立极速看图模式"
            } else {
                ""
            }
        }
    }

    LaunchedEffect(startDocScanner, docScannerLaunchTick) {
        if (startDocScanner || docScannerLaunchTick > 0) {
            docScannerInitialTab = 0
            docScannerStandaloneMode = true
            showDocScannerHub = true
        }
    }

    LaunchedEffect(incomingSharedTick) {
        if (incomingSharedTick > 0 && incomingSharedUris.isNotEmpty()) {
            showSharedQuickRouteDialog = true
        }
    }

    LaunchedEffect(quickCaptureHubTick) {
        if (quickCaptureHubTick > 0) {
            showQuickCaptureHubDialog = true
        }
    }

    val mediaProjectionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { res ->
        val data = res.data
        if (res.resultCode == Activity.RESULT_OK && data != null) {
            if (pendingCaptureMode == "record") {
                ScreenCaptureService.startRecording(appContext, res.resultCode, data, pendingRecordAudio)
                statusBanner = "已启动全屏高清录屏，可切到任意应用并在通知栏或工作台一键停止"
            } else {
                ScreenCaptureService.startScreenshot(appContext, res.resultCode, data, pendingCaptureDelayMs)
                statusBanner = if (pendingCaptureDelayMs > 1000L) "延时截屏倒计时中，请切换到目标画面…" else "正在捕获屏幕…"
            }
        } else {
            statusBanner = "已取消系统屏幕捕获授权"
        }
    }

    val recordAudioPermLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        pendingRecordAudio = granted
        val mgr = appContext.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        mediaProjectionLauncher.launch(mgr.createScreenCaptureIntent())
    }

    val studioSingleImagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            scope.launch {
                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, uri) }
                if (bmp == null) {
                    statusBanner = "读取所选图片失败，请选择标准图片格式"
                } else {
                    val saved = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(bmp, "import") }
                    studioBitmap = bmp
                    studioBaseImagePath = saved.absolutePath
                    studioInitialAnnotations = emptyList()
                    activeStudioSheet = pendingSingleImageTarget
                }
            }
        }
    }

    val studioMultiImagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        if (uris.isNotEmpty()) {
            scope.launch {
                val files = withContext(Dispatchers.IO) {
                    uris.take(30).mapNotNull { u ->
                        val b = StudioBitmapEngine.loadBitmapFromUri(appContext, u, 2000) ?: return@mapNotNull null
                        val f = studioRepo.writeBitmapFile(b, "multi")
                        b.recycle()
                        f
                    }
                }
                if (files.isEmpty()) {
                    statusBanner = "未能载入所选图片"
                } else {
                    studioMultiFiles = files
                    activeStudioSheet = pendingMultiImageTarget
                }
            }
        }
    }

    val studioVideoForGifPicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            studioVideoUri = uri
            activeStudioSheet = StudioToolSheet.VIDEO_TO_GIF
        }
    }

    val fontPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, entitlement)) {
                statusBanner = "外挂字体渲染为 Pro 专业版功能，请前往「设置·Pro」开启体验或升级"
                selectedTab = 4
                return@rememberLauncherForActivityResult
            }
            scope.launch {
                val res = withContext(Dispatchers.IO) {
                    playerController.loadExternalSubtitleFont(uri)
                }
                res.onSuccess { (label, family) ->
                    customSubtitleFontName = label
                    customSubtitleFont = family
                    statusBanner = "已加载外挂字体：$label"
                }.onFailure {
                    statusBanner = "字体加载失败：${it.message}"
                }
            }
        }
    }

    MaterialTheme(colorScheme = PinShotDarkPalette) {
        Box(modifier = Modifier.fillMaxSize()) {
        Scaffold(
            bottomBar = {
                if (!isInPipMode && !(standalonePhotoViewerMode && selectedTab == 1)) {
                    val navItemColors = NavigationBarItemDefaults.colors(
                        selectedIconColor = PinShotColors.BrandText,
                        selectedTextColor = PinShotColors.BrandText,
                        indicatorColor = PinShotColors.BrandSoft,
                        unselectedIconColor = PinShotColors.TextMuted,
                        unselectedTextColor = PinShotColors.TextMuted
                    )
                    NavigationBar(
                        containerColor = PinShotColors.NavBar,
                        tonalElevation = 0.dp
                    ) {
                        NavigationBarItem(
                            selected = selectedTab == 0,
                            onClick = { selectedTab = 0 },
                            colors = navItemColors,
                            icon = { Icon(Icons.Default.Edit, contentDescription = "工作台") },
                            label = { Text("工作台", fontSize = 10.5.sp) }
                        )
                        NavigationBarItem(
                            selected = selectedTab == 1,
                            onClick = { selectedTab = 1 },
                            colors = navItemColors,
                            icon = { Icon(Icons.Default.Image, contentDescription = "极速看图") },
                            label = { Text("极速看图", fontSize = 10.5.sp) }
                        )
                        NavigationBarItem(
                            selected = selectedTab == 2,
                            onClick = { selectedTab = 2 },
                            colors = navItemColors,
                            icon = { Icon(Icons.Default.PushPin, contentDescription = "贴图历史") },
                            label = { Text("贴图历史", fontSize = 10.5.sp) }
                        )
                        NavigationBarItem(
                            selected = selectedTab == 3,
                            onClick = { selectedTab = 3 },
                            colors = navItemColors,
                            icon = { Icon(Icons.Default.PlayArrow, contentDescription = "全能影音") },
                            label = { Text("全能影音", fontSize = 10.5.sp) }
                        )
                        NavigationBarItem(
                            selected = selectedTab == 4,
                            onClick = { selectedTab = 4 },
                            colors = navItemColors,
                            icon = { Icon(Icons.Default.Settings, contentDescription = "设置 Pro") },
                            label = { Text("设置/Pro", fontSize = 10.5.sp) }
                        )
                    }
                }
            }
        ) { innerPadding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(PinShotColors.Canvas)
                    .padding(innerPadding)
            ) {
                if (statusBanner.isNotBlank() && !isInPipMode) {
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        shape = RoundedCornerShape(10.dp),
                        color = PinShotColors.BrandSoft,
                        border = BorderStroke(1.dp, PinShotColors.BrandRing)
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = statusBanner,
                                color = PinShotColors.BrandText,
                                fontSize = 12.sp,
                                modifier = Modifier.weight(1f),
                                maxLines = 2
                            )
                            IconButton(
                                onClick = { statusBanner = "" },
                                modifier = Modifier.size(32.dp)
                            ) {
                                Icon(
                                    Icons.Default.Close,
                                    contentDescription = "关闭提示",
                                    tint = PinShotColors.BrandText,
                                    modifier = Modifier.size(16.dp)
                                )
                            }
                        }
                    }
                }

                when (selectedTab) {
                    0 -> StudioLaunchpadTabScreen(
                        entitlement = entitlement,
                        isRecordingScreen = isRecordingScreen,
                        recordingElapsedSec = recordingElapsedSec,
                        recentHistory = studioHistory,
                        swatches = swatches,
                        pinCount = pins.size,
                        clipboardCount = clipboardEntries.size,
                        shelfCount = stagingShelf.size,
                        onRequestScreenCapture = { delayMs ->
                            pendingCaptureMode = "screenshot"
                            pendingCaptureDelayMs = delayMs
                            val mgr = appContext.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                            mediaProjectionLauncher.launch(mgr.createScreenCaptureIntent())
                        },
                        onToggleScreenRecord = { withAudio ->
                            if (isRecordingScreen) {
                                ScreenCaptureService.stopRecording(appContext)
                            } else if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.SCREEN_RECORD, entitlement)) {
                                statusBanner = "高清系统录屏为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                pendingCaptureMode = "record"
                                pendingRecordAudio = withAudio
                                if (withAudio && ContextCompat.checkSelfPermission(appContext, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                                    recordAudioPermLauncher.launch(Manifest.permission.RECORD_AUDIO)
                                } else {
                                    val mgr = appContext.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                                    mediaProjectionLauncher.launch(mgr.createScreenCaptureIntent())
                                }
                            }
                        },
                        onPickImageForTool = { tool ->
                            if (tool == StudioToolSheet.OCR_TRANSLATE && !WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                                statusBanner = "端侧离线识字与智能脱敏为 Pro 专业版功能（手动马赛克与模糊永久免费）"
                                selectedTab = 4
                            } else {
                                pendingSingleImageTarget = tool
                                studioSingleImagePicker.launch("image/*")
                            }
                        },
                        onOpenMultiImageTool = { tool ->
                            if (tool == StudioToolSheet.SCROLL_STITCH && !WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.LONG_SCREENSHOT, entitlement)) {
                                statusBanner = "滚动长图智能拼接为 Pro 专业版功能"
                                selectedTab = 4
                            } else if (tool == StudioToolSheet.SOP_BUILDER && !WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.GUIDE_EXPORT, entitlement)) {
                                statusBanner = "图文 SOP 操作手册导出为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                pendingMultiImageTarget = tool
                                studioMultiImagePicker.launch("image/*")
                            }
                        },
                        onOpenTeleprompter = { activeStudioSheet = StudioToolSheet.TELEPROMPTER },
                        onOpenVideoToGif = {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.SCREEN_RECORD, entitlement)) {
                                statusBanner = "视频转循环 GIF89a 为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                studioVideoForGifPicker.launch("video/*")
                            }
                        },
                        onOpenHistoryItemInEditor = { item, photoMode ->
                            scope.launch {
                                val srcPath = item.baseImagePath.ifBlank { item.filePath }
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(srcPath) }
                                if (bmp != null) {
                                    studioBitmap = bmp
                                    studioBaseImagePath = srcPath
                                    studioInitialAnnotations = AnnotationItem.listFromJson(item.annotationsJson)
                                    activeStudioSheet = if (photoMode) StudioToolSheet.PHOTO_EDITOR else StudioToolSheet.ANNOTATE
                                } else {
                                    statusBanner = "无法打开该历史作品文件"
                                }
                            }
                        },
                        onCopyText = { label, text ->
                            copyTextToClipboard(context, label, text)
                            statusBanner = "已复制 $label"
                        },
                        onClearSwatches = {
                            swatches = emptyList()
                            studioRepo.saveSwatches(emptyList())
                            statusBanner = "已清空取色板"
                        },
                        onJumpTab = { selectedTab = it },
                        onOpenDocScanner = { subTab ->
                            docScannerInitialTab = subTab
                            docScannerStandaloneMode = false
                            showDocScannerHub = true
                        }
                    )

                    1 -> PhotoViewerScreen(
                        studioRepo = studioRepo,
                        standaloneMode = standalonePhotoViewerMode,
                        initialUri = initialPdfUri ?: initialImageUri,
                        initialIsPdf = initialPdfUri != null,
                        onExitStandaloneToMain = {
                            standalonePhotoViewerMode = false
                            selectedTab = 0
                        },
                        onOpenInAnnotateStudio = { bmp, path ->
                            studioBitmap = bmp
                            studioBaseImagePath = path
                            studioInitialAnnotations = emptyList()
                            activeStudioSheet = StudioToolSheet.ANNOTATE
                        },
                        onOpenInProPhotoEditor = { bmp, path ->
                            studioBitmap = bmp
                            studioBaseImagePath = path
                            studioInitialAnnotations = emptyList()
                            activeStudioSheet = StudioToolSheet.PHOTO_EDITOR
                        },
                        onOpenOcrTool = { bmp ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                                statusBanner = "端侧离线识字为 Pro 专业版功能"; standalonePhotoViewerMode = false; selectedTab = 4
                            } else {
                                studioBitmap = bmp
                                activeStudioSheet = StudioToolSheet.OCR_TRANSLATE
                            }
                        },
                        onOpenQrTool = { bmp ->
                            studioBitmap = bmp
                            activeStudioSheet = StudioToolSheet.QR_SCANNER
                        },
                        onOpenSplitCompare = { files ->
                            studioMultiFiles = files
                            activeStudioSheet = StudioToolSheet.SPLIT_COMPARE
                        },
                        onCopyText = { label, text ->
                            copyTextToClipboard(context, label, text)
                            statusBanner = "已复制 $label"
                        },
                        onNotify = { statusBanner = it }
                    )

                    2 -> Column(modifier = Modifier.fillMaxSize()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(PinShotColors.Card)
                                .padding(horizontal = 12.dp, vertical = 6.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            FilterChip(
                                selected = pinsHistorySubTab == 0,
                                onClick = { pinsHistorySubTab = 0 },
                                label = { Text("贴图与剪贴板 (${pins.size}/${clipboardEntries.size})", fontSize = 12.sp) }
                            )
                            FilterChip(
                                selected = pinsHistorySubTab == 1,
                                onClick = { pinsHistorySubTab = 1 },
                                label = { Text("历史与中转 (${studioHistory.size}/${stagingShelf.size})", fontSize = 12.sp) }
                            )
                        }
                        if (pinsHistorySubTab == 0) {
                            PinsAndClipboardTabScreen(
                        entitlement = entitlement,
                        pins = pins,
                        pinGroups = pinGroups,
                        clipboardEntries = clipboardEntries,
                        pasteQueue = pasteQueue,
                        pasteQueueLifo = pasteQueueLifo,
                        cloudConfig = cloudUploadConfig,
                        onCreatePinFromClipboard = {
                            val cm = appContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            val raw = cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(appContext)?.toString()?.trim().orEmpty()
                            if (raw.isBlank()) {
                                statusBanner = "系统剪贴板暂无文字内容，可先复制文本或点「+ 文字贴图」"
                            } else {
                                addPinCard(PinCardItem("pin_${UUID.randomUUID().toString().take(8)}", raw.take(18), isTextCard = true, cardText = raw))
                            }
                        },
                        onCreateTextPin = { title, body ->
                            addPinCard(PinCardItem("pin_${UUID.randomUUID().toString().take(8)}", title, isTextCard = true, cardText = body))
                        },
                        onUpdatePin = { updated ->
                            val next = pins.map { if (it.id == updated.id) updated else it }
                            pins = next
                            studioRepo.savePins(next)
                        },
                        onDeletePin = { id ->
                            val next = pins.filterNot { it.id == id }
                            pins = next
                            studioRepo.savePins(next)
                        },
                        onCreateGroup = { name ->
                            val g = PinGroupItem("grp_${UUID.randomUUID().toString().take(6)}", name, true)
                            val next = pinGroups + g
                            pinGroups = next
                            studioRepo.savePinGroups(next)
                            statusBanner = "已新建贴图分组「$name」"
                        },
                        onToggleGroupVisible = { gid ->
                            val next = pinGroups.map { if (it.id == gid) it.copy(visible = !it.visible) else it }
                            pinGroups = next
                            studioRepo.savePinGroups(next)
                        },
                        onReAnnotatePin = { pin ->
                            scope.launch {
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(pin.imagePath) }
                                if (bmp != null) {
                                    studioBitmap = bmp; studioBaseImagePath = pin.imagePath; studioInitialAnnotations = emptyList()
                                    activeStudioSheet = StudioToolSheet.ANNOTATE
                                }
                            }
                        },
                        onOcrPin = { pin ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                                statusBanner = "贴图离线识字为 Pro 专业版功能"; selectedTab = 4
                            } else {
                                scope.launch {
                                    val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(pin.imagePath) }
                                    if (bmp != null) { studioBitmap = bmp; activeStudioSheet = StudioToolSheet.OCR_TRANSLATE }
                                }
                            }
                        },
                        onQrPin = { pin ->
                            scope.launch {
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(pin.imagePath) }
                                if (bmp != null) { studioBitmap = bmp; activeStudioSheet = StudioToolSheet.QR_SCANNER }
                            }
                        },
                        onAddManualSnippet = { raw ->
                            val expanded = ClipboardStudioEngine.expandSnippetVariables(raw)
                            val entry = ClipboardStudioEngine.createTextEntry(expanded, studioPrefs.clipboardAutoBurnSec).copy(pinned = true)
                            val next = listOf(entry) + clipboardEntries
                            clipboardEntries = next
                            studioRepo.saveClipboardEntries(next)
                            statusBanner = "已保存常用片段并展开变量"
                        },
                        onSyncSystemClipboard = { captureSystemClipboardText(silent = false) },
                        onCopyClipboardEntry = { e ->
                            copyTextToClipboard(context, "PinShot 剪贴板", e.textContent)
                            statusBanner = "已复制到系统剪贴板"
                        },
                        onTransformAndCopy = { e, mode ->
                            ClipboardStudioEngine.transformText(e.textContent, mode)
                                .onSuccess { res ->
                                    copyTextToClipboard(context, mode.label, res)
                                    statusBanner = "已完成「${mode.label}」并复制到剪贴板"
                                }
                                .onFailure { err -> statusBanner = "转换失败：${err.message}" }
                        },
                        onToggleClipboardPinned = { id ->
                            val next = clipboardEntries.map { if (it.id == id) it.copy(pinned = !it.pinned) else it }
                                .sortedByDescending { it.pinned }
                            clipboardEntries = next
                            studioRepo.saveClipboardEntries(next)
                        },
                        onDeleteClipboardEntry = { id ->
                            val next = clipboardEntries.filterNot { it.id == id }
                            clipboardEntries = next
                            studioRepo.saveClipboardEntries(next)
                        },
                        onClearClipboard = {
                            clipboardEntries = emptyList()
                            studioRepo.saveClipboardEntries(emptyList())
                            statusBanner = "已清空剪贴板历史"
                        },
                        onEnqueueClipboard = { e ->
                            pasteQueue = pasteQueue + e
                            statusBanner = "已加入粘贴队列（当前 ${pasteQueue.size} 条）"
                        },
                        onPopPasteQueue = {
                            if (pasteQueue.isNotEmpty()) {
                                val popped = if (pasteQueueLifo) pasteQueue.last() else pasteQueue.first()
                                pasteQueue = if (pasteQueueLifo) pasteQueue.dropLast(1) else pasteQueue.drop(1)
                                copyTextToClipboard(context, "粘贴队列", popped.textContent)
                                statusBanner = "已弹出下一条到剪贴板（剩余 ${pasteQueue.size} 条）"
                            }
                        },
                        onToggleQueueLifo = { pasteQueueLifo = !pasteQueueLifo },
                        onClearPasteQueue = { pasteQueue = emptyList() },
                        onMergeCopySelected = { items ->
                            val merged = items.joinToString("\n") { it.textContent }
                            copyTextToClipboard(context, "合并文本", merged)
                            statusBanner = "已合并复制 ${items.size} 条剪贴板内容"
                        },
                        onMergedPulledEntries = { pulled ->
                            val existingHashes = clipboardEntries.map { it.contentHash }.toSet()
                            val added = pulled.filterNot { it.contentHash in existingHashes }
                            val next = (added + clipboardEntries).take(studioPrefs.clipboardMaxItems)
                            clipboardEntries = next
                            studioRepo.saveClipboardEntries(next)
                        },
                        onOpenTeleprompter = { activeStudioSheet = StudioToolSheet.TELEPROMPTER },
                        onRequirePro = { msg -> statusBanner = msg; selectedTab = 4 },
                        onNotify = { statusBanner = it }
                    )
                        } else {
                            HistoryAndShelfTabScreen(
                        entitlement = entitlement,
                        history = studioHistory,
                        stagingShelf = stagingShelf,
                        onReEditHistory = { item ->
                            scope.launch {
                                val srcPath = item.baseImagePath.ifBlank { item.filePath }
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(srcPath) }
                                if (bmp != null) {
                                    studioBitmap = bmp; studioBaseImagePath = srcPath
                                    studioInitialAnnotations = AnnotationItem.listFromJson(item.annotationsJson)
                                    activeStudioSheet = StudioToolSheet.ANNOTATE
                                }
                            }
                        },
                        onOpenPhotoEditorHistory = { item ->
                            scope.launch {
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(item.filePath) }
                                if (bmp != null) { studioBitmap = bmp; activeStudioSheet = StudioToolSheet.PHOTO_EDITOR }
                            }
                        },
                        onToggleStarred = { id ->
                            val next = studioHistory.map { if (it.id == id) it.copy(starred = !it.starred) else it }
                            studioHistory = next; studioRepo.saveHistory(next)
                        },
                        onRenameHistory = { id, newTitle ->
                            val next = studioHistory.map { if (it.id == id) it.copy(title = newTitle) else it }
                            studioHistory = next; studioRepo.saveHistory(next)
                        },
                        onDeleteHistoryBatch = { ids ->
                            val next = studioHistory.filterNot { it.id in ids }
                            studioHistory = next; studioRepo.saveHistory(next)
                            statusBanner = "已删除 ${ids.size} 条历史记录"
                        },
                        onPinHistoryItem = { item ->
                            addPinCard(PinCardItem("pin_${UUID.randomUUID().toString().take(8)}", item.title, imagePath = item.filePath))
                        },
                        onAddToShelf = { item ->
                            val s = StagingShelfItem("sh_${UUID.randomUUID().toString().take(8)}", if (item.kind == HistoryItemKind.VIDEO) "video" else "image", item.title, item.ocrText.take(40), item.filePath, "", item.id)
                            val next = listOf(s) + stagingShelf.filterNot { it.historyId == item.id }
                            stagingShelf = next; studioRepo.saveStagingShelf(next)
                            statusBanner = "已加入跨模块中转暂存篮"
                        },
                        onRemoveShelfItem = { id ->
                            val next = stagingShelf.filterNot { it.id == id }
                            stagingShelf = next; studioRepo.saveStagingShelf(next)
                        },
                        onClearShelf = {
                            stagingShelf = emptyList(); studioRepo.saveStagingShelf(emptyList())
                        },
                        onBatchIndexOcr = {
                            scope.launch {
                                statusBanner = "正在离线批量为未索引图片建立图内文字索引…"
                                var indexed = 0
                                val updated = studioHistory.map { h ->
                                    if (h.ocrText.isBlank() && indexed < 12 && h.kind in setOf(HistoryItemKind.SCREENSHOT, HistoryItemKind.ANNOTATED, HistoryItemKind.PHOTO_EDIT, HistoryItemKind.STITCH)) {
                                        val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromFile(h.filePath, 1600) }
                                        if (bmp != null) {
                                            val txt = StudioBitmapEngine.recognizeOcrOffline(bmp).getOrNull()?.fullText.orEmpty()
                                            bmp.recycle()
                                            if (txt.isNotBlank()) { indexed++; return@map h.copy(ocrText = txt) }
                                        }
                                    }
                                    h
                                }
                                studioHistory = updated; studioRepo.saveHistory(updated)
                                statusBanner = "离线索引完成：新增 $indexed 张可搜索图内文字"
                            }
                        },
                        onOpenBatchTool = { sheet, files ->
                            studioMultiFiles = files
                            activeStudioSheet = sheet
                        },
                        onUploadHistoryItem = { item ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.CLOUD_UPLOAD, entitlement)) {
                                statusBanner = "个人图床上传为 Pro 专业版功能"; selectedTab = 4
                            } else {
                                scope.launch {
                                    val f = File(item.filePath)
                                    if (!f.isFile) { statusBanner = "源文件不存在"; return@launch }
                                    statusBanner = "正在上传「${item.title}」到个人图床…"
                                    val bytes = withContext(Dispatchers.IO) { f.readBytes() }
                                    CloudUploadAndTranslateClient.uploadImageBytes(cloudUploadConfig, bytes, f.name, "image/png", item.title)
                                        .onSuccess { res ->
                                            copyTextToClipboard(context, "图床链接", res.formattedLink)
                                            val next = studioHistory.map { if (it.id == item.id) it.copy(uploadedUrl = res.url) else it }
                                            studioHistory = next; studioRepo.saveHistory(next)
                                            statusBanner = "上传成功并已复制链接：${res.formattedLink}"
                                        }
                                        .onFailure { err -> statusBanner = "上传失败：${err.message}" }
                                }
                            }
                        },
                        onRequirePro = { msg -> statusBanner = msg; selectedTab = 4 }
                    )
                        }
                    }

                    3 -> Column(modifier = Modifier.fillMaxSize()) {
                        if (!isInPipMode) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(PinShotColors.NavBar)
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                StudioChipButton("影院播放", selected = mediaSubTab == 0) { mediaSubTab = 0 }
                                StudioChipButton("海报墙 (${posters.size})", selected = mediaSubTab == 1) { mediaSubTab = 1 }
                                StudioChipButton("云盘 / NAS (${sources.size})", selected = mediaSubTab == 2) { mediaSubTab = 2 }
                                StudioChipButton("K歌/HDR", selected = showMediaKaraokeV17Dialog) { showMediaKaraokeV17Dialog = true }
                            }
                        }
                        Box(modifier = Modifier.fillMaxWidth().weight(1f)) {
                            when (mediaSubTab) {
                                0 -> PlayerTabScreen(
                        playerController = playerController,
                        activeItem = activeItem,
                        queueItems = filteredQueueItems,
                        totalQueueCount = posters.size,
                        queueKindFilter = queueKindFilter,
                        queueSearchQuery = queueSearchQuery,
                        includeSubfoldersInScan = includeSubfoldersInScan,
                        onQueueKindFilterChanged = { nextFilter ->
                            queueKindFilter = nextFilter
                            shuffleDeck = emptyList()
                            shuffleCursor = -1
                        },
                        onQueueSearchQueryChanged = { nextQuery ->
                            queueSearchQuery = nextQuery
                            shuffleDeck = emptyList()
                            shuffleCursor = -1
                        },
                        onToggleIncludeSubfolders = { includeSubfoldersInScan = !includeSubfoldersInScan },
                        onReshuffleQueue = { reshuffleActiveQueue() },
                        onClearQueue = {
                            posters = emptyList()
                            shuffleDeck = emptyList()
                            shuffleCursor = -1
                            statusBanner = "已清空当前播放队列"
                        },
                        subtitles = subtitles,
                        entitlement = entitlement,
                        playerPrefs = playerPrefs,
                        customSubtitleFont = customSubtitleFont,
                        customSubtitleFontName = customSubtitleFontName,
                        shortcutTick = shortcutTick,
                        shortcutAction = shortcutAction,
                        percentJump = percentJump,
                        isInPipMode = isInPipMode,
                        isPlaying = isPlaying,
                        currentMs = currentMs,
                        durationMs = durationMs,
                        isScrubbing = isScrubbing,
                        speed = speed,
                        preBoostSpeed = preBoostSpeed,
                        volumePercent = volumePercent,
                        lastUnmutedVolume = lastUnmutedVolume,
                        enhancePreset = enhancePreset,
                        subtitleMode = subtitleMode,
                        abLoop = abLoop,
                        screenLocked = screenLocked,
                        sleepRemainingSec = sleepRemainingSec,
                        playbackError = playbackError,
                        hudText = hudText,
                        onCurrentMsChanged = { currentMs = it },
                        onScrubbingChanged = { isScrubbing = it },
                        onSpeedChanged = { speed = it },
                        onPreBoostSpeedChanged = { preBoostSpeed = it },
                        onVolumeChanged = { vol, lastUnmuted ->
                            volumePercent = vol
                            lastUnmutedVolume = lastUnmuted
                        },
                        onEnhancePresetChanged = { enhancePreset = it },
                        onSubtitleModeChanged = { subtitleMode = it },
                        onAbLoopChanged = { abLoop = it },
                        onScreenLockedChanged = { screenLocked = it },
                        onSetSleepTimerMinutes = { setSleepTimerMinutes(it) },
                        onHudTextChanged = { hudText = it },
                        onDismissPlaybackError = { playbackError = null },
                        onRetryPlayback = { retryCurrentPlayback() },
                        onUpdatePrefs = { updatePrefs(it) },
                        onPlayQueueItem = { openMedia(it) },
                        onPlayAdjacent = { playAdjacentTrack(it, switchToPlayerTab = true, manualSkip = true) },
                        onEnterPip = onEnterPip,
                        onPickLocalMedia = { mediaPicker.launch(arrayOf("video/*", "audio/*", "*/*")) },
                        onPickMediaFolder = { mediaFolderTreeLauncher.launch(null) },
                        onPickSubtitle = { subtitlePicker.launch(arrayOf("*/*")) },
                        onPickFont = { fontPicker.launch(arrayOf("font/*", "*/*")) },
                        onRunWhisper = {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "离线 AI 双语字幕为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                val item = activeItem
                                if (item == null) {
                                    statusBanner = "请先打开任意视频或音频文件"
                                } else {
                                    scope.launch {
                                        statusBanner = "正在通过本地离线语音转录生成双语字幕..."
                                        WhisperAndEntitlementCore.transcribeViaWhisperBridge(
                                            bridgeUrl = whisperBridgeUrl,
                                            mediaUri = item.playUri,
                                            title = item.title,
                                            modelId = "small"
                                        ).onSuccess { cues ->
                                            subtitles = cues
                                            statusBanner = "本地离线语音转录完成，共 ${cues.size} 条字幕"
                                        }.onFailure { err ->
                                            statusBanner = "离线语音转录提示：${err.message}"
                                        }
                                    }
                                }
                            }
                        },
                        onTranslateSubtitles = {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "AI 双语翻译为 Pro 专业版功能"
                                selectedTab = 4
                            } else if (subtitles.isEmpty()) {
                                statusBanner = "当前尚未加载字幕"
                            } else {
                                scope.launch {
                                    statusBanner = "正在调用翻译模型生成双语译文..."
                                    WhisperAndEntitlementCore.translateSubtitleBatch(
                                        endpointUrl = translateEndpoint,
                                        apiKey = translateApiKey,
                                        modelName = translateModel,
                                        cues = subtitles.take(60)
                                    ).onSuccess { translated ->
                                        subtitles = translated + subtitles.drop(60)
                                        statusBanner = "双语译文已生成"
                                    }.onFailure { err ->
                                        statusBanner = "双语翻译失败：${err.message}"
                                    }
                                }
                            }
                        },
                        onSpeakWord = { word ->
                            speakWordLazily(word)
                        },
                        onSaveVocabCard = { card ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "精听生词本为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                val next = listOf(card) + vocabCards.filterNot { it.lemma.equals(card.lemma, ignoreCase = true) }
                                vocabCards = next
                                persistVocab(prefs, next)
                                statusBanner = "已收藏「${card.word}」到精听生词本"
                            }
                        },
                        onRequirePro = { msg ->
                            statusBanner = msg
                            selectedTab = 4
                        }
                    )

                                1 -> PosterWallTabScreen(
                        posters = posters,
                        onPlay = { openMedia(it) },
                        onScanLocalDevice = { requestPermissionsAndScanLocalMedia() },
                        onPickLocalMedia = { mediaPicker.launch(arrayOf("video/*", "audio/*", "*/*")) },
                        onPickMediaFolder = { mediaFolderTreeLauncher.launch(null) },
                        onOpenSources = { mediaSubTab = 2 }
                    )

                                else -> MediaSourcesTabScreen(
                        sources = sources,
                        entitlement = entitlement,
                        onSaveSource = { cfg ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, entitlement) &&
                                cfg.kind != MediaSourceKind.LOCAL_DEVICE
                            ) {
                                statusBanner = "云盘 / NAS 刮削海报墙为 Pro 专业版功能"
                                selectedTab = 4
                            } else {
                                val next = sources + cfg
                                sources = next
                                persistSources(prefs, secretStore, next)
                                statusBanner = "已保存媒体源「${cfg.name}」"
                            }
                        },
                        onDeleteSource = { id ->
                            val next = sources.filterNot { it.id == id }
                            sources = next
                            posters = posters.filterNot { it.sourceId == id }
                            secretStore.removeSecret("src_sec_$id")
                            secretStore.removeSecret("src_tmdb_$id")
                            persistSources(prefs, secretStore, next)
                            statusBanner = "已删除媒体源"
                        },
                        onScrapeSource = { cfg ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, entitlement)) {
                                statusBanner = "请升级 Pro 解锁云盘 / NAS 刮削海报墙"
                                selectedTab = 4
                            } else {
                                scope.launch {
                                    statusBanner = "正在连接 ${cfg.name} 刮削海报与外挂字幕..."
                                    MediaSourceClient.scrapeSource(cfg).onSuccess { discovered ->
                                        posters = posters.filterNot { it.sourceId == cfg.id } + discovered
                                        val updatedSources = sources.map { if (it.id == cfg.id) it.copy(itemCount = discovered.size) else it }
                                        sources = updatedSources
                                        persistSources(prefs, secretStore, updatedSources)
                                        statusBanner = "刮削完成：共发现 ${discovered.size} 部片源"
                                        mediaSubTab = 1
                                    }.onFailure { err ->
                                        statusBanner = "刮削失败：${err.message}"
                                    }
                                }
                            }
                        }
                    )
                            }
                        }
                    }

                    4 -> StudySettingsAndProTabScreen(
                        entitlement = entitlement,
                        playerPrefs = playerPrefs,
                        studioPrefs = studioPrefs,
                        cloudConfig = cloudUploadConfig,
                        storeOffers = storeOffers,
                        vocabCards = vocabCards,
                        whisperBridgeUrl = whisperBridgeUrl,
                        translateEndpoint = translateEndpoint,
                        translateApiKey = translateApiKey,
                        translateModel = translateModel,
                        installedWhisperModels = installedWhisperModels,
                        modelDownloadPct = modelDownloadPct,
                        onUpdatePrefs = { updatePrefs(it) },
                        onUpdateStudioPrefs = { next ->
                            studioPrefs = next
                            studioRepo.saveStudioPrefs(next)
                        },
                        onSaveCloudConfig = { next ->
                            cloudUploadConfig = next
                            studioRepo.saveCloudUploadConfig(next)
                        },
                        onExportBackup = { studioRepo.exportBackupJson(studioPrefs, swatches, pinGroups) },
                        onImportBackup = { json ->
                            studioRepo.importBackupJson(json).also {
                                if (it.isSuccess) {
                                    studioPrefs = studioRepo.loadStudioPrefs()
                                    swatches = studioRepo.loadSwatches()
                                    pinGroups = studioRepo.loadPinGroups()
                                }
                            }
                        },
                        onCopyText = { lbl, txt -> copyTextToClipboard(context, lbl, txt) },
                        onNotify = { statusBanner = it },
                        onPurchaseStoreProduct = { productId ->
                            if (activity != null && billingManager != null) {
                                billingManager.launchPurchase(activity, productId) { err ->
                                    statusBanner = err
                                }
                            } else {
                                statusBanner = "请在 Google Play 版本中完成商店订阅"
                            }
                        },
                        onRestorePurchases = {
                            billingManager?.restorePurchases(silent = false)
                        },
                        onSaveAiConfig = { whUrl, trUrl, trKey, trModel ->
                            whisperBridgeUrl = whUrl.trim()
                            translateEndpoint = trUrl.trim()
                            translateApiKey = trKey.trim()
                            translateModel = trModel.trim()
                            secretStore.putSecret("translate_api_key", translateApiKey)
                            prefs.edit()
                                .putString("whisper_bridge_url", whisperBridgeUrl)
                                .putString("translate_endpoint", translateEndpoint)
                                .remove("translate_api_key")
                                .putString("translate_model", translateModel)
                                .apply()
                            statusBanner = "AI 字幕与双语翻译配置已加密保存"
                        },
                        onDownloadModel = { spec ->
                            scope.launch {
                                statusBanner = "开始下载 ${spec.label}..."
                                WhisperAndEntitlementCore.downloadWhisperModel(appContext, spec) { pct ->
                                    modelDownloadPct = spec.id to pct
                                }.onSuccess {
                                    modelDownloadPct = null
                                    installedWhisperModels = withContext(Dispatchers.IO) {
                                        WhisperAndEntitlementCore.getInstalledModels(appContext)
                                    }
                                    statusBanner = "离线模型 ${spec.label} 已就绪"
                                }.onFailure { err ->
                                    modelDownloadPct = null
                                    statusBanner = "模型下载失败：${err.message}"
                                }
                            }
                        },
                        onDeleteVocab = { cardId ->
                            val next = vocabCards.filterNot { it.id == cardId }
                            vocabCards = next
                            persistVocab(prefs, next)
                        },
                        onExportAnki = {
                            val tsv = SubtitleStudyEngine.exportVocabToAnkiTsv(vocabCards)
                            copyTextToClipboard(context, "PinShot Anki TSV", tsv)
                            statusBanner = "已复制 ${vocabCards.size} 张 Anki TSV 卡片到剪贴板"
                        },
                        onExportMarkdown = {
                            val md = SubtitleStudyEngine.exportVocabToMarkdown(vocabCards)
                            copyTextToClipboard(context, "PinShot 生词本 Markdown", md)
                            statusBanner = "已复制 Markdown 精听笔记到剪贴板"
                        },
                        onStartTrial = {
                            entitlement = WhisperAndEntitlementCore.startSevenDayTrial(prefs, secretStore)
                            statusBanner = "已开启 7 天全功能 Pro 免费体验！"
                        },
                        onActivateCode = { code ->
                            if (!BuildConfig.ALLOW_EXTERNAL_ACTIVATION_CODE) {
                                statusBanner = "当前 Google Play 版本请通过 Google Play 商店解锁 Pro"
                            } else {
                                scope.launch {
                                    val deviceId = Settings.Secure.getString(appContext.contentResolver, Settings.Secure.ANDROID_ID)
                                        ?: "android_pinshot"
                                    WhisperAndEntitlementCore.activateLicenseCode(prefs, code, deviceId, secretStore)
                                        .onSuccess { snap ->
                                            entitlement = snap
                                            statusBanner = "Pro 专业版激活成功！"
                                        }
                                        .onFailure { err ->
                                            statusBanner = "激活失败：${err.message}"
                                        }
                                }
                            }
                        },
                        telemetryOptOut = telemetryOptOut,
                        onToggleTelemetryOptOut = { optedOut ->
                            telemetryOptOut = optedOut
                            FwptTelemetryService.setOptOut(prefs, optedOut)
                            statusBanner = if (optedOut) "已关闭匿名版本运行状态上报" else "已开启匿名版本运行状态上报"
                        },
                        onOpenWebUrl = { url ->
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        },
                        onClearAllLocalData = {
                            playerController.exoPlayer.stop()
                            playerController.exoPlayer.clearMediaItems()
                            playerController.clearCredentials()
                            secretStore.clearAll()
                            prefs.edit().clear().apply()
                            sources = emptyList()
                            posters = emptyList()
                            activeItem = null
                            vocabCards = emptyList()
                            subtitles = emptyList()
                            whisperBridgeUrl = ""
                            translateEndpoint = ""
                            translateApiKey = ""
                            customSubtitleFont = null
                            customSubtitleFontName = ""
                            installedWhisperModels = emptySet()
                            playerPrefs = MobilePlayerPreferences()
                            abLoop = AbLoopState()
                            playbackError = null
                            sleepTimerDeadlineMs = 0L
                            sleepRemainingSec = 0
                            telemetryOptOut = false
                            studioHistory = emptyList()
                            stagingShelf = emptyList()
                            pins = emptyList()
                            pinGroups = listOf(PinGroupItem("default", "默认分组", true))
                            clipboardEntries = emptyList()
                            pasteQueue = emptyList()
                            swatches = emptyList()
                            cloudUploadConfig = CloudUploadConfig()
                            studioPrefs = StudioAppPreferences()
                            entitlement = WhisperAndEntitlementCore.loadEntitlement(prefs, secretStore)
                            scope.launch(Dispatchers.IO) {
                                studioRepo.clearStudioFiles()
                                runCatching { File(appContext.filesDir, "whisper-models").deleteRecursively() }
                                runCatching { File(appContext.filesDir, "subtitle-fonts").deleteRecursively() }
                            }
                            statusBanner = "已安全清除本机全部缓存、加密凭据、历史作品、离线模型与学习数据"
                        }
                    )
                }
            }
        }

        if (showSharedQuickRouteDialog && incomingSharedUris.isNotEmpty()) {
            IncomingSharedQuickRouteDialog(
                uris = incomingSharedUris,
                mimeType = incomingSharedMime,
                onSelectAction = { action ->
                    showSharedQuickRouteDialog = false
                    val firstUri = incomingSharedUris.first()
                    when (action) {
                        SharedQuickRouteAction.OCR_EXTRACT -> {
                            if (incomingSharedMime.startsWith("image/", ignoreCase = true)) {
                                scope.launch {
                                    val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, firstUri) }
                                    if (bmp != null) {
                                        val saved = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(bmp, "share_ocr") }
                                        studioBitmap = bmp
                                        studioBaseImagePath = saved.absolutePath
                                        activeStudioSheet = StudioToolSheet.OCR_TRANSLATE
                                    } else {
                                        docScannerInitialTab = 1
                                        showDocScannerHub = true
                                    }
                                }
                            } else {
                                docScannerInitialTab = 1
                                showDocScannerHub = true
                            }
                            statusBanner = "已接收 ${incomingSharedUris.size} 份内容，进入识字提取"
                        }
                        SharedQuickRouteAction.CONVERT_OFFICE -> {
                            docScannerInitialTab = 2
                            showDocScannerHub = true
                            statusBanner = "已进入 Word·Excel·PDF 格式转换中心"
                        }
                        SharedQuickRouteAction.VIEW_OR_UNPACK -> {
                            selectedTab = 1
                            standalonePhotoViewerMode = true
                            statusBanner = "已在极速看图 / 归档直读中打开分享文件"
                        }
                        SharedQuickRouteAction.SAVE_CLOUD_VAULT -> {
                            val sharedName = queryUriDisplayName(appContext, firstUri)
                                ?: firstUri.lastPathSegment?.substringAfterLast('/').orEmpty()
                            if (sharedName.isNotBlank() && !CloudVaultAndKaraokeV17Engine.isVaultFileExtensionAllowed(sharedName)) {
                                statusBanner = CloudVaultAndKaraokeV17Engine.validateVaultUploadFileName(sharedName)
                                    .exceptionOrNull()?.message ?: "云文档空间暂不支持上传该文件类型"
                            } else {
                                docScannerInitialTab = 3
                                showDocScannerHub = true
                                statusBanner = "已进入个人云空间（支持 4 MB 分片续传与秒传）"
                            }
                        }
                        SharedQuickRouteAction.FLOATING_PIN -> {
                            scope.launch {
                                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, firstUri) }
                                if (bmp != null) {
                                    val saved = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(bmp, "share_pin") }
                                    val pin = PinCardItem("pin_${UUID.randomUUID().toString().take(8)}", "系统分享贴图", imagePath = saved.absolutePath)
                                    addPinCard(pin)
                                    val launched = FloatingPinOverlayService.showFloatingPin(appContext, pin.title, pin.imagePath, false, "")
                                    if (launched) statusBanner = "已弹出跨应用悬浮贴图（拖至边缘可磁吸隐藏）"
                                } else {
                                    statusBanner = "该文件不支持直接悬浮贴图，已转至工作台"
                                }
                            }
                        }
                    }
                },
                onDismiss = { showSharedQuickRouteDialog = false }
            )
        }

        if (showQuickCaptureHubDialog) {
            QuickCaptureTileHubDialog(
                onCaptureScreen = {
                    showQuickCaptureHubDialog = false
                    pendingCaptureMode = "screenshot"
                    pendingCaptureDelayMs = 350L
                    val mgr = appContext.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                    mediaProjectionLauncher.launch(mgr.createScreenCaptureIntent())
                },
                onLaunchDocScan = {
                    showQuickCaptureHubDialog = false
                    docScannerInitialTab = 0
                    showDocScannerHub = true
                },
                onClipboardOcr = {
                    showQuickCaptureHubDialog = false
                    captureSystemClipboardText(silent = false)
                    selectedTab = 2
                    pinsHistorySubTab = 0
                },
                onDismiss = { showQuickCaptureHubDialog = false }
            )
        }

        if (showMediaKaraokeV17Dialog) {
            MediaKaraokeAndHdrV17Dialog(
                initialVocalMode = vocalIsolationMode,
                initialLyricsOffsetMs = lyricsOffsetMs,
                initialHdrMode = hdrTransferMode,
                initialToneCurve = toneCurvePreset,
                activeAudioUri = activeItem?.playUri?.let { raw -> runCatching { Uri.parse(raw) }.getOrNull() },
                activeAudioName = activeItem?.fileName.orEmpty(),
                onNotify = { statusBanner = it },
                onApply = { vm, off, hm, tc, tagTitle, tagLyrics ->
                    vocalIsolationMode = vm
                    lyricsOffsetMs = off
                    hdrTransferMode = hm
                    toneCurvePreset = tc
                    showMediaKaraokeV17Dialog = false
                    val tagNote = if (tagTitle.isNotBlank() || tagLyrics.isNotBlank()) " · 全格式音频标签/歌词已就绪" else ""
                    statusBanner = "已应用 ${vm.label} · 歌词偏移 ${KaraokeWordSweepEngine.formatOffsetBadge(off)} · ${hm.label}$tagNote"
                },
                onDismiss = { showMediaKaraokeV17Dialog = false }
            )
        }

        // Full-Screen Studio Modals (Annotation, Photo Editor, OCR/Translate, Color Picker, QR, Stitch/PDF/SOP/Compare/GIF/Teleprompter)
        val bmpForSheet = studioBitmap
        when (activeStudioSheet) {
            StudioToolSheet.ANNOTATE -> if (bmpForSheet != null) {
                AnnotationStudioDialog(
                    baseBitmap = bmpForSheet,
                    initialAnnotations = studioInitialAnnotations,
                    entitlement = entitlement,
                    studioPrefs = studioPrefs,
                    cloudConfig = cloudUploadConfig,
                    repository = studioRepo,
                    onSaveResult = { rendered, anns, kind, title, uploadedUrl ->
                        scope.launch {
                            val saved = withContext(Dispatchers.IO) {
                                studioRepo.writeBitmapFile(rendered, "ann", studioPrefs.exportFormat, studioPrefs.jpegQuality)
                            }
                            studioPrefs = studioPrefs.copy(filenameSeq = studioPrefs.filenameSeq + 1)
                            studioRepo.saveStudioPrefs(studioPrefs)
                            addHistoryRecord(
                                HistoryRecordItem(
                                    id = "h_${UUID.randomUUID().toString().take(8)}",
                                    kind = kind,
                                    title = title,
                                    filePath = saved.absolutePath,
                                    baseImagePath = studioBaseImagePath.ifBlank { saved.absolutePath },
                                    annotationsJson = AnnotationItem.listToJson(anns),
                                    width = rendered.width,
                                    height = rendered.height,
                                    fileSizeBytes = saved.length(),
                                    uploadedUrl = uploadedUrl
                                )
                            )
                            if (uploadedUrl.isNotBlank()) {
                                copyTextToClipboard(context, "图床链接", uploadedUrl)
                            }
                            statusBanner = "已保存标注作品「$title」（支持无损二次编辑）"
                        }
                    },
                    onPinResult = { rendered, title ->
                        scope.launch {
                            val saved = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(rendered, "pin") }
                            addPinCard(PinCardItem("pin_${UUID.randomUUID().toString().take(8)}", title, imagePath = saved.absolutePath))
                        }
                    },
                    onOpenPhotoEditor = { bmp ->
                        studioBitmap = bmp
                        activeStudioSheet = StudioToolSheet.PHOTO_EDITOR
                    },
                    onOpenOcr = { bmp ->
                        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                            statusBanner = "端侧离线识字为 Pro 专业版功能"; selectedTab = 4
                        } else {
                            studioBitmap = bmp
                            activeStudioSheet = StudioToolSheet.OCR_TRANSLATE
                        }
                    },
                    onRequirePro = { msg -> statusBanner = msg; activeStudioSheet = StudioToolSheet.NONE; selectedTab = 4 },
                    onNotify = { statusBanner = it },
                    onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
                )
            }
            StudioToolSheet.PHOTO_EDITOR -> if (bmpForSheet != null) {
                PhotoEditorStudioDialog(
                    sourceBitmap = bmpForSheet,
                    studioPrefs = studioPrefs,
                    onSavePhoto = { finalBmp, fmt, quality ->
                        scope.launch {
                            val saved = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(finalBmp, "photo", fmt, quality) }
                            val bytes = withContext(Dispatchers.Default) { StudioBitmapEngine.encodeBitmapBytes(finalBmp, fmt, quality) }
                            val name = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Photo", seq = studioPrefs.filenameSeq)}.${fmt.ext}"
                            StudioBitmapEngine.saveImageToGallery(context, bytes, name, fmt.mime)
                            studioPrefs = studioPrefs.copy(filenameSeq = studioPrefs.filenameSeq + 1)
                            studioRepo.saveStudioPrefs(studioPrefs)
                            addHistoryRecord(
                                HistoryRecordItem(
                                    id = "h_${UUID.randomUUID().toString().take(8)}",
                                    kind = HistoryItemKind.PHOTO_EDIT,
                                    title = name,
                                    filePath = saved.absolutePath,
                                    width = finalBmp.width,
                                    height = finalBmp.height,
                                    fileSizeBytes = saved.length()
                                )
                            )
                            statusBanner = "照片精修完成并已存至相册：$name"
                        }
                    },
                    onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
                )
            }
            StudioToolSheet.OCR_TRANSLATE -> if (bmpForSheet != null) {
                OcrAndTranslateStudioDialog(
                    bitmap = bmpForSheet,
                    translateEndpoint = translateEndpoint,
                    translateApiKey = translateApiKey,
                    translateModel = translateModel,
                    onCopyText = { lbl, txt -> copyTextToClipboard(context, lbl, txt); statusBanner = "已复制 $lbl" },
                    onOpenAnnotatedWithRedactions = { bmp, redactions ->
                        studioBitmap = bmp
                        studioInitialAnnotations = redactions
                        activeStudioSheet = StudioToolSheet.ANNOTATE
                    },
                    onSaveOcrToClipboard = { txt ->
                        val entry = ClipboardStudioEngine.createTextEntry(txt, studioPrefs.clipboardAutoBurnSec)
                        val next = (listOf(entry) + clipboardEntries).take(studioPrefs.clipboardMaxItems)
                        clipboardEntries = next; studioRepo.saveClipboardEntries(next)
                    },
                    onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
                )
            }
            StudioToolSheet.COLOR_PICKER -> if (bmpForSheet != null) {
                ColorPickerStudioDialog(
                    bitmap = bmpForSheet,
                    onSaveSwatch = { sw ->
                        val next = (listOf(sw) + swatches.filterNot { it.hex == sw.hex }).take(64)
                        swatches = next; studioRepo.saveSwatches(next)
                        statusBanner = "已将 ${sw.hex} 加入色板"
                    },
                    onCopyText = { lbl, txt -> copyTextToClipboard(context, lbl, txt); statusBanner = "已复制 $lbl：$txt" },
                    onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
                )
            }
            StudioToolSheet.QR_SCANNER -> if (bmpForSheet != null) {
                QrScannerStudioDialog(
                    bitmap = bmpForSheet,
                    onCopyText = { lbl, txt -> copyTextToClipboard(context, lbl, txt); statusBanner = "已复制 $lbl" },
                    onOpenUrl = { url -> runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } },
                    onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
                )
            }
            StudioToolSheet.MULTI_STITCH,
            StudioToolSheet.SCROLL_STITCH,
            StudioToolSheet.PDF_EXPORT,
            StudioToolSheet.SOP_BUILDER,
            StudioToolSheet.SPLIT_COMPARE,
            StudioToolSheet.VIDEO_TO_GIF,
            StudioToolSheet.TELEPROMPTER -> MultiToolStudioDialog(
                sheet = activeStudioSheet,
                selectedFiles = studioMultiFiles,
                selectedVideoUri = studioVideoUri,
                studioPrefs = studioPrefs,
                repository = studioRepo,
                onSaveHistoryRecord = { addHistoryRecord(it) },
                onCopyText = { lbl, txt -> copyTextToClipboard(context, lbl, txt) },
                onNotify = { statusBanner = it },
                onDismiss = { activeStudioSheet = StudioToolSheet.NONE }
            )
            StudioToolSheet.NONE -> {}
        }

        if (showDocScannerHub) {
            BackHandler {
                showDocScannerHub = false
                docScannerStandaloneMode = false
            }
            Scaffold(
                modifier = Modifier
                    .fillMaxSize()
                    .pointerInput(Unit) { detectTapGestures {} },
                containerColor = PinShotColors.Canvas
            ) { docPadding ->
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(docPadding)
                ) {
                    DocScannerHubScreen(
                        initialSubTab = docScannerInitialTab,
                        standaloneMode = docScannerStandaloneMode,
                        mediaSources = sources,
                        onTranslateText = { text, targetLang ->
                            CloudUploadAndTranslateClient.translateOcrText(
                                endpointUrl = translateEndpoint,
                                apiKey = translateApiKey,
                                modelName = translateModel,
                                text = text,
                                targetLanguage = targetLang
                            )
                        },
                        onClose = {
                            showDocScannerHub = false
                            docScannerStandaloneMode = false
                        },
                        onShareFile = { file, mime ->
                            shareFileSafely(context, file, mime) { err ->
                                statusBanner = err
                            }
                        },
                        onCopyText = { lbl, txt ->
                            copyTextToClipboard(context, lbl, txt)
                            statusBanner = "已复制 $lbl"
                        },
                        onNotify = { statusBanner = it },
                        onOpenCloudConfigTab = {
                            showDocScannerHub = false
                            docScannerStandaloneMode = false
                            selectedTab = 3
                            mediaSubTab = 2
                        }
                    )
                }
            }
        }
        }
    }
}

@kotlin.OptIn(ExperimentalLayoutApi::class)
@OptIn(UnstableApi::class)
@Composable
private fun PlayerTabScreen(
    playerController: UniversalPlayerController,
    activeItem: MediaPosterItem?,
    queueItems: List<MediaPosterItem>,
    totalQueueCount: Int,
    queueKindFilter: MediaQueueKindFilter,
    queueSearchQuery: String,
    includeSubfoldersInScan: Boolean,
    onQueueKindFilterChanged: (MediaQueueKindFilter) -> Unit,
    onQueueSearchQueryChanged: (String) -> Unit,
    onToggleIncludeSubfolders: () -> Unit,
    onReshuffleQueue: () -> Unit,
    onClearQueue: () -> Unit,
    subtitles: List<BilingualSubtitleCue>,
    entitlement: EntitlementSnapshot,
    playerPrefs: MobilePlayerPreferences,
    customSubtitleFont: FontFamily?,
    customSubtitleFontName: String,
    shortcutTick: Int,
    shortcutAction: HardwareShortcutAction?,
    percentJump: Int?,
    isInPipMode: Boolean,
    isPlaying: Boolean,
    currentMs: Long,
    durationMs: Long,
    isScrubbing: Boolean,
    speed: Float,
    preBoostSpeed: Float,
    volumePercent: Int,
    lastUnmutedVolume: Int,
    enhancePreset: VideoEnhancePreset,
    subtitleMode: String,
    abLoop: AbLoopState,
    screenLocked: Boolean,
    sleepRemainingSec: Int,
    playbackError: String?,
    hudText: String,
    onCurrentMsChanged: (Long) -> Unit,
    onScrubbingChanged: (Boolean) -> Unit,
    onSpeedChanged: (Float) -> Unit,
    onPreBoostSpeedChanged: (Float) -> Unit,
    onVolumeChanged: (Int, Int) -> Unit,
    onEnhancePresetChanged: (VideoEnhancePreset) -> Unit,
    onSubtitleModeChanged: (String) -> Unit,
    onAbLoopChanged: (AbLoopState) -> Unit,
    onScreenLockedChanged: (Boolean) -> Unit,
    onSetSleepTimerMinutes: (Int) -> Unit,
    onHudTextChanged: (String) -> Unit,
    onDismissPlaybackError: () -> Unit,
    onRetryPlayback: () -> Unit,
    onUpdatePrefs: (MobilePlayerPreferences) -> Unit,
    onPlayQueueItem: (MediaPosterItem) -> Unit,
    onPlayAdjacent: (Int) -> Unit,
    onEnterPip: () -> Boolean,
    onPickLocalMedia: () -> Unit,
    onPickMediaFolder: () -> Unit,
    onPickSubtitle: () -> Unit,
    onPickFont: () -> Unit,
    onRunWhisper: () -> Unit,
    onTranslateSubtitles: () -> Unit,
    onSpeakWord: (String) -> Unit,
    onSaveVocabCard: (VocabCardItem) -> Unit,
    onRequirePro: (String) -> Unit
) {
    val context = LocalContext.current
    val activity = context as? Activity
    val player = playerController.exoPlayer

    var scrubMs by remember { mutableLongStateOf(0L) }
    var brightness by remember {
        mutableFloatStateOf(
            activity?.window?.attributes?.screenBrightness?.takeIf { it in 0.05f..1.0f } ?: 0.75f
        )
    }
    var showQueueOverlay by remember { mutableStateOf(false) }
    var playerViewRef by remember { mutableStateOf<PlayerView?>(null) }
    var viewportWidthPx by remember { mutableFloatStateOf(1080f) }

    var lookupHit by remember { mutableStateOf<WordLookupResult?>(null) }
    var lookupSentence by remember { mutableStateOf("") }
    var lookupTranslation by remember { mutableStateOf("") }

    val latestSpeed by rememberUpdatedState(speed)
    val latestPreBoostSpeed by rememberUpdatedState(preBoostSpeed)
    val latestVolumePercent by rememberUpdatedState(volumePercent)
    val latestLastUnmutedVolume by rememberUpdatedState(lastUnmutedVolume)
    val latestDurationMs by rememberUpdatedState(durationMs)
    val latestBrightness by rememberUpdatedState(brightness)

    // Apply aspect ratio & GPU render effect strictly when changed (never inside 5Hz Compose recompositions)
    LaunchedEffect(playerViewRef, playerPrefs.aspectMode) {
        playerController.applyAspectMode(playerViewRef, playerPrefs.aspectMode)
    }
    LaunchedEffect(playerViewRef, enhancePreset) {
        playerController.applyVideoEnhanceEffect(playerViewRef?.videoSurfaceView, enhancePreset)
    }

    // Hardware Keyboard Shortcuts (Bluetooth keyboards / Tablets / Chromebooks)
    LaunchedEffect(shortcutTick) {
        if (shortcutTick == 0 || screenLocked) return@LaunchedEffect
        val validDuration = durationMs.takeIf { it > 0L } ?: player.duration.takeIf { it != C.TIME_UNSET && it > 0L } ?: 0L
        val pct = percentJump
        if (pct != null && validDuration > 0L) {
            val target = (validDuration * pct) / 100L
            player.seekTo(target)
            onCurrentMsChanged(target)
            onHudTextChanged("进度跳至 $pct%")
            return@LaunchedEffect
        }
        when (shortcutAction) {
            HardwareShortcutAction.PLAY_PAUSE -> {
                val willPlay = !player.isPlaying
                if (willPlay) player.play() else player.pause()
                onHudTextChanged(if (willPlay) "播放" else "暂停")
            }
            HardwareShortcutAction.SEEK_BACK_SHORT -> {
                val sec = playerPrefs.doubleTapSeekSec
                val target = (player.currentPosition - sec * 1000L).coerceAtLeast(0L)
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("快退 -${sec}s")
            }
            HardwareShortcutAction.SEEK_FWD_SHORT -> {
                val sec = playerPrefs.doubleTapSeekSec
                val rawTarget = player.currentPosition + sec * 1000L
                val target = if (validDuration > 0L) rawTarget.coerceAtMost(validDuration) else rawTarget
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("快进 +${sec}s")
            }
            HardwareShortcutAction.SEEK_BACK_FINE -> {
                val target = (player.currentPosition - 1000L).coerceAtLeast(0L)
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("微退 -1s")
            }
            HardwareShortcutAction.SEEK_FWD_FINE -> {
                val rawTarget = player.currentPosition + 1000L
                val target = if (validDuration > 0L) rawTarget.coerceAtMost(validDuration) else rawTarget
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("微进 +1s")
            }
            HardwareShortcutAction.SEEK_BACK_LONG -> {
                val target = (player.currentPosition - 30_000L).coerceAtLeast(0L)
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("快退 -30s")
            }
            HardwareShortcutAction.SEEK_FWD_LONG -> {
                val rawTarget = player.currentPosition + 30_000L
                val target = if (validDuration > 0L) rawTarget.coerceAtMost(validDuration) else rawTarget
                player.seekTo(target)
                onCurrentMsChanged(target)
                onHudTextChanged("快进 +30s")
            }
            HardwareShortcutAction.FRAME_PREV -> {
                val t = playerController.stepFrame(-1)
                onCurrentMsChanged(t)
                onHudTextChanged("逐帧 -1F (${SubtitleStudyEngine.formatMsToClock(t)})")
            }
            HardwareShortcutAction.FRAME_NEXT -> {
                val t = playerController.stepFrame(1)
                onCurrentMsChanged(t)
                onHudTextChanged("逐帧 +1F (${SubtitleStudyEngine.formatMsToClock(t)})")
            }
            HardwareShortcutAction.SPEED_RESET -> {
                val applied = playerController.setPlaybackSpeed(1.0f, playerPrefs.preservePitch)
                onSpeedChanged(applied)
                onHudTextChanged("原速 1.00×")
            }
            HardwareShortcutAction.SPEED_DOWN -> {
                val applied = playerController.setPlaybackSpeed(speed - 0.1f, playerPrefs.preservePitch)
                onSpeedChanged(applied)
                onHudTextChanged("倍速 ${String.format(Locale.ROOT, "%.2f", applied)}×")
            }
            HardwareShortcutAction.SPEED_UP -> {
                val applied = playerController.setPlaybackSpeed(speed + 0.1f, playerPrefs.preservePitch)
                onSpeedChanged(applied)
                onHudTextChanged("倍速 ${String.format(Locale.ROOT, "%.2f", applied)}×")
            }
            HardwareShortcutAction.VOL_UP -> {
                val nextVol = (volumePercent + 5).coerceAtMost(playerPrefs.maxVolumePercent)
                onVolumeChanged(nextVol, nextVol)
                playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                onHudTextChanged("音量 $nextVol%")
            }
            HardwareShortcutAction.VOL_DOWN -> {
                val nextVol = (volumePercent - 5).coerceAtLeast(0)
                val nextLast = if (nextVol > 0) nextVol else lastUnmutedVolume
                onVolumeChanged(nextVol, nextLast)
                playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                onHudTextChanged("音量 $nextVol%")
            }
            HardwareShortcutAction.MUTE -> {
                val nextVol = if (volumePercent > 0) 0 else lastUnmutedVolume.coerceAtLeast(50)
                onVolumeChanged(nextVol, lastUnmutedVolume)
                playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                onHudTextChanged(if (nextVol == 0) "已静音" else "恢复音量 $nextVol%")
            }
            HardwareShortcutAction.TOGGLE_SUBTITLE -> {
                val nextSub = when (subtitleMode) {
                    "bilingual" -> "primary"
                    "primary" -> "off"
                    else -> "bilingual"
                }
                onSubtitleModeChanged(nextSub)
                onHudTextChanged("字幕：$nextSub")
            }
            HardwareShortcutAction.AB_MARK_A -> {
                onAbLoopChanged(abLoop.copy(startMs = player.currentPosition))
                onHudTextChanged("已设 A 点")
            }
            HardwareShortcutAction.AB_MARK_B -> {
                val a = if (abLoop.startMs >= 0) abLoop.startMs else (player.currentPosition - 4_000L).coerceAtLeast(0L)
                val b = player.currentPosition.coerceAtLeast(a + 500L)
                val nextEnabled = !abLoop.enabled
                onAbLoopChanged(abLoop.copy(enabled = nextEnabled, startMs = a, endMs = b))
                onHudTextChanged(if (nextEnabled) "A-B 复读开启" else "A-B 复读关闭")
            }
            HardwareShortcutAction.CYCLE_REPEAT -> {
                val nextMode = playerPrefs.repeatMode.next()
                onUpdatePrefs(playerPrefs.copy(repeatMode = nextMode))
                onHudTextChanged("循环：${nextMode.label}")
            }
            HardwareShortcutAction.CYCLE_ASPECT -> {
                val nextAspect = playerPrefs.aspectMode.next()
                onUpdatePrefs(playerPrefs.copy(aspectMode = nextAspect))
                onHudTextChanged("画面比例：${nextAspect.label}")
            }
            HardwareShortcutAction.ENTER_PIP -> {
                if (onEnterPip()) onHudTextChanged("画中画模式")
            }
            HardwareShortcutAction.PREV_TRACK -> onPlayAdjacent(-1)
            HardwareShortcutAction.NEXT_TRACK -> onPlayAdjacent(1)
            null -> Unit
        }
    }

    val activeCue = remember(subtitles, currentMs) {
        SubtitleStudyEngine.findActiveCueAtMs(subtitles, currentMs)
    }
    val activeCueTokens = remember(activeCue?.id, activeCue?.primaryText) {
        activeCue?.let { SubtitleStudyEngine.tokenizeSubtitleSentence(it.primaryText) } ?: emptyList()
    }

    Column(modifier = Modifier.fillMaxSize()) {
        if (!screenLocked && !isInPipMode) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(PinShotColors.Card)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = activeItem?.title ?: "PinShot 全能影音播放台",
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                        color = PinShotColors.TextPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = if (activeItem != null) {
                            "${activeItem.extension.uppercase()} · ${playerPrefs.repeatMode.label} · ${playerPrefs.eqPreset.label}"
                        } else {
                            "通吃 MKV / AVI / RMVB / FLAC / APE / DTS / WebDAV / SMB"
                        },
                        fontSize = 11.sp,
                        color = PinShotColors.TextMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                Spacer(Modifier.width(6.dp))
                SmallActionPill("队列(${queueItems.size}/$totalQueueCount)", active = showQueueOverlay) { showQueueOverlay = !showQueueOverlay }
                Spacer(Modifier.width(6.dp))
                OutlinedButton(
                    onClick = onPickMediaFolder,
                    shape = RoundedCornerShape(8.dp),
                    contentPadding = PaddingValues(horizontal = 9.dp, vertical = 4.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Text("打开文件夹", fontSize = 11.5.sp)
                }
                Spacer(Modifier.width(6.dp))
                Button(
                    onClick = onPickLocalMedia,
                    shape = RoundedCornerShape(8.dp),
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Text("打开文件", fontSize = 11.5.sp)
                }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(PinShotColors.BorderSubtle))
        }

        // Video / Audio Cinema Viewport with Configurable Touch Gestures & Screen Lock
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .background(PinShotColors.Stage)
                .onSizeChanged { viewportWidthPx = it.width.toFloat().coerceAtLeast(1f) }
                .pointerInput(screenLocked, isInPipMode, playerPrefs) {
                    if (screenLocked || isInPipMode) return@pointerInput
                    var longPressBoosting = false
                    detectTapGestures(
                        onDoubleTap = { offset ->
                            val stepMs = playerPrefs.doubleTapSeekSec * 1000L
                            val cap = latestDurationMs.takeIf { it > 0L } ?: Long.MAX_VALUE
                            when {
                                offset.x < viewportWidthPx * 0.33f -> {
                                    val target = (player.currentPosition - stepMs).coerceAtLeast(0L)
                                    player.seekTo(target)
                                    onCurrentMsChanged(target)
                                    onHudTextChanged("快退 ${playerPrefs.doubleTapSeekSec} 秒")
                                }
                                offset.x > viewportWidthPx * 0.67f -> {
                                    val target = (player.currentPosition + stepMs).coerceAtMost(cap)
                                    player.seekTo(target)
                                    onCurrentMsChanged(target)
                                    onHudTextChanged("快进 ${playerPrefs.doubleTapSeekSec} 秒")
                                }
                                else -> {
                                    if (player.isPlaying) player.pause() else player.play()
                                }
                            }
                        },
                        onLongPress = {
                            onPreBoostSpeedChanged(latestSpeed)
                            longPressBoosting = true
                            val applied = playerController.setPlaybackSpeed(playerPrefs.longPressSpeed, playerPrefs.preservePitch)
                            onSpeedChanged(applied)
                            onHudTextChanged("长按极速 ${String.format(Locale.ROOT, "%.2f", applied)}×")
                        },
                        onPress = {
                            try {
                                tryAwaitRelease()
                            } finally {
                                if (longPressBoosting) {
                                    longPressBoosting = false
                                    val applied = playerController.setPlaybackSpeed(latestPreBoostSpeed, playerPrefs.preservePitch)
                                    onSpeedChanged(applied)
                                    onHudTextChanged("恢复原速 ${String.format(Locale.ROOT, "%.2f", applied)}×")
                                }
                            }
                        }
                    )
                }
                .pointerInput(screenLocked, isInPipMode, playerPrefs) {
                    if (screenLocked || isInPipMode) return@pointerInput
                    var startRatio = 0.5f
                    var totalDx = 0f
                    var totalDy = 0f
                    var startPos = 0L
                    var startVol = 100
                    var startBright = 0.75f
                    var lockedIntent = TouchGestureIntent.NONE
                    var pendingSeekMs: Long? = null
                    detectDragGestures(
                        onDragStart = { offset ->
                            startRatio = (offset.x / viewportWidthPx).coerceIn(0f, 1f)
                            totalDx = 0f
                            totalDy = 0f
                            startPos = player.currentPosition.coerceAtLeast(0L)
                            startVol = latestVolumePercent
                            startBright = activity?.window?.attributes?.screenBrightness?.takeIf { it in 0.05f..1.0f } ?: latestBrightness
                            lockedIntent = TouchGestureIntent.NONE
                            pendingSeekMs = null
                        },
                        onDragEnd = {
                            val target = pendingSeekMs
                            if (lockedIntent == TouchGestureIntent.SEEK && target != null) {
                                player.seekTo(target)
                                onCurrentMsChanged(target)
                            }
                            lockedIntent = TouchGestureIntent.NONE
                            pendingSeekMs = null
                        },
                        onDragCancel = {
                            lockedIntent = TouchGestureIntent.NONE
                            pendingSeekMs = null
                        },
                        onDrag = { change, dragAmount ->
                            change.consume()
                            totalDx += dragAmount.x
                            totalDy += dragAmount.y
                            if (lockedIntent == TouchGestureIntent.NONE) {
                                lockedIntent = SubtitleStudyEngine.classifyTouchGesture(totalDx, totalDy, startRatio)
                            }
                            when (lockedIntent) {
                                TouchGestureIntent.SEEK -> {
                                    val cap = latestDurationMs.takeIf { it > 0L } ?: Long.MAX_VALUE
                                    val deltaMs = (totalDx * 85f * playerPrefs.seekSensitivity).toLong()
                                    val target = (startPos + deltaMs).coerceIn(0L, cap)
                                    pendingSeekMs = target
                                    onHudTextChanged("手势定位 ${SubtitleStudyEngine.formatMsToClock(target)}")
                                }
                                TouchGestureIntent.BRIGHTNESS -> {
                                    when (playerPrefs.leftSwipeAction) {
                                        SwipeGestureAction.BRIGHTNESS -> {
                                            val next = (startBright - totalDy / 600f).coerceIn(0.05f, 1.0f)
                                            brightness = next
                                            activity?.window?.let { win ->
                                                val lp = win.attributes
                                                lp.screenBrightness = next
                                                win.attributes = lp
                                            }
                                            onHudTextChanged("屏幕亮度 ${(next * 100).toInt()}%")
                                        }
                                        SwipeGestureAction.VOLUME -> {
                                            val nextVol = (startVol - (totalDy / 3.5f).toInt()).coerceIn(0, playerPrefs.maxVolumePercent)
                                            val nextLast = if (nextVol > 0) nextVol else latestLastUnmutedVolume
                                            onVolumeChanged(nextVol, nextLast)
                                            playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                                            onHudTextChanged("音量 $nextVol%")
                                        }
                                        SwipeGestureAction.DISABLED -> Unit
                                    }
                                }
                                TouchGestureIntent.VOLUME -> {
                                    when (playerPrefs.rightSwipeAction) {
                                        SwipeGestureAction.VOLUME -> {
                                            val nextVol = (startVol - (totalDy / 3.5f).toInt()).coerceIn(0, playerPrefs.maxVolumePercent)
                                            val nextLast = if (nextVol > 0) nextVol else latestLastUnmutedVolume
                                            onVolumeChanged(nextVol, nextLast)
                                            playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                                            onHudTextChanged(if (nextVol > 100) "音量增益 $nextVol%" else "音量 $nextVol%")
                                        }
                                        SwipeGestureAction.BRIGHTNESS -> {
                                            val next = (startBright - totalDy / 600f).coerceIn(0.05f, 1.0f)
                                            brightness = next
                                            activity?.window?.let { win ->
                                                val lp = win.attributes
                                                lp.screenBrightness = next
                                                win.attributes = lp
                                            }
                                            onHudTextChanged("屏幕亮度 ${(next * 100).toInt()}%")
                                        }
                                        SwipeGestureAction.DISABLED -> Unit
                                    }
                                }
                                TouchGestureIntent.NONE -> Unit
                            }
                        }
                    )
                }
        ) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    val view = LayoutInflater.from(ctx).inflate(R.layout.pinshot_player_view, null) as PlayerView
                    view.player = player
                    playerController.applyAspectMode(view, playerPrefs.aspectMode)
                    playerController.applyVideoEnhanceEffect(view.videoSurfaceView, enhancePreset)
                    playerViewRef = view
                    view
                },
                update = { view ->
                    if (view.player !== player) view.player = player
                }
            )

            // Floating Screen Lock Button (hidden in PiP)
            if (!isInPipMode) {
                IconButton(
                    onClick = {
                        val nextLocked = !screenLocked
                        onScreenLockedChanged(nextLocked)
                        onHudTextChanged(if (nextLocked) "屏幕已防误触锁定（点击锁图标解锁）" else "屏幕已解锁")
                    },
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .padding(start = 10.dp)
                        .size(40.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(PinShotColors.Card.copy(alpha = 0.85f))
                        .border(1.dp, if (screenLocked) PinShotColors.BrandRing else PinShotColors.BorderSubtle, RoundedCornerShape(10.dp))
                ) {
                    Icon(
                        if (screenLocked) Icons.Default.Lock else Icons.Default.LockOpen,
                        contentDescription = if (screenLocked) "解锁屏幕" else "锁定屏幕防误触",
                        tint = if (screenLocked) PinShotColors.BrandText else PinShotColors.TextSecondary,
                        modifier = Modifier.size(18.dp)
                    )
                }
            }

            if (activeItem == null) {
                Column(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Box(
                        modifier = Modifier
                            .size(64.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .background(PinShotColors.BrandSoft)
                            .border(1.dp, PinShotColors.BrandRing, RoundedCornerShape(16.dp)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            Icons.Default.Movie,
                            contentDescription = null,
                            tint = PinShotColors.BrandText,
                            modifier = Modifier.size(30.dp)
                        )
                    }
                    Spacer(Modifier.height(14.dp))
                    Text(
                        "PinShot 全能影院与离线精听",
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        color = PinShotColors.TextPrimary,
                        textAlign = TextAlign.Center
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "支持所有常见视频与无损音频格式 · 左滑亮度 / 右滑音量 / 横滑定位 / 长按极速 / 外接键盘快捷键",
                        fontSize = 12.5.sp,
                        color = PinShotColors.TextMuted,
                        textAlign = TextAlign.Center
                    )
                    Spacer(Modifier.height(16.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(
                            onClick = onPickMediaFolder,
                            shape = RoundedCornerShape(10.dp)
                        ) {
                            Text("打开文件夹")
                        }
                        OutlinedButton(
                            onClick = onPickLocalMedia,
                            shape = RoundedCornerShape(10.dp)
                        ) {
                            Text("打开单个文件")
                        }
                    }
                }
            } else if (activeItem.assetKind == MediaAssetKind.AUDIO) {
                Column(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .fillMaxWidth(0.9f)
                        .clip(RoundedCornerShape(16.dp))
                        .background(PinShotColors.Card.copy(alpha = 0.94f))
                        .border(1.dp, PinShotColors.BorderSubtle, RoundedCornerShape(16.dp))
                        .padding(18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Icon(Icons.Default.VolumeUp, contentDescription = null, tint = PinShotColors.BrandText, modifier = Modifier.size(44.dp))
                    Spacer(Modifier.height(6.dp))
                    Text(activeItem.title, fontWeight = FontWeight.Bold, fontSize = 16.sp, color = PinShotColors.TextPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        "Hi-Res 全格式音乐 · ${activeItem.extension.uppercase()} · EQ: ${playerPrefs.eqPreset.label}",
                        fontSize = 12.sp,
                        color = PinShotColors.TextMuted
                    )
                    if (playerPrefs.showSyncedLyricsInAudio && subtitles.isNotEmpty()) {
                        Spacer(Modifier.height(10.dp))
                        LazyColumn(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(max = 170.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            items(subtitles, key = { it.id }) { cue ->
                                val isCur = activeCue?.id == cue.id
                                Column(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(if (isCur) PinShotColors.BrandSoft else Color.Transparent)
                                        .clickable { player.seekTo(cue.startMs) }
                                        .padding(horizontal = 8.dp, vertical = 5.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally
                                ) {
                                    Text(
                                        cue.primaryText,
                                        color = if (isCur) PinShotColors.TextPrimary else PinShotColors.TextMuted,
                                        fontWeight = if (isCur) FontWeight.Bold else FontWeight.Normal,
                                        fontSize = if (isCur) 14.sp else 12.5.sp
                                    )
                                    if (cue.secondaryText.isNotBlank()) {
                                        Text(cue.secondaryText, color = PinShotColors.BrandText, fontSize = 11.5.sp)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if (hudText.isNotEmpty() && !isInPipMode) {
                Surface(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 16.dp),
                    color = PinShotColors.Canvas.copy(alpha = 0.88f),
                    border = BorderStroke(1.dp, PinShotColors.BrandRing),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(
                        text = hudText,
                        color = PinShotColors.TextPrimary,
                        fontSize = 13.sp,
                        style = TextStyle(fontFeatureSettings = "tnum"),
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)
                    )
                }
            }

            // Actionable Playback Error Overlay with Retry CTA
            if (!playbackError.isNullOrBlank() && !isInPipMode) {
                Card(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .fillMaxWidth(0.88f),
                    shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, PinShotColors.Danger.copy(alpha = 0.7f)),
                    colors = CardDefaults.cardColors(containerColor = PinShotColors.Card.copy(alpha = 0.96f))
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        Text(
                            text = "无法播放当前媒体",
                            fontWeight = FontWeight.Bold,
                            fontSize = 15.sp,
                            color = PinShotColors.Danger
                        )
                        Text(
                            text = playbackError,
                            fontSize = 12.5.sp,
                            color = PinShotColors.TextSecondary
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Button(
                                onClick = onRetryPlayback,
                                shape = RoundedCornerShape(8.dp),
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("重试播放", fontSize = 12.5.sp)
                            }
                            OutlinedButton(
                                onClick = onDismissPlaybackError,
                                shape = RoundedCornerShape(8.dp),
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("关闭", fontSize = 12.5.sp)
                            }
                        }
                    }
                }
            }

            // Play Queue Overlay (with Folder Scan, ALL/AUDIO/VIDEO Filter, Search & 4 Repeat Modes)
            if (showQueueOverlay && !screenLocked && !isInPipMode) {
                Card(
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(10.dp)
                        .fillMaxWidth(0.90f)
                        .heightIn(max = 390.dp),
                    shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, PinShotColors.BorderStrong),
                    colors = CardDefaults.cardColors(containerColor = PinShotColors.Card.copy(alpha = 0.98f))
                ) {
                    Column(
                        modifier = Modifier.padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                "播放队列 (${queueItems.size}/$totalQueueCount)",
                                fontWeight = FontWeight.Bold,
                                fontSize = 13.5.sp,
                                color = PinShotColors.TextPrimary,
                                modifier = Modifier.weight(1f)
                            )
                            SmallActionPill("含子目录", active = includeSubfoldersInScan) { onToggleIncludeSubfolders() }
                            Spacer(Modifier.width(4.dp))
                            SmallActionPill("打开文件夹", active = true) { onPickMediaFolder() }
                            IconButton(onClick = { showQueueOverlay = false }, modifier = Modifier.size(28.dp)) {
                                Icon(Icons.Default.Close, contentDescription = "关闭播放队列", tint = PinShotColors.TextMuted, modifier = Modifier.size(16.dp))
                            }
                        }

                        // 4-Mode Playback Switcher: 列表循环 / 单曲循环 / 随机播放 / 顺序播放
                        Row(
                            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            MobileRepeatMode.entries.forEach { mode ->
                                SmallActionPill(
                                    text = mode.label,
                                    active = playerPrefs.repeatMode == mode
                                ) {
                                    onUpdatePrefs(playerPrefs.copy(repeatMode = mode))
                                    if (mode == MobileRepeatMode.SHUFFLE) onReshuffleQueue()
                                    onHudTextChanged("播放模式：${mode.label}")
                                }
                            }
                            if (playerPrefs.repeatMode == MobileRepeatMode.SHUFFLE && queueItems.size > 1) {
                                SmallActionPill("重洗牌") { onReshuffleQueue() }
                            }
                            if (totalQueueCount > 0) {
                                SmallActionPill("清空") { onClearQueue() }
                            }
                        }

                        // Kind Filter Pills: 全部 / 音频 / 视频
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            MediaQueueKindFilter.entries.forEach { kf ->
                                SmallActionPill(
                                    text = kf.label,
                                    active = queueKindFilter == kf
                                ) { onQueueKindFilterChanged(kf) }
                            }
                        }

                        OutlinedTextField(
                            value = queueSearchQuery,
                            onValueChange = onQueueSearchQueryChanged,
                            singleLine = true,
                            placeholder = { Text("搜索队列曲目 / 文件名 / 格式…", fontSize = 11.5.sp) },
                            modifier = Modifier.fillMaxWidth()
                        )

                        if (queueItems.isEmpty()) {
                            Text(
                                if (totalQueueCount == 0) "暂无队列，点击上方「打开文件夹」即可递归载入整个目录的音视频。"
                                else "当前筛选条件下没有匹配的音视频条目。",
                                fontSize = 12.sp,
                                color = PinShotColors.TextMuted
                            )
                        } else {
                            LazyColumn(
                                modifier = Modifier.heightIn(max = 185.dp),
                                verticalArrangement = Arrangement.spacedBy(4.dp)
                            ) {
                                items(queueItems, key = { it.id }) { q ->
                                    val isCur = q.id == activeItem?.id
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(8.dp))
                                            .background(if (isCur) PinShotColors.BrandPrimary else PinShotColors.Elevated)
                                            .clickable {
                                                onPlayQueueItem(q)
                                                showQueueOverlay = false
                                            }
                                            .padding(horizontal = 10.dp, vertical = 7.dp),
                                        verticalAlignment = Alignment.CenterVertically
                                    ) {
                                        Text(
                                            q.title,
                                            fontSize = 12.sp,
                                            color = if (isCur) Color.White else PinShotColors.TextPrimary,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f)
                                        )
                                        Spacer(Modifier.width(6.dp))
                                        Text(
                                            q.extension.uppercase(),
                                            fontSize = 10.5.sp,
                                            color = if (isCur) Color(0xFFDBEAFE) else PinShotColors.TextMuted
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Clickable Bilingual Subtitle Overlay
            if (activeCue != null && subtitleMode != "off" && !(activeItem?.assetKind == MediaAssetKind.AUDIO && playerPrefs.showSyncedLyricsInAudio)) {
                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 12.dp, vertical = 12.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF020617).copy(alpha = playerPrefs.subtitleBgAlpha))
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    if (subtitleMode != "secondary") {
                        FlowRow(horizontalArrangement = Arrangement.Center) {
                            activeCueTokens.forEach { tok ->
                                Text(
                                    text = tok.text,
                                    color = Color.White,
                                    fontSize = playerPrefs.subtitleFontSizeSp.sp,
                                    fontWeight = FontWeight.Bold,
                                    fontFamily = customSubtitleFont ?: FontFamily.Default,
                                    modifier = if (tok.clickable && !screenLocked && !isInPipMode) {
                                        Modifier.clickable {
                                            if (playerPrefs.pauseOnWordLookup) player.pause()
                                            if (playerPrefs.autoSpeakOnWordLookup) onSpeakWord(tok.normalizedWord)
                                            lookupSentence = activeCue.primaryText
                                            lookupTranslation = activeCue.secondaryText
                                            lookupHit = SubtitleStudyEngine.lookupWordOffline(tok.normalizedWord)
                                        }
                                    } else {
                                        Modifier
                                    }
                                )
                            }
                        }
                    }
                    if ((subtitleMode == "bilingual" || subtitleMode == "secondary") && activeCue.secondaryText.isNotBlank()) {
                        Spacer(Modifier.height(3.dp))
                        Text(
                            text = activeCue.secondaryText,
                            color = Color(0xFFBAE6FD),
                            fontSize = (playerPrefs.subtitleFontSizeSp - 3).coerceAtLeast(12).sp,
                            fontFamily = customSubtitleFont ?: FontFamily.Default
                        )
                    }
                }
            }

            // Instant Offline Word Lookup Popover
            val hit = lookupHit
            if (hit != null && !screenLocked && !isInPipMode) {
                Card(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .fillMaxWidth(0.9f),
                    colors = CardDefaults.cardColors(containerColor = PinShotColors.Card.copy(alpha = 0.97f)),
                    border = BorderStroke(1.dp, PinShotColors.BorderStrong),
                    shape = RoundedCornerShape(14.dp)
                ) {
                    Column(modifier = Modifier.padding(14.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "${hit.query}  ${hit.phonetic}  ${hit.pos}",
                                fontWeight = FontWeight.Bold,
                                color = PinShotColors.BrandText,
                                fontSize = 15.sp,
                                modifier = Modifier.weight(1f)
                            )
                            IconButton(onClick = { onSpeakWord(hit.lemma.ifBlank { hit.query }) }, modifier = Modifier.size(34.dp)) {
                                Icon(Icons.Default.VolumeUp, contentDescription = "英文朗读", tint = PinShotColors.BrandText, modifier = Modifier.size(18.dp))
                            }
                            IconButton(onClick = { lookupHit = null }, modifier = Modifier.size(34.dp)) {
                                Icon(Icons.Default.Close, contentDescription = "关闭查词弹窗", tint = PinShotColors.TextMuted, modifier = Modifier.size(18.dp))
                            }
                        }
                        Text(hit.meaningZh, fontSize = 13.5.sp, color = PinShotColors.TextPrimary)
                        if (lookupSentence.isNotBlank()) {
                            Spacer(Modifier.height(4.dp))
                            Text(lookupSentence, fontSize = 11.5.sp, color = PinShotColors.TextMuted)
                        }
                        Spacer(Modifier.height(10.dp))
                        Button(
                            onClick = {
                                onSaveVocabCard(
                                    VocabCardItem(
                                        id = "vc_${System.currentTimeMillis()}",
                                        word = hit.query,
                                        lemma = hit.lemma,
                                        phonetic = hit.phonetic,
                                        pos = hit.pos,
                                        meaningZh = hit.meaningZh,
                                        contextSentence = lookupSentence,
                                        contextTranslation = lookupTranslation,
                                        mediaTitle = activeItem?.title ?: "本地媒体",
                                        timestampMs = currentMs
                                    )
                                )
                                lookupHit = null
                            },
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("+ 加入精听生词本（支持 Anki 导出）")
                        }
                    }
                }
            }
        }

        // Bottom Controls (hidden when screenLocked or in PiP)
        if (!screenLocked && !isInPipMode) {
            Box(Modifier.fillMaxWidth().height(1.dp).background(PinShotColors.BorderSubtle))
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(PinShotColors.Card)
                    .padding(horizontal = 12.dp, vertical = 8.dp)
            ) {
                val sliderMax = durationMs.coerceAtLeast(1L).toFloat()
                val shownMs = if (isScrubbing) scrubMs else currentMs
                Slider(
                    value = shownMs.toFloat().coerceIn(0f, sliderMax),
                    onValueChange = {
                        onScrubbingChanged(true)
                        scrubMs = it.toLong()
                    },
                    onValueChangeFinished = {
                        val target = scrubMs.coerceIn(0L, durationMs.coerceAtLeast(0L))
                        onScrubbingChanged(false)
                        onCurrentMsChanged(target)
                        if (durationMs > 0L) player.seekTo(target)
                    },
                    valueRange = 0f..sliderMax,
                    modifier = Modifier.height(28.dp)
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    IconButton(onClick = { onPlayAdjacent(-1) }, modifier = Modifier.size(40.dp)) {
                        Icon(Icons.Default.SkipPrevious, contentDescription = "上一曲", tint = PinShotColors.TextPrimary)
                    }
                    Surface(
                        modifier = Modifier
                            .size(40.dp)
                            .clip(CircleShape)
                            .clickable { if (isPlaying) player.pause() else player.play() },
                        color = PinShotColors.BrandPrimary,
                        shape = CircleShape
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                if (isPlaying) Icons.Default.Pause else Icons.Default.PlayArrow,
                                contentDescription = "播放/暂停",
                                tint = Color.White,
                                modifier = Modifier.size(22.dp)
                            )
                        }
                    }
                    IconButton(onClick = { onPlayAdjacent(1) }, modifier = Modifier.size(40.dp)) {
                        Icon(Icons.Default.SkipNext, contentDescription = "下一曲", tint = PinShotColors.TextPrimary)
                    }
                    Text(
                        "${SubtitleStudyEngine.formatMsToClock(currentMs)} / ${SubtitleStudyEngine.formatMsToClock(durationMs)}",
                        fontSize = 11.5.sp,
                        color = PinShotColors.TextSecondary,
                        style = TextStyle(fontFeatureSettings = "tnum")
                    )
                    Spacer(Modifier.weight(1f))
                    SmallActionPill("-1F") {
                        val t = playerController.stepFrame(-1)
                        onCurrentMsChanged(t)
                        onHudTextChanged("逐帧 -1F (${SubtitleStudyEngine.formatMsToClock(t)})")
                    }
                    SmallActionPill("+1F") {
                        val t = playerController.stepFrame(1)
                        onCurrentMsChanged(t)
                        onHudTextChanged("逐帧 +1F (${SubtitleStudyEngine.formatMsToClock(t)})")
                    }
                    SmallActionPill("${String.format(Locale.ROOT, "%.2f", speed)}×", active = speed != 1.0f) {
                        val next = if (speed >= 2.5f) 0.5f else speed + 0.25f
                        val applied = playerController.setPlaybackSpeed(next, playerPrefs.preservePitch)
                        onSpeedChanged(applied)
                        onHudTextChanged("倍速 ${String.format(Locale.ROOT, "%.2f", applied)}×")
                    }
                }

                Spacer(Modifier.height(6.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    SmallActionPill(playerPrefs.repeatMode.label, active = playerPrefs.repeatMode != MobileRepeatMode.OFF) {
                        val next = playerPrefs.repeatMode.next()
                        onUpdatePrefs(playerPrefs.copy(repeatMode = next))
                        onHudTextChanged("循环模式：${next.label}")
                    }
                    SmallActionPill(playerPrefs.aspectMode.label) {
                        val next = playerPrefs.aspectMode.next()
                        onUpdatePrefs(playerPrefs.copy(aspectMode = next))
                        playerController.applyAspectMode(playerViewRef, next)
                        onHudTextChanged("画面比例：${next.label}")
                    }
                    SmallActionPill(playerPrefs.orientationMode.label) {
                        val next = playerPrefs.orientationMode.next()
                        onUpdatePrefs(playerPrefs.copy(orientationMode = next))
                        onHudTextChanged("屏幕方向：${next.label}")
                    }
                    SmallActionPill("画中画") {
                        onHudTextChanged(if (onEnterPip()) "已进入画中画" else "当前设备不支持画中画")
                    }
                    SmallActionPill(
                        when {
                            playerPrefs.sleepTimerMinutes == -1 -> "定时:播完停"
                            sleepRemainingSec > 0 -> "定时:${(sleepRemainingSec + 59) / 60}m"
                            else -> "睡眠定时"
                        },
                        active = playerPrefs.sleepTimerMinutes != 0
                    ) {
                        val cycle = listOf(0, 15, 30, 60, -1)
                        val next = cycle[(cycle.indexOf(playerPrefs.sleepTimerMinutes) + 1) % cycle.size]
                        onSetSleepTimerMinutes(next)
                        onHudTextChanged(
                            when (next) {
                                0 -> "睡眠定时已关闭"
                                -1 -> "定时：播完本曲 / 本集后暂停"
                                else -> "定时：$next 分钟后暂停"
                            }
                        )
                    }
                    SmallActionPill(if (abLoop.startMs >= 0) "A已设" else "设A点", accentGold = abLoop.startMs >= 0) {
                        onAbLoopChanged(abLoop.copy(startMs = currentMs))
                        onHudTextChanged("已设 A 点 ${SubtitleStudyEngine.formatMsToClock(currentMs)}")
                    }
                    SmallActionPill(if (abLoop.enabled) "停复读(${abLoop.repeatCount})" else "设B复读", accentGold = abLoop.enabled) {
                        if (abLoop.enabled) {
                            onAbLoopChanged(AbLoopState())
                            onHudTextChanged("已关闭 A-B 复读")
                        } else {
                            val a = if (abLoop.startMs >= 0) abLoop.startMs else (currentMs - 4_000L).coerceAtLeast(0L)
                            val b = currentMs.coerceAtLeast(a + 500L)
                            onAbLoopChanged(abLoop.copy(enabled = true, startMs = a, endMs = b, repeatCount = 0))
                            onHudTextChanged("A-B 精听复读已开启")
                        }
                    }
                    SmallActionPill("AI双语字幕") { onRunWhisper() }
                    SmallActionPill("AI翻译字幕") { onTranslateSubtitles() }
                    SmallActionPill("字幕/歌词") { onPickSubtitle() }
                    SmallActionPill(if (customSubtitleFontName.isNotEmpty()) "字体已载" else "外挂字体", active = customSubtitleFontName.isNotEmpty()) { onPickFont() }
                    SmallActionPill("画质:${enhancePreset.label}", active = enhancePreset != VideoEnhancePreset.ORIGINAL) {
                        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, entitlement)) {
                            onRequirePro("轻量画质增强为 Pro 专业版功能，请先解锁")
                        } else {
                            val values = VideoEnhancePreset.entries
                            val nextPreset = values[(enhancePreset.ordinal + 1) % values.size]
                            onEnhancePresetChanged(nextPreset)
                            playerController.applyVideoEnhanceEffect(playerViewRef?.videoSurfaceView, nextPreset)
                            onHudTextChanged("画质模式：${nextPreset.label}")
                        }
                    }
                    SmallActionPill("EQ:${playerPrefs.eqPreset.label}") {
                        val next = playerPrefs.eqPreset.next()
                        onUpdatePrefs(playerPrefs.copy(eqPreset = next))
                        onHudTextChanged("音效模式：${next.label}")
                    }
                    SmallActionPill(
                        when (subtitleMode) {
                            "bilingual" -> "字幕:双语"
                            "primary" -> "字幕:原文"
                            else -> "字幕:关"
                        },
                        active = subtitleMode != "off"
                    ) {
                        val nextSub = when (subtitleMode) {
                            "bilingual" -> "primary"
                            "primary" -> "off"
                            else -> "bilingual"
                        }
                        onSubtitleModeChanged(nextSub)
                    }
                }
            }
        }
    }
}

@Composable
private fun SmallActionPill(
    text: String,
    active: Boolean = false,
    accentGold: Boolean = false,
    onClick: () -> Unit
) {
    val bgColor = when {
        accentGold -> PinShotColors.ProBg
        active -> PinShotColors.BrandSoft
        else -> PinShotColors.Elevated
    }
    val borderColor = when {
        accentGold -> PinShotColors.ProBorder
        active -> PinShotColors.BrandRing
        else -> PinShotColors.BorderSubtle
    }
    val textColor = when {
        accentGold -> PinShotColors.ProText
        active -> PinShotColors.BrandText
        else -> PinShotColors.TextPrimary
    }
    Surface(
        modifier = Modifier
            .clip(RoundedCornerShape(8.dp))
            .clickable(onClick = onClick),
        shape = RoundedCornerShape(8.dp),
        color = bgColor,
        border = BorderStroke(1.dp, borderColor)
    ) {
        Text(
            text = text,
            color = textColor,
            fontSize = 11.5.sp,
            fontWeight = if (active || accentGold) FontWeight.SemiBold else FontWeight.Normal,
            style = TextStyle(fontFeatureSettings = "tnum"),
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
        )
    }
}

@Composable
private fun PosterWallTabScreen(
    posters: List<MediaPosterItem>,
    onPlay: (MediaPosterItem) -> Unit,
    onScanLocalDevice: () -> Unit,
    onPickLocalMedia: () -> Unit,
    onPickMediaFolder: () -> Unit,
    onOpenSources: () -> Unit
) {
    var filter by remember { mutableStateOf("ALL") }
    val filtered = remember(posters, filter) {
        when (filter) {
            "MOVIE" -> posters.filter { it.mediaType == ScrapedMediaType.MOVIE }
            "TV" -> posters.filter { it.mediaType == ScrapedMediaType.TV_EPISODE }
            "COURSE" -> posters.filter { it.mediaType == ScrapedMediaType.COURSE }
            "MUSIC" -> posters.filter { it.assetKind == MediaAssetKind.AUDIO }
            else -> posters
        }
    }
    val chipColors = FilterChipDefaults.filterChipColors(
        selectedContainerColor = PinShotColors.BrandSoft,
        selectedLabelColor = PinShotColors.BrandText,
        containerColor = PinShotColors.Card,
        labelColor = PinShotColors.TextSecondary
    )

    Column(modifier = Modifier.fillMaxSize().padding(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                Text("云盘 / NAS 刮削海报墙", fontSize = 19.sp, fontWeight = FontWeight.Bold, color = PinShotColors.TextPrimary)
                Text("已汇总 ${posters.size} 部本机与云端片源", fontSize = 12.sp, color = PinShotColors.TextMuted)
            }
            OutlinedButton(
                onClick = onScanLocalDevice,
                shape = RoundedCornerShape(8.dp),
                contentPadding = PaddingValues(horizontal = 9.dp, vertical = 4.dp)
            ) {
                Text("扫描本机", fontSize = 11.5.sp)
            }
            Spacer(Modifier.width(6.dp))
            OutlinedButton(
                onClick = onPickMediaFolder,
                shape = RoundedCornerShape(8.dp),
                contentPadding = PaddingValues(horizontal = 9.dp, vertical = 4.dp)
            ) {
                Text("打开文件夹", fontSize = 11.5.sp)
            }
            Spacer(Modifier.width(6.dp))
            Button(
                onClick = onPickLocalMedia,
                shape = RoundedCornerShape(8.dp),
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
            ) {
                Text("打开", fontSize = 11.5.sp)
            }
        }

        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            listOf("ALL" to "全部", "MOVIE" to "电影", "TV" to "剧集", "COURSE" to "网课精听", "MUSIC" to "无损音乐").forEach { (key, label) ->
                FilterChip(
                    selected = filter == key,
                    onClick = { filter = key },
                    colors = chipColors,
                    label = { Text(label, fontSize = 12.sp) }
                )
            }
        }

        Spacer(Modifier.height(10.dp))
        if (filtered.isEmpty()) {
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
                colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
            ) {
                Column(modifier = Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("海报墙暂无片源", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.TextPrimary)
                    Text(
                        "点击右上角「扫描本机」索引手机里的电影/网课/无损音乐，或在「云盘/NAS」页接入 WebDAV / SMB / Emby / Jellyfin / 主流网盘自动刮削封面与双语字幕。",
                        fontSize = 12.5.sp,
                        color = PinShotColors.TextMuted
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(onClick = onScanLocalDevice, shape = RoundedCornerShape(8.dp)) {
                            Text("扫描本机影音", fontSize = 12.sp)
                        }
                        OutlinedButton(onClick = onOpenSources, shape = RoundedCornerShape(8.dp)) {
                            Text("配置云盘 / NAS", fontSize = 12.sp)
                        }
                    }
                }
            }
        } else {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                items(filtered, key = { it.id }) { item ->
                    Card(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onPlay(item) },
                        shape = RoundedCornerShape(14.dp),
                        border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
                        colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
                    ) {
                        Row(
                            modifier = Modifier.padding(12.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(width = 52.dp, height = 74.dp)
                                    .clip(RoundedCornerShape(9.dp))
                                    .background(PinShotColors.Elevated)
                                    .border(1.dp, PinShotColors.BorderSubtle, RoundedCornerShape(9.dp)),
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(
                                    if (item.assetKind == MediaAssetKind.AUDIO) Icons.Default.VolumeUp else Icons.Default.Movie,
                                    contentDescription = null,
                                    tint = PinShotColors.BrandText
                                )
                            }
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(item.title, fontWeight = FontWeight.Bold, fontSize = 14.5.sp, color = PinShotColors.TextPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val badges = listOfNotNull(
                                    item.extension.uppercase(),
                                    item.resolution.takeIf { it.isNotEmpty() },
                                    item.hdrTag.takeIf { it.isNotEmpty() },
                                    item.audioTag.takeIf { it.isNotEmpty() },
                                    item.year?.toString()
                                ).joinToString(" · ")
                                Text(badges, fontSize = 11.5.sp, color = PinShotColors.BrandText)
                                if (item.overview.isNotBlank()) {
                                    Text(item.overview, fontSize = 11.5.sp, color = PinShotColors.TextMuted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                }
                            }
                            Spacer(Modifier.width(8.dp))
                            Button(
                                onClick = { onPlay(item) },
                                shape = RoundedCornerShape(8.dp),
                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp)
                            ) {
                                Text("播放", fontSize = 12.sp)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MediaSourcesTabScreen(
    sources: List<MediaSourceConfig>,
    entitlement: EntitlementSnapshot,
    onSaveSource: (MediaSourceConfig) -> Unit,
    onDeleteSource: (String) -> Unit,
    onScrapeSource: (MediaSourceConfig) -> Unit
) {
    var selectedKind by remember { mutableStateOf(MediaSourceKind.WEB_DAV) }
    var name by remember { mutableStateOf("客厅群晖片库") }
    var endpoint by remember { mutableStateOf("") }
    var rootPath by remember { mutableStateOf("/Movies") }
    var username by remember { mutableStateOf("") }
    var secret by remember { mutableStateOf("") }
    var tmdbApiKey by remember { mutableStateOf("") }
    var presetHint by remember { mutableStateOf(MediaSourceClient.PRESETS.first().hint) }
    var pendingDeleteSource by remember { mutableStateOf<MediaSourceConfig?>(null) }
    val chipColors = FilterChipDefaults.filterChipColors(
        selectedContainerColor = PinShotColors.BrandSoft,
        selectedLabelColor = PinShotColors.BrandText,
        containerColor = PinShotColors.Card,
        labelColor = PinShotColors.TextSecondary
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Column {
            Text("接入云盘 / NAS / 媒体服务器", fontSize = 19.sp, fontWeight = FontWeight.Bold, color = PinShotColors.TextPrimary)
            Spacer(Modifier.height(2.dp))
            Text(
                "当前状态：${entitlement.tierLabel} · 支持 WebDAV / SMB2-3 / Emby / Jellyfin / 主流网盘聚合",
                fontSize = 12.sp,
                color = PinShotColors.TextMuted
            )
        }

        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            MediaSourceClient.PRESETS.forEach { preset ->
                FilterChip(
                    selected = selectedKind == preset.kind,
                    onClick = {
                        selectedKind = preset.kind
                        name = preset.name.substringBefore("（")
                        rootPath = preset.rootPlaceholder
                        presetHint = preset.hint
                    },
                    colors = chipColors,
                    label = { Text(preset.name.substringBefore("（"), fontSize = 11.5.sp) }
                )
            }
        }

        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(presetHint, fontSize = 12.sp, color = PinShotColors.BrandText)
                OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("片库名称") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(value = endpoint, onValueChange = { endpoint = it }, label = { Text("服务器地址 (推荐 HTTPS 或 smb://)") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(value = rootPath, onValueChange = { rootPath = it }, label = { Text("起始路径 (默认 /Movies)") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(value = username, onValueChange = { username = it }, label = { Text("用户名 (Emby/Jellyfin 可留空)") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(
                    value = secret,
                    onValueChange = { secret = it },
                    label = { Text("密码或 API Key") },
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
                OutlinedTextField(value = tmdbApiKey, onValueChange = { tmdbApiKey = it }, label = { Text("TMDB API Key（可选，自动补全高清海报与简介）") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                Button(
                    onClick = {
                        val cfg = MediaSourceConfig(
                            id = "src_${System.currentTimeMillis()}",
                            name = name.ifBlank { "我的片库" },
                            kind = selectedKind,
                            endpoint = endpoint.trim(),
                            rootPath = rootPath.ifBlank { "/" },
                            username = username.trim(),
                            secret = secret.trim(),
                            tmdbApiKey = tmdbApiKey.trim()
                        )
                        onSaveSource(cfg)
                        secret = ""
                    },
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("保存媒体源")
                }
            }
        }

        if (sources.isNotEmpty()) {
            Text("已配置片源 (${sources.size})", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.TextPrimary)
            sources.forEach { src ->
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
                    colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
                ) {
                    Row(
                        modifier = Modifier.padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text("${src.name} [${src.kind.label}]", fontWeight = FontWeight.Bold, fontSize = 13.5.sp, color = PinShotColors.TextPrimary)
                            Text("${src.endpoint} · ${src.itemCount} 部", fontSize = 11.5.sp, color = PinShotColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Spacer(Modifier.width(8.dp))
                        Button(onClick = { onScrapeSource(src) }, shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)) {
                            Text("刮削", fontSize = 12.sp)
                        }
                        Spacer(Modifier.width(6.dp))
                        OutlinedButton(onClick = { pendingDeleteSource = src }, shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)) {
                            Text("删除", fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }

    val sourceToDelete = pendingDeleteSource
    if (sourceToDelete != null) {
        AlertDialog(
            onDismissRequest = { pendingDeleteSource = null },
            title = { Text("确认删除媒体源") },
            text = { Text("确定删除「${sourceToDelete.name}」吗？该媒体源的加密凭据及已刮削海报索引将被一并移除。") },
            confirmButton = {
                TextButton(onClick = {
                    pendingDeleteSource = null
                    onDeleteSource(sourceToDelete.id)
                }) {
                    Text("确认删除", color = PinShotColors.Danger)
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDeleteSource = null }) {
                    Text("取消")
                }
            }
        )
    }
}

@Composable
private fun StudySettingsAndProTabScreen(
    entitlement: EntitlementSnapshot,
    playerPrefs: MobilePlayerPreferences,
    studioPrefs: StudioAppPreferences,
    cloudConfig: CloudUploadConfig,
    storeOffers: List<StoreProductOffer>,
    vocabCards: List<VocabCardItem>,
    whisperBridgeUrl: String,
    translateEndpoint: String,
    translateApiKey: String,
    translateModel: String,
    installedWhisperModels: Set<String>,
    modelDownloadPct: Pair<String, Int>?,
    onUpdatePrefs: (MobilePlayerPreferences) -> Unit,
    onUpdateStudioPrefs: (StudioAppPreferences) -> Unit,
    onSaveCloudConfig: (CloudUploadConfig) -> Unit,
    onExportBackup: () -> String,
    onImportBackup: (String) -> Result<String>,
    onCopyText: (String, String) -> Unit,
    onNotify: (String) -> Unit,
    onPurchaseStoreProduct: (String) -> Unit,
    onRestorePurchases: () -> Unit,
    onSaveAiConfig: (String, String, String, String) -> Unit,
    onDownloadModel: (WhisperModelSpec) -> Unit,
    onDeleteVocab: (String) -> Unit,
    onExportAnki: () -> Unit,
    onExportMarkdown: () -> Unit,
    onStartTrial: () -> Unit,
    onActivateCode: (String) -> Unit,
    telemetryOptOut: Boolean,
    onToggleTelemetryOptOut: (Boolean) -> Unit,
    onOpenWebUrl: (String) -> Unit,
    onClearAllLocalData: () -> Unit
) {
    var whUrl by remember(whisperBridgeUrl) { mutableStateOf(whisperBridgeUrl) }
    var trUrl by remember(translateEndpoint) { mutableStateOf(translateEndpoint) }
    var trKey by remember(translateApiKey) { mutableStateOf(translateApiKey) }
    var trModel by remember(translateModel) { mutableStateOf(translateModel) }
    var licenseInput by remember { mutableStateOf("") }
    var showShortcutGuide by remember { mutableStateOf(false) }
    var pendingDeleteVocab by remember { mutableStateOf<VocabCardItem?>(null) }
    var showClearAllDialog by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // 1. Pro Membership Card (Google Play Billing in `play` flavor vs Direct Code in `direct` flavor)
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, if (entitlement.isPro || entitlement.isTrialActive) PinShotColors.ProBorder else PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "PinShot 会员权益",
                        fontWeight = FontWeight.Bold,
                        fontSize = 16.sp,
                        color = PinShotColors.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (entitlement.isPro || entitlement.isTrialActive) PinShotColors.ProBg else PinShotColors.Elevated,
                        border = BorderStroke(1.dp, if (entitlement.isPro || entitlement.isTrialActive) PinShotColors.ProBorder else PinShotColors.BorderSubtle)
                    ) {
                        Text(
                            text = entitlement.tierLabel,
                            color = if (entitlement.isPro || entitlement.isTrialActive) PinShotColors.ProText else PinShotColors.TextSecondary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 3.dp)
                        )
                    }
                }
                Text(
                    "免费版永久包含全格式视频/音频播放、外挂字幕、手势调速与逐帧步进；Pro 专业版解锁离线 AI 双语字幕精听、云盘/NAS 刮削海报墙与画质增强/外挂字体。",
                    fontSize = 12.sp,
                    color = PinShotColors.TextSecondary
                )

                if (BuildConfig.IS_PLAY_STORE) {
                    // Google Play Payments Policy compliant UI (ONLY Google Play Billing + Restore + Terms)
                    if (storeOffers.isEmpty()) {
                        Text(
                            "正在向 Google Play 商店获取实时价格方案，请确认已登录 Google 账号...",
                            fontSize = 11.5.sp,
                            color = Color(0xFF94A3B8)
                        )
                    } else {
                        storeOffers.forEach { offer ->
                            Button(
                                onClick = { onPurchaseStoreProduct(offer.productId) },
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF2563EB)),
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                val badge = if (offer.isSubscription && offer.hasFreeTrial) "（含免费试用）" else ""
                                Text("${offer.title}$badge · ${offer.formattedPrice}")
                            }
                        }
                    }
                    OutlinedButton(onClick = onRestorePurchases, modifier = Modifier.fillMaxWidth()) {
                        Text("恢复 Google Play 购买记录")
                    }
                    val trialDisclosure = if (storeOffers.any { it.isSubscription && it.hasFreeTrial }) {
                        "订阅说明：符合条件的新用户按年订阅可享免费试用，试用结束后自动按年续费；您可随时在 Google Play 商店 → 付款和订阅中取消；永久买断为一次性付费。"
                    } else {
                        "订阅说明：按年订阅将在到期前自动续费，您可随时在 Google Play 商店 → 付款和订阅中管理或取消；永久买断为一次性付费。"
                    }
                    Text(
                        trialDisclosure,
                        fontSize = 11.sp,
                        color = Color(0xFF94A3B8)
                    )
                } else {
                    if (!entitlement.isPro && !entitlement.isTrialActive) {
                        Button(
                            onClick = onStartTrial,
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF2563EB)),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("立即开启 7 天全功能 Pro 免费体验")
                        }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = licenseInput,
                            onValueChange = { licenseInput = it },
                            label = { Text("输入跨端激活码 (PS- / FWP- 全家桶通票)") },
                            modifier = Modifier.weight(1f),
                            singleLine = true
                        )
                        Button(onClick = { onActivateCode(licenseInput) }) {
                            Text("激活")
                        }
                    }
                    Text(
                        "支持单品激活码（PS-XXXX-...）及 FWPT 全家桶通票（FWP-XXXX-... / FWPT-XXXX-...）。",
                        fontSize = 11.sp,
                        color = PinShotColors.TextMuted
                    )
                }
            }
        }

        // 1b. Studio Desktop-Parity Settings: Unified Tier Matrix, Export/Naming, BYO Cloud Host, Backup & Offline Legal Reader
        StudioSettingsExtensionCards(
            studioPrefs = studioPrefs,
            cloudConfig = cloudConfig,
            onUpdateStudioPrefs = onUpdateStudioPrefs,
            onSaveCloudConfig = onSaveCloudConfig,
            onExportBackup = onExportBackup,
            onImportBackup = onImportBackup,
            onCopyText = onCopyText,
            onNotify = onNotify
        )

        // 2. Comprehensive Playback & Touch Gesture Settings (PotPlayer / Infuse / Poweramp style)
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("播放操控与手势偏好设置", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.BrandText)

                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("双击快进 / 快退步长", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill("${playerPrefs.doubleTapSeekSec} 秒") {
                        val opts = listOf(5, 10, 15, 30)
                        val next = opts[(opts.indexOf(playerPrefs.doubleTapSeekSec) + 1) % opts.size]
                        onUpdatePrefs(playerPrefs.copy(doubleTapSeekSec = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("长按屏幕临时极速", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill("${playerPrefs.longPressSpeed}×") {
                        val opts = listOf(1.5f, 2.0f, 2.5f, 3.0f)
                        val next = opts[(opts.indexOf(playerPrefs.longPressSpeed) + 1) % opts.size]
                        onUpdatePrefs(playerPrefs.copy(longPressSpeed = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("左侧上下滑动手势", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill(playerPrefs.leftSwipeAction.label) {
                        val vals = SwipeGestureAction.entries
                        val next = vals[(playerPrefs.leftSwipeAction.ordinal + 1) % vals.size]
                        onUpdatePrefs(playerPrefs.copy(leftSwipeAction = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("右侧上下滑动手势", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill(playerPrefs.rightSwipeAction.label) {
                        val vals = SwipeGestureAction.entries
                        val next = vals[(playerPrefs.rightSwipeAction.ordinal + 1) % vals.size]
                        onUpdatePrefs(playerPrefs.copy(rightSwipeAction = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("自动跳过片头（追剧）", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill(if (playerPrefs.skipIntroSec == 0) "关闭" else "${playerPrefs.skipIntroSec} 秒") {
                        val opts = listOf(0, 60, 90, 120)
                        val next = opts[(opts.indexOf(playerPrefs.skipIntroSec) + 1) % opts.size]
                        onUpdatePrefs(playerPrefs.copy(skipIntroSec = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("自动跳过片尾", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill(if (playerPrefs.skipOutroSec == 0) "关闭" else "${playerPrefs.skipOutroSec} 秒") {
                        val opts = listOf(0, 60, 90, 120)
                        val next = opts[(opts.indexOf(playerPrefs.skipOutroSec) + 1) % opts.size]
                        onUpdatePrefs(playerPrefs.copy(skipOutroSec = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("音量增益上限", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill("${playerPrefs.maxVolumePercent}%") {
                        val opts = listOf(100, 150, 200)
                        val next = opts[(opts.indexOf(playerPrefs.maxVolumePercent) + 1) % opts.size]
                        onUpdatePrefs(playerPrefs.copy(maxVolumePercent = next))
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("字幕字号 (${playerPrefs.subtitleFontSizeSp}sp)", fontSize = 13.sp, modifier = Modifier.weight(1f))
                    SmallActionPill("A-") {
                        onUpdatePrefs(playerPrefs.copy(subtitleFontSizeSp = (playerPrefs.subtitleFontSizeSp - 2).coerceAtLeast(12)))
                    }
                    Spacer(Modifier.width(6.dp))
                    SmallActionPill("A+") {
                        onUpdatePrefs(playerPrefs.copy(subtitleFontSizeSp = (playerPrefs.subtitleFontSizeSp + 2).coerceAtMost(32)))
                    }
                }

                SettingSwitchRow("自动断点续播", playerPrefs.autoResume) { onUpdatePrefs(playerPrefs.copy(autoResume = it)) }
                SettingSwitchRow("播完自动连播下一集/下一曲", playerPrefs.autoPlayNext) { onUpdatePrefs(playerPrefs.copy(autoPlayNext = it)) }
                SettingSwitchRow("后台继续播放音频（切后台 / 锁屏不中断）", playerPrefs.backgroundAudioEnabled) { onUpdatePrefs(playerPrefs.copy(backgroundAudioEnabled = it)) }
                SettingSwitchRow("变速不变调（精听人声自然）", playerPrefs.preservePitch) { onUpdatePrefs(playerPrefs.copy(preservePitch = it)) }
                SettingSwitchRow("播放时保持屏幕常亮", playerPrefs.keepScreenOn) { onUpdatePrefs(playerPrefs.copy(keepScreenOn = it)) }
                SettingSwitchRow("音频模式显示同步滚动歌词", playerPrefs.showSyncedLyricsInAudio) { onUpdatePrefs(playerPrefs.copy(showSyncedLyricsInAudio = it)) }
                SettingSwitchRow("点击字幕查词自动暂停", playerPrefs.pauseOnWordLookup) { onUpdatePrefs(playerPrefs.copy(pauseOnWordLookup = it)) }
                SettingSwitchRow("查词自动美音朗读", playerPrefs.autoSpeakOnWordLookup) { onUpdatePrefs(playerPrefs.copy(autoSpeakOnWordLookup = it)) }

                OutlinedButton(
                    onClick = { showShortcutGuide = !showShortcutGuide },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (showShortcutGuide) "收起外接键盘快捷键大全" else "查看外接键盘 / 平板快捷键大全 (${HardwareShortcutAction.entries.size} 项)")
                }

                if (showShortcutGuide) {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("额外支持数字键 0–9 跳 0%–90% 及蓝牙耳机/锁屏媒体按键", fontSize = 11.sp, color = PinShotColors.TextMuted)
                        HardwareShortcutAction.entries.forEach { act ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(PinShotColors.Elevated)
                                    .padding(horizontal = 10.dp, vertical = 6.dp)
                            ) {
                                Text(act.label, fontSize = 12.sp, color = PinShotColors.TextPrimary, modifier = Modifier.weight(1f))
                                Text(act.keyHint, fontSize = 11.5.sp, color = PinShotColors.BrandText, fontWeight = FontWeight.Medium)
                            }
                        }
                    }
                }
            }
        }

        // 3. Offline Whisper Models & AI Bilingual Subtitle Config
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Default.Subtitles, contentDescription = null, tint = PinShotColors.BrandText)
                    Spacer(Modifier.width(6.dp))
                    Text("本地离线语音转录模型 & 双语翻译配置", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.TextPrimary)
                }

                WhisperAndEntitlementCore.WHISPER_MODELS.forEach { spec ->
                    val installed = spec.id in installedWhisperModels
                    val pct = if (modelDownloadPct?.first == spec.id) modelDownloadPct.second else null
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(PinShotColors.Elevated)
                            .border(1.dp, PinShotColors.BorderSubtle, RoundedCornerShape(10.dp))
                            .padding(10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(spec.label, fontWeight = FontWeight.SemiBold, fontSize = 13.sp, color = PinShotColors.TextPrimary)
                            Text(spec.description, fontSize = 11.sp, color = PinShotColors.TextMuted)
                        }
                        if (installed) {
                            Text("已下载", color = PinShotColors.Success, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        } else if (pct != null) {
                            Text("$pct%", color = PinShotColors.BrandText, fontSize = 12.sp, style = TextStyle(fontFeatureSettings = "tnum"))
                        } else {
                            OutlinedButton(onClick = { onDownloadModel(spec) }, shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp)) {
                                Text("下载", fontSize = 12.sp)
                            }
                        }
                    }
                }

                OutlinedTextField(value = whUrl, onValueChange = { whUrl = it }, label = { Text("局域网 PinShot PC / 本机离线语音转录服务地址") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(value = trUrl, onValueChange = { trUrl = it }, label = { Text("双语翻译 API (Ollama / OpenAI / DeepSeek)") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(value = trModel, onValueChange = { trModel = it }, label = { Text("翻译模型名 (如 qwen2.5:7b)") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                OutlinedTextField(
                    value = trKey,
                    onValueChange = { trKey = it },
                    label = { Text("翻译 API Key（本地 Ollama 可留空）") },
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
                Button(onClick = { onSaveAiConfig(whUrl, trUrl, trKey, trModel) }, modifier = Modifier.fillMaxWidth()) {
                    Text("保存 AI 双语字幕配置")
                }
            }
        }

        // 4. Vocabulary Notebook
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("精听生词本 (${vocabCards.size})", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.TextPrimary, modifier = Modifier.weight(1f))
                    OutlinedButton(onClick = onExportAnki, enabled = vocabCards.isNotEmpty(), shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                        Text("复制 Anki", fontSize = 11.5.sp)
                    }
                    Spacer(Modifier.width(6.dp))
                    OutlinedButton(onClick = onExportMarkdown, enabled = vocabCards.isNotEmpty(), shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                        Text("复制 MD", fontSize = 11.5.sp)
                    }
                }
                if (vocabCards.isEmpty()) {
                    Text("播放英文视频或网课时，直接点击字幕里的英文单词即可离线查词并收藏到生词本。", fontSize = 12.sp, color = PinShotColors.TextMuted)
                } else {
                    vocabCards.forEach { card ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(PinShotColors.Elevated)
                                .border(1.dp, PinShotColors.BorderSubtle, RoundedCornerShape(10.dp))
                                .padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text("${card.word}  ${card.phonetic}  ${card.pos}", fontWeight = FontWeight.Bold, color = PinShotColors.BrandText, fontSize = 13.5.sp)
                                Text(card.meaningZh, fontSize = 12.5.sp, color = PinShotColors.TextPrimary)
                                if (card.contextSentence.isNotBlank()) {
                                    Text(card.contextSentence, fontSize = 11.sp, color = PinShotColors.TextMuted)
                                }
                            }
                            Spacer(Modifier.width(8.dp))
                            OutlinedButton(onClick = { pendingDeleteVocab = card }, shape = RoundedCornerShape(8.dp), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                                Text("删除", fontSize = 11.sp)
                            }
                        }
                    }
                }
            }
        }

        // 5. Privacy Policy, Terms & Data Control (Google Play Data Safety Compliance)
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, PinShotColors.BorderSubtle),
            colors = CardDefaults.cardColors(containerColor = PinShotColors.Card)
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("隐私安全与合规（fwpt.cn）", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = PinShotColors.TextPrimary)
                Text(
                    "PinShot 遵循本地离线优先原则：不收集、不上传用户媒体文件、播放记录与 NAS 凭据。联系支持：admin@fwpt.cn",
                    fontSize = 11.5.sp,
                    color = PinShotColors.TextMuted
                )
                SettingSwitchRow(
                    label = "退出匿名版本兼容与活跃度统计（关闭设备心跳）",
                    checked = telemetryOptOut,
                    onCheckedChange = onToggleTelemetryOptOut
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { onOpenWebUrl("https://fwpt.cn/pinshot-privacy.html") }, shape = RoundedCornerShape(8.dp), modifier = Modifier.weight(1f)) {
                        Text("隐私政策", fontSize = 12.sp)
                    }
                    OutlinedButton(onClick = { onOpenWebUrl("https://fwpt.cn/pinshot-terms.html") }, shape = RoundedCornerShape(8.dp), modifier = Modifier.weight(1f)) {
                        Text("用户协议", fontSize = 12.sp)
                    }
                }
                OutlinedButton(
                    onClick = { showClearAllDialog = true },
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("一键清除本机全部数据与片源凭据", color = PinShotColors.Danger, fontSize = 12.sp)
                }
            }
        }
    }

    val vocabToDelete = pendingDeleteVocab
    if (vocabToDelete != null) {
        AlertDialog(
            onDismissRequest = { pendingDeleteVocab = null },
            title = { Text("确认删除生词卡片") },
            text = { Text("确定从精听生词本中删除「${vocabToDelete.word}」吗？") },
            confirmButton = {
                TextButton(onClick = {
                    pendingDeleteVocab = null
                    onDeleteVocab(vocabToDelete.id)
                }) {
                    Text("确认删除", color = PinShotColors.Danger)
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDeleteVocab = null }) {
                    Text("取消")
                }
            }
        )
    }

    if (showClearAllDialog) {
        AlertDialog(
            onDismissRequest = { showClearAllDialog = false },
            title = { Text("确认清除本机全部数据") },
            text = { Text("此操作将永久删除已保存的云盘/NAS 凭据、海报墙索引、离线语音模型、生词本及播放偏好设置，且无法撤销。") },
            confirmButton = {
                TextButton(onClick = {
                    showClearAllDialog = false
                    onClearAllLocalData()
                }) {
                    Text("确认清除", color = PinShotColors.Danger)
                }
            },
            dismissButton = {
                TextButton(onClick = { showClearAllDialog = false }) {
                    Text("取消")
                }
            }
        )
    }
}

@Composable
private fun SettingSwitchRow(label: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, fontSize = 13.sp, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

private fun copyTextToClipboard(context: Context, label: String, text: String) {
    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
    cm.setPrimaryClip(ClipData.newPlainText(label, text))
}

private fun shareFileSafely(
    context: Context,
    file: File,
    mimeType: String,
    onError: (String) -> Unit
) {
    val first = StudioBitmapEngine.shareFile(context, file, mimeType, "分享文档")
    if (first.isSuccess) return
    val fallback = runCatching {
        val safeName = file.name.ifBlank { "pinshot_doc" }
        val tmp = File(context.cacheDir, "share_${System.currentTimeMillis()}_$safeName")
        file.copyTo(tmp, overwrite = true)
        StudioBitmapEngine.shareFile(context, tmp, mimeType, "分享文档").getOrThrow()
    }
    fallback.onFailure { err ->
        onError("系统分享失败：${err.message ?: "无法读取文件"}")
    }
}

private fun queryUriDisplayName(context: Context, uri: Uri): String? {
    return runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() } else null
        }
    }.getOrNull()
}

private fun readBoundedUriText(context: Context, uri: Uri, maxBytes: Int): String {
    val out = ByteArrayOutputStream()
    context.contentResolver.openInputStream(uri)?.use { input ->
        val buf = ByteArray(16 * 1024)
        var total = 0
        while (true) {
            val n = input.read(buf)
            if (n <= 0) break
            total += n
            if (total > maxBytes) error("字幕文件超过 ${maxBytes / 1024 / 1024} MB 限制")
            out.write(buf, 0, n)
        }
    } ?: error("无法打开所选字幕文件")
    return out.toString(Charsets.UTF_8.name())
}

private fun loadAndMigrateSecret(
    prefs: android.content.SharedPreferences,
    secretStore: SecureSecretStore,
    key: String
): String {
    val encrypted = secretStore.getSecret(key)
    if (encrypted.isNotEmpty()) return encrypted
    val legacy = prefs.getString(key, "") ?: ""
    if (legacy.isNotEmpty()) {
        secretStore.putSecret(key, legacy)
        prefs.edit().remove(key).apply()
    }
    return legacy
}

private fun persistSources(
    prefs: android.content.SharedPreferences,
    secretStore: SecureSecretStore,
    list: List<MediaSourceConfig>
) {
    val arr = JSONArray()
    list.forEach { s ->
        // Store credentials exclusively in hardware-backed Android Keystore (never in plaintext JSON)
        secretStore.putSecret("src_sec_${s.id}", s.secret)
        secretStore.putSecret("src_tmdb_${s.id}", s.tmdbApiKey)
        arr.put(
            JSONObject().apply {
                put("id", s.id)
                put("name", s.name)
                put("kind", s.kind.name)
                put("endpoint", s.endpoint)
                put("rootPath", s.rootPath)
                put("username", s.username)
                put("itemCount", s.itemCount)
            }
        )
    }
    prefs.edit().putString("media_sources_json", arr.toString()).apply()
}

private fun loadSavedSources(
    prefs: android.content.SharedPreferences,
    secretStore: SecureSecretStore
): List<MediaSourceConfig> {
    val raw = prefs.getString("media_sources_json", "") ?: ""
    if (raw.isBlank()) return emptyList()
    var needsMigrationRewrite = false
    val loaded = runCatching {
        val arr = JSONArray(raw)
        (0 until arr.length()).mapNotNull { idx ->
            val o = arr.optJSONObject(idx) ?: return@mapNotNull null
            val id = o.optString("id")
            if (id.isBlank()) return@mapNotNull null
            val legacySecret = o.optString("secret", "")
            val legacyTmdb = o.optString("tmdbApiKey", "")
            if (legacySecret.isNotEmpty() || legacyTmdb.isNotEmpty()) {
                needsMigrationRewrite = true
            }
            val sec = secretStore.getSecret("src_sec_$id").ifEmpty { legacySecret }
            val tmdb = secretStore.getSecret("src_tmdb_$id").ifEmpty { legacyTmdb }
            MediaSourceConfig(
                id = id,
                name = o.optString("name"),
                kind = runCatching { MediaSourceKind.valueOf(o.optString("kind")) }.getOrDefault(MediaSourceKind.WEB_DAV),
                endpoint = o.optString("endpoint"),
                rootPath = o.optString("rootPath", "/"),
                username = o.optString("username", ""),
                secret = sec,
                tmdbApiKey = tmdb,
                itemCount = o.optInt("itemCount", 0)
            )
        }
    }.getOrDefault(emptyList())
    if (needsMigrationRewrite) {
        persistSources(prefs, secretStore, loaded)
    }
    return loaded
}

private fun persistVocab(prefs: android.content.SharedPreferences, list: List<VocabCardItem>) {
    val arr = JSONArray()
    list.forEach { c ->
        arr.put(
            JSONObject().apply {
                put("id", c.id)
                put("word", c.word)
                put("lemma", c.lemma)
                put("phonetic", c.phonetic)
                put("pos", c.pos)
                put("meaningZh", c.meaningZh)
                put("contextSentence", c.contextSentence)
                put("contextTranslation", c.contextTranslation)
                put("mediaTitle", c.mediaTitle)
                put("timestampMs", c.timestampMs)
                put("mastered", c.mastered)
            }
        )
    }
    prefs.edit().putString("vocab_cards_json", arr.toString()).apply()
}

private data class StartupAppData(
    val entitlement: EntitlementSnapshot,
    val playerPrefs: MobilePlayerPreferences,
    val sources: List<MediaSourceConfig>,
    val vocabCards: List<VocabCardItem>,
    val whisperBridgeUrl: String,
    val telemetryOptOut: Boolean,
    val translateEndpoint: String,
    val translateApiKey: String,
    val translateModel: String,
    val installedModels: Set<String>,
    val studioHistory: List<HistoryRecordItem>,
    val stagingShelf: List<StagingShelfItem>,
    val pins: List<PinCardItem>,
    val pinGroups: List<PinGroupItem>,
    val clipboardEntries: List<ClipboardEntryItem>,
    val swatches: List<ColorSwatchItem>,
    val cloudUploadConfig: CloudUploadConfig,
    val studioPrefs: StudioAppPreferences
)

private fun loadSavedVocab(prefs: android.content.SharedPreferences): List<VocabCardItem> {
    val raw = prefs.getString("vocab_cards_json", "") ?: ""
    if (raw.isBlank()) return emptyList()
    return runCatching {
        val arr = JSONArray(raw)
        (0 until arr.length()).mapNotNull { idx ->
            val o = arr.optJSONObject(idx) ?: return@mapNotNull null
            VocabCardItem(
                id = o.optString("id"),
                word = o.optString("word"),
                lemma = o.optString("lemma"),
                phonetic = o.optString("phonetic"),
                pos = o.optString("pos"),
                meaningZh = o.optString("meaningZh"),
                contextSentence = o.optString("contextSentence"),
                contextTranslation = o.optString("contextTranslation"),
                mediaTitle = o.optString("mediaTitle"),
                timestampMs = o.optLong("timestampMs", 0L),
                mastered = o.optBoolean("mastered", false)
            )
        }
    }.getOrDefault(emptyList())
}
