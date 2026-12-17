package cn.fwpt.pinshot.mobile.ui

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.net.Uri
import android.provider.Settings
import android.speech.tts.TextToSpeech
import android.view.LayoutInflater
import android.view.WindowManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bookmark
import androidx.compose.material.icons.filled.Cloud
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Subtitles
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.PlayerView
import cn.fwpt.pinshot.mobile.BuildConfig
import cn.fwpt.pinshot.mobile.R
import cn.fwpt.pinshot.mobile.billing.PlayBillingManager
import cn.fwpt.pinshot.mobile.billing.StoreProductOffer
import cn.fwpt.pinshot.mobile.core.AbLoopState
import cn.fwpt.pinshot.mobile.core.BilingualSubtitleCue
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.HardwareShortcutAction
import cn.fwpt.pinshot.mobile.core.MediaAssetKind
import cn.fwpt.pinshot.mobile.core.MediaFormatCatalog
import cn.fwpt.pinshot.mobile.core.MediaPosterItem
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MediaSourceConfig
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.MobileOrientationMode
import cn.fwpt.pinshot.mobile.core.MobilePlayerPreferences
import cn.fwpt.pinshot.mobile.core.MobileRepeatMode
import cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.ScrapedMediaType
import cn.fwpt.pinshot.mobile.core.SubtitleStudyEngine
import cn.fwpt.pinshot.mobile.core.SwipeGestureAction
import cn.fwpt.pinshot.mobile.core.TouchGestureIntent
import cn.fwpt.pinshot.mobile.core.VocabCardItem
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import cn.fwpt.pinshot.mobile.core.WhisperModelSpec
import cn.fwpt.pinshot.mobile.core.WordLookupResult
import cn.fwpt.pinshot.mobile.player.UniversalPlayerController
import cn.fwpt.pinshot.mobile.player.VideoEnhancePreset
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

private val PinShotDarkPalette = darkColorScheme(
    primary = Color(0xFF3B82F6),
    onPrimary = Color.White,
    secondary = Color(0xFF38BDF8),
    background = Color(0xFF070B14),
    surface = Color(0xFF0F172A),
    surfaceVariant = Color(0xFF1E293B),
    onBackground = Color(0xFFF8FAFC),
    onSurface = Color(0xFFF8FAFC)
)

@OptIn(UnstableApi::class)
@Composable
fun PinShotMobileApp(
    initialMediaUri: Uri? = null,
    shortcutTick: Int = 0,
    shortcutAction: HardwareShortcutAction? = null,
    percentJump: Int? = null,
    onEnterPip: () -> Boolean = { false }
) {
    val context = LocalContext.current
    val activity = context as? Activity
    val scope = rememberCoroutineScope()
    val prefs = remember { context.getSharedPreferences("pinshot_mobile_v1", Context.MODE_PRIVATE) }
    val playerController = remember { UniversalPlayerController(context) }

    var selectedTab by remember { mutableIntStateOf(0) }
    var entitlement by remember { mutableStateOf(WhisperAndEntitlementCore.loadEntitlement(prefs)) }
    var playerPrefs by remember { mutableStateOf(PlayerPreferencesStore.load(prefs)) }
    var activeItem by remember { mutableStateOf<MediaPosterItem?>(null) }
    var posters by remember { mutableStateOf<List<MediaPosterItem>>(emptyList()) }
    var sources by remember { mutableStateOf(loadSavedSources(prefs)) }
    var vocabCards by remember { mutableStateOf(loadSavedVocab(prefs)) }
    var subtitles by remember { mutableStateOf<List<BilingualSubtitleCue>>(emptyList()) }
    var statusBanner by remember { mutableStateOf("") }
    var storeOffers by remember { mutableStateOf<List<StoreProductOffer>>(emptyList()) }

    var whisperBridgeUrl by remember { mutableStateOf(prefs.getString("whisper_bridge_url", "") ?: "") }
    var translateEndpoint by remember { mutableStateOf(prefs.getString("translate_endpoint", "") ?: "") }
    var translateApiKey by remember { mutableStateOf(prefs.getString("translate_api_key", "") ?: "") }
    var translateModel by remember { mutableStateOf(prefs.getString("translate_model", "qwen2.5:7b") ?: "qwen2.5:7b") }
    var installedWhisperModels by remember { mutableStateOf(WhisperAndEntitlementCore.getInstalledModels(context)) }
    var modelDownloadPct by remember { mutableStateOf<Pair<String, Int>?>(null) }

    var customSubtitleFont by remember { mutableStateOf<FontFamily?>(null) }
    var customSubtitleFontName by remember { mutableStateOf("") }

    val billingManager = remember {
        if (BuildConfig.IS_PLAY_STORE) {
            PlayBillingManager(context, prefs) { snap, msg ->
                entitlement = snap
                if (msg.isNotBlank()) statusBanner = msg
            }
        } else {
            null
        }
    }

    val tts = remember {
        var engine: TextToSpeech? = null
        engine = TextToSpeech(context) { status ->
            if (status == TextToSpeech.SUCCESS) {
                engine?.language = Locale.US
            }
        }
        engine
    }

    LaunchedEffect(billingManager) {
        billingManager?.connect { offers -> storeOffers = offers }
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

    fun updatePrefs(next: MobilePlayerPreferences) {
        playerPrefs = next
        PlayerPreferencesStore.save(prefs, next)
        playerController.applyAudioEqPreset(next.eqPreset)
    }

    DisposableEffect(Unit) {
        onDispose {
            activeItem?.let { item ->
                PlayerPreferencesStore.saveResumePosition(
                    prefs,
                    item.id,
                    playerController.exoPlayer.currentPosition,
                    playerController.exoPlayer.duration
                )
            }
            billingManager?.endConnection()
            tts.stop()
            tts.shutdown()
            playerController.release()
        }
    }

    fun openMedia(item: MediaPosterItem) {
        activeItem?.let { prev ->
            PlayerPreferencesStore.saveResumePosition(
                prefs,
                prev.id,
                playerController.exoPlayer.currentPosition,
                playerController.exoPlayer.duration
            )
        }
        activeItem = item
        subtitles = emptyList()
        val resumeMs = if (playerPrefs.autoResume) {
            PlayerPreferencesStore.getResumePosition(prefs, item.id)
        } else {
            0L
        }
        val startMs = if (resumeMs > 5_000L) resumeMs else playerPrefs.skipIntroSec * 1000L
        playerController.playItem(item, startMs)
        playerController.applyAudioEqPreset(playerPrefs.eqPreset)
        if (resumeMs > 5_000L) {
            statusBanner = "已从 ${SubtitleStudyEngine.formatMsToClock(resumeMs)} 断点续播"
        } else if (playerPrefs.skipIntroSec > 0) {
            statusBanner = "已自动跳过片头 ${playerPrefs.skipIntroSec} 秒"
        }
        selectedTab = 0
    }

    fun playAdjacentTrack(direction: Int) {
        if (posters.isEmpty()) {
            statusBanner = "播放队列为空，请先在「海报墙」扫描本机或刮削片源"
            return
        }
        val curIdx = posters.indexOfFirst { it.id == activeItem?.id }.takeIf { it >= 0 } ?: 0
        val nextIdx = PlayerPreferencesStore.computeNextQueueIndex(
            currentIndex = curIdx,
            queueSize = posters.size,
            repeatMode = playerPrefs.repeatMode,
            direction = direction
        )
        if (nextIdx == null) {
            statusBanner = "已到达播放列表末尾"
        } else {
            openMedia(posters[nextIdx])
        }
    }

    LaunchedEffect(initialMediaUri) {
        if (initialMediaUri != null) {
            val fname = MediaFormatCatalog.extractFileName(initialMediaUri.toString()).ifEmpty { "本地音视频.mp4" }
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
                context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val fname = MediaFormatCatalog.extractFileName(uri.lastPathSegment ?: uri.toString()).ifEmpty { "local_media.mkv" }
            val parsed = MediaFormatCatalog.parseMediaFilename(fname)
            openMedia(
                MediaPosterItem(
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
            )
        }
    }

    val subtitlePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                val text = context.contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() } ?: ""
                val ext = MediaFormatCatalog.extractExtension(uri.lastPathSegment ?: "sub.srt")
                subtitles = SubtitleStudyEngine.parseSubtitleText(text, ext)
                statusBanner = "已挂载 ${subtitles.size} 条双语字幕 / LRC 歌词"
            }.onFailure {
                statusBanner = "字幕读取失败：${it.message}"
            }
        }
    }

    val fontPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, entitlement)) {
                statusBanner = "外挂字体渲染为 Pro 专业版功能，请前往「设置与 Pro」开启体验或升级"
                selectedTab = 3
                return@rememberLauncherForActivityResult
            }
            playerController.loadExternalSubtitleFont(uri).onSuccess { (label, family) ->
                customSubtitleFontName = label
                customSubtitleFont = family
                statusBanner = "已加载外挂字体：$label"
            }.onFailure {
                statusBanner = "字体加载失败：${it.message}"
            }
        }
    }

    MaterialTheme(colorScheme = PinShotDarkPalette) {
        Scaffold(
            bottomBar = {
                NavigationBar(containerColor = Color(0xFF0B1120)) {
                    NavigationBarItem(
                        selected = selectedTab == 0,
                        onClick = { selectedTab = 0 },
                        icon = { Icon(Icons.Default.PlayArrow, contentDescription = "影院播放") },
                        label = { Text("影院播放", fontSize = 11.sp) }
                    )
                    NavigationBarItem(
                        selected = selectedTab == 1,
                        onClick = { selectedTab = 1 },
                        icon = { Icon(Icons.Default.Movie, contentDescription = "海报墙") },
                        label = { Text("海报墙", fontSize = 11.sp) }
                    )
                    NavigationBarItem(
                        selected = selectedTab == 2,
                        onClick = { selectedTab = 2 },
                        icon = { Icon(Icons.Default.Cloud, contentDescription = "云盘 NAS") },
                        label = { Text("云盘/NAS", fontSize = 11.sp) }
                    )
                    NavigationBarItem(
                        selected = selectedTab == 3,
                        onClick = { selectedTab = 3 },
                        icon = { Icon(Icons.Default.Bookmark, contentDescription = "设置与 Pro") },
                        label = { Text("设置/Pro", fontSize = 11.sp) }
                    )
                }
            }
        ) { innerPadding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color(0xFF070B14))
                    .padding(innerPadding)
            ) {
                if (statusBanner.isNotBlank()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(Color(0xFF172554))
                            .padding(horizontal = 12.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = statusBanner,
                            color = Color(0xFFBAE6FD),
                            fontSize = 12.sp,
                            modifier = Modifier.weight(1f),
                            maxLines = 2
                        )
                        Text(
                            text = "关闭",
                            color = Color.White,
                            fontSize = 11.sp,
                            modifier = Modifier.clickable { statusBanner = "" }
                        )
                    }
                }

                when (selectedTab) {
                    0 -> PlayerTabScreen(
                        playerController = playerController,
                        activeItem = activeItem,
                        queueItems = posters,
                        subtitles = subtitles,
                        entitlement = entitlement,
                        playerPrefs = playerPrefs,
                        customSubtitleFont = customSubtitleFont,
                        customSubtitleFontName = customSubtitleFontName,
                        shortcutTick = shortcutTick,
                        shortcutAction = shortcutAction,
                        percentJump = percentJump,
                        onUpdatePrefs = { updatePrefs(it) },
                        onPlayQueueItem = { openMedia(it) },
                        onPlayAdjacent = { playAdjacentTrack(it) },
                        onEnterPip = onEnterPip,
                        onPickLocalMedia = { mediaPicker.launch(arrayOf("video/*", "audio/*", "*/*")) },
                        onPickSubtitle = { subtitlePicker.launch(arrayOf("*/*")) },
                        onPickFont = { fontPicker.launch(arrayOf("font/*", "*/*")) },
                        onRunWhisper = {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "离线 AI 双语字幕为 Pro 专业版功能"
                                selectedTab = 3
                            } else {
                                val item = activeItem
                                if (item == null) {
                                    statusBanner = "请先打开任意视频或音频文件"
                                } else {
                                    scope.launch {
                                        statusBanner = "正在通过 Whisper 转录双语字幕..."
                                        WhisperAndEntitlementCore.transcribeViaWhisperBridge(
                                            bridgeUrl = whisperBridgeUrl,
                                            mediaUri = item.playUri,
                                            title = item.title,
                                            modelId = "small"
                                        ).onSuccess { cues ->
                                            subtitles = cues
                                            statusBanner = "Whisper 转录完成，共 ${cues.size} 条字幕"
                                        }.onFailure { err ->
                                            statusBanner = "Whisper 转录提示：${err.message}"
                                        }
                                    }
                                }
                            }
                        },
                        onTranslateSubtitles = {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "AI 双语翻译为 Pro 专业版功能"
                                selectedTab = 3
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
                            tts.speak(word, TextToSpeech.QUEUE_FLUSH, null, "pinshot_word")
                        },
                        onSaveVocabCard = { card ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, entitlement)) {
                                statusBanner = "精听生词本为 Pro 专业版功能"
                                selectedTab = 3
                            } else {
                                val next = listOf(card) + vocabCards.filterNot { it.lemma.equals(card.lemma, ignoreCase = true) }
                                vocabCards = next
                                persistVocab(prefs, next)
                                statusBanner = "已收藏「${card.word}」到精听生词本"
                            }
                        },
                        onRequirePro = { msg ->
                            statusBanner = msg
                            selectedTab = 3
                        }
                    )

                    1 -> PosterWallTabScreen(
                        posters = posters,
                        onPlay = { openMedia(it) },
                        onScanLocalDevice = {
                            scope.launch {
                                statusBanner = "正在扫描本机视频与无损音乐..."
                                val localItems = MediaSourceClient.scanLocalDeviceMedia(context)
                                posters = (localItems + posters.filterNot { it.sourceId == "local" })
                                statusBanner = "已索引本机 ${localItems.size} 个音视频文件"
                            }
                        },
                        onPickLocalMedia = { mediaPicker.launch(arrayOf("video/*", "audio/*", "*/*")) }
                    )

                    2 -> MediaSourcesTabScreen(
                        sources = sources,
                        entitlement = entitlement,
                        onSaveSource = { cfg ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, entitlement) &&
                                cfg.kind != MediaSourceKind.LOCAL_DEVICE
                            ) {
                                statusBanner = "云盘 / NAS 刮削海报墙为 Pro 专业版功能"
                                selectedTab = 3
                            } else {
                                val next = sources + cfg
                                sources = next
                                persistSources(prefs, next)
                                statusBanner = "已保存媒体源「${cfg.name}」"
                            }
                        },
                        onDeleteSource = { id ->
                            val next = sources.filterNot { it.id == id }
                            sources = next
                            posters = posters.filterNot { it.sourceId == id }
                            persistSources(prefs, next)
                            statusBanner = "已删除媒体源"
                        },
                        onScrapeSource = { cfg ->
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, entitlement)) {
                                statusBanner = "请升级 Pro 解锁云盘 / NAS 刮削海报墙"
                                selectedTab = 3
                            } else {
                                scope.launch {
                                    statusBanner = "正在连接 ${cfg.name} 刮削海报与外挂字幕..."
                                    MediaSourceClient.scrapeSource(cfg).onSuccess { discovered ->
                                        posters = posters.filterNot { it.sourceId == cfg.id } + discovered
                                        sources = sources.map { if (it.id == cfg.id) it.copy(itemCount = discovered.size) else it }
                                        persistSources(prefs, sources)
                                        statusBanner = "刮削完成：共发现 ${discovered.size} 部片源"
                                        selectedTab = 1
                                    }.onFailure { err ->
                                        statusBanner = "刮削失败：${err.message}"
                                    }
                                }
                            }
                        }
                    )

                    3 -> StudySettingsAndProTabScreen(
                        entitlement = entitlement,
                        playerPrefs = playerPrefs,
                        storeOffers = storeOffers,
                        vocabCards = vocabCards,
                        whisperBridgeUrl = whisperBridgeUrl,
                        translateEndpoint = translateEndpoint,
                        translateApiKey = translateApiKey,
                        translateModel = translateModel,
                        installedWhisperModels = installedWhisperModels,
                        modelDownloadPct = modelDownloadPct,
                        onUpdatePrefs = { updatePrefs(it) },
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
                            whisperBridgeUrl = whUrl
                            translateEndpoint = trUrl
                            translateApiKey = trKey
                            translateModel = trModel
                            prefs.edit()
                                .putString("whisper_bridge_url", whUrl)
                                .putString("translate_endpoint", trUrl)
                                .putString("translate_api_key", trKey)
                                .putString("translate_model", trModel)
                                .apply()
                            statusBanner = "AI 字幕与双语翻译配置已保存"
                        },
                        onDownloadModel = { spec ->
                            scope.launch {
                                statusBanner = "开始下载 ${spec.label}..."
                                WhisperAndEntitlementCore.downloadWhisperModel(context, spec) { pct ->
                                    modelDownloadPct = spec.id to pct
                                }.onSuccess {
                                    modelDownloadPct = null
                                    installedWhisperModels = WhisperAndEntitlementCore.getInstalledModels(context)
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
                            entitlement = WhisperAndEntitlementCore.startSevenDayTrial(prefs)
                            statusBanner = "已开启 7 天全功能 Pro 体验！"
                        },
                        onActivateCode = { code ->
                            scope.launch {
                                val deviceId = Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID)
                                    ?: "android_pinshot"
                                WhisperAndEntitlementCore.activateLicenseCode(prefs, code, deviceId)
                                    .onSuccess { snap ->
                                        entitlement = snap
                                        statusBanner = "Pro 专业版激活成功！"
                                    }
                                    .onFailure { err ->
                                        statusBanner = "激活失败：${err.message}"
                                    }
                            }
                        },
                        onOpenWebUrl = { url ->
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        },
                        onClearAllLocalData = {
                            prefs.edit().clear().apply()
                            sources = emptyList()
                            posters = emptyList()
                            vocabCards = emptyList()
                            subtitles = emptyList()
                            playerPrefs = MobilePlayerPreferences()
                            entitlement = WhisperAndEntitlementCore.loadEntitlement(prefs)
                            statusBanner = "已清除本机全部缓存、片源凭据与学习数据"
                        }
                    )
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
    subtitles: List<BilingualSubtitleCue>,
    entitlement: EntitlementSnapshot,
    playerPrefs: MobilePlayerPreferences,
    customSubtitleFont: FontFamily?,
    customSubtitleFontName: String,
    shortcutTick: Int,
    shortcutAction: HardwareShortcutAction?,
    percentJump: Int?,
    onUpdatePrefs: (MobilePlayerPreferences) -> Unit,
    onPlayQueueItem: (MediaPosterItem) -> Unit,
    onPlayAdjacent: (Int) -> Unit,
    onEnterPip: () -> Boolean,
    onPickLocalMedia: () -> Unit,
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

    var isPlaying by remember { mutableStateOf(false) }
    var currentMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(1L) }
    var speed by remember { mutableFloatStateOf(1.0f) }
    var preBoostSpeed by remember { mutableFloatStateOf(1.0f) }
    var volumePercent by remember { mutableIntStateOf(100) }
    var lastUnmutedVolume by remember { mutableIntStateOf(100) }
    var brightness by remember { mutableFloatStateOf(0.75f) }
    var enhancePreset by remember { mutableStateOf(VideoEnhancePreset.ORIGINAL) }
    var subtitleMode by remember { mutableStateOf("bilingual") }
    var abLoop by remember { mutableStateOf(AbLoopState()) }
    var hudText by remember { mutableStateOf("") }
    var screenLocked by remember { mutableStateOf(false) }
    var showQueueOverlay by remember { mutableStateOf(false) }
    var sleepRemainingSec by remember { mutableIntStateOf(0) }
    var playerViewRef by remember { mutableStateOf<PlayerView?>(null) }
    var viewportWidthPx by remember { mutableFloatStateOf(1080f) }

    var lookupHit by remember { mutableStateOf<WordLookupResult?>(null) }
    var lookupSentence by remember { mutableStateOf("") }
    var lookupTranslation by remember { mutableStateOf("") }

    // Track sleep timer countdown
    LaunchedEffect(playerPrefs.sleepTimerMinutes) {
        if (playerPrefs.sleepTimerMinutes > 0) {
            sleepRemainingSec = playerPrefs.sleepTimerMinutes * 60
            while (sleepRemainingSec > 0) {
                delay(1000L)
                sleepRemainingSec--
            }
            player.pause()
            hudText = "睡眠定时已到，已自动暂停"
            onUpdatePrefs(playerPrefs.copy(sleepTimerMinutes = 0))
        } else {
            sleepRemainingSec = 0
        }
    }

    // Track playback completion for Repeat / Auto-Play Next / Sleep-After-Track
    DisposableEffect(player, playerPrefs) {
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED) {
                    if (playerPrefs.sleepTimerMinutes == -1) {
                        onUpdatePrefs(playerPrefs.copy(sleepTimerMinutes = 0))
                        hudText = "本曲 / 本集已播完，已定时暂停"
                    } else if (playerPrefs.repeatMode == MobileRepeatMode.ONE) {
                        player.seekTo(playerPrefs.skipIntroSec * 1000L)
                        player.play()
                    } else if (playerPrefs.autoPlayNext && queueItems.size > 1) {
                        onPlayAdjacent(1)
                    }
                }
            }
        }
        player.addListener(listener)
        onDispose { player.removeListener(listener) }
    }

    // Hardware Keyboard Shortcuts (Bluetooth keyboards / Tablets / Chromebooks)
    LaunchedEffect(shortcutTick) {
        if (shortcutTick == 0) return@LaunchedEffect
        val pct = percentJump
        if (pct != null && durationMs > 0L) {
            val target = (durationMs * pct) / 100L
            player.seekTo(target)
            hudText = "进度跳至 $pct%"
            return@LaunchedEffect
        }
        when (shortcutAction) {
            HardwareShortcutAction.PLAY_PAUSE -> {
                if (player.isPlaying) player.pause() else player.play()
                hudText = if (player.isPlaying) "播放" else "暂停"
            }
            HardwareShortcutAction.SEEK_BACK_SHORT -> {
                val sec = playerPrefs.doubleTapSeekSec
                player.seekTo((player.currentPosition - sec * 1000L).coerceAtLeast(0L))
                hudText = "快退 -${sec}s"
            }
            HardwareShortcutAction.SEEK_FWD_SHORT -> {
                val sec = playerPrefs.doubleTapSeekSec
                player.seekTo((player.currentPosition + sec * 1000L).coerceAtMost(durationMs))
                hudText = "快进 +${sec}s"
            }
            HardwareShortcutAction.SEEK_BACK_FINE -> {
                player.seekTo((player.currentPosition - 1000L).coerceAtLeast(0L))
                hudText = "微退 -1s"
            }
            HardwareShortcutAction.SEEK_FWD_FINE -> {
                player.seekTo((player.currentPosition + 1000L).coerceAtMost(durationMs))
                hudText = "微进 +1s"
            }
            HardwareShortcutAction.SEEK_BACK_LONG -> {
                player.seekTo((player.currentPosition - 30_000L).coerceAtLeast(0L))
                hudText = "快退 -30s"
            }
            HardwareShortcutAction.SEEK_FWD_LONG -> {
                player.seekTo((player.currentPosition + 30_000L).coerceAtMost(durationMs))
                hudText = "快进 +30s"
            }
            HardwareShortcutAction.FRAME_PREV -> {
                val t = playerController.stepFrame(-1)
                hudText = "逐帧 -1F (${SubtitleStudyEngine.formatMsToClock(t)})"
            }
            HardwareShortcutAction.FRAME_NEXT -> {
                val t = playerController.stepFrame(1)
                hudText = "逐帧 +1F (${SubtitleStudyEngine.formatMsToClock(t)})"
            }
            HardwareShortcutAction.SPEED_RESET -> {
                speed = playerController.setPlaybackSpeed(1.0f, playerPrefs.preservePitch)
                hudText = "原速 1.00×"
            }
            HardwareShortcutAction.SPEED_DOWN -> {
                speed = playerController.setPlaybackSpeed(speed - 0.1f, playerPrefs.preservePitch)
                hudText = "倍速 ${String.format(Locale.ROOT, "%.2f", speed)}×"
            }
            HardwareShortcutAction.SPEED_UP -> {
                speed = playerController.setPlaybackSpeed(speed + 0.1f, playerPrefs.preservePitch)
                hudText = "倍速 ${String.format(Locale.ROOT, "%.2f", speed)}×"
            }
            HardwareShortcutAction.VOL_UP -> {
                volumePercent = (volumePercent + 5).coerceAtMost(playerPrefs.maxVolumePercent)
                lastUnmutedVolume = volumePercent
                playerController.setSoftwareVolumePercent(volumePercent, playerPrefs.maxVolumePercent)
                hudText = "音量 $volumePercent%"
            }
            HardwareShortcutAction.VOL_DOWN -> {
                volumePercent = (volumePercent - 5).coerceAtLeast(0)
                if (volumePercent > 0) lastUnmutedVolume = volumePercent
                playerController.setSoftwareVolumePercent(volumePercent, playerPrefs.maxVolumePercent)
                hudText = "音量 $volumePercent%"
            }
            HardwareShortcutAction.MUTE -> {
                volumePercent = if (volumePercent > 0) 0 else lastUnmutedVolume.coerceAtLeast(50)
                playerController.setSoftwareVolumePercent(volumePercent, playerPrefs.maxVolumePercent)
                hudText = if (volumePercent == 0) "已静音" else "恢复音量 $volumePercent%"
            }
            HardwareShortcutAction.TOGGLE_SUBTITLE -> {
                subtitleMode = when (subtitleMode) {
                    "bilingual" -> "primary"
                    "primary" -> "off"
                    else -> "bilingual"
                }
                hudText = "字幕：$subtitleMode"
            }
            HardwareShortcutAction.AB_MARK_A -> {
                abLoop = abLoop.copy(startMs = player.currentPosition)
                hudText = "已设 A 点"
            }
            HardwareShortcutAction.AB_MARK_B -> {
                val a = if (abLoop.startMs >= 0) abLoop.startMs else (player.currentPosition - 4_000L).coerceAtLeast(0L)
                val b = player.currentPosition.coerceAtLeast(a + 500L)
                abLoop = abLoop.copy(enabled = !abLoop.enabled, startMs = a, endMs = b)
                hudText = if (abLoop.enabled) "A-B 复读开启" else "A-B 复读关闭"
            }
            HardwareShortcutAction.CYCLE_REPEAT -> {
                val nextMode = playerPrefs.repeatMode.next()
                onUpdatePrefs(playerPrefs.copy(repeatMode = nextMode))
                hudText = "循环：${nextMode.label}"
            }
            HardwareShortcutAction.CYCLE_ASPECT -> {
                val nextAspect = playerPrefs.aspectMode.next()
                onUpdatePrefs(playerPrefs.copy(aspectMode = nextAspect))
                playerController.applyAspectMode(playerViewRef, nextAspect)
                hudText = "画面比例：${nextAspect.label}"
            }
            HardwareShortcutAction.ENTER_PIP -> {
                if (onEnterPip()) hudText = "画中画模式"
            }
            HardwareShortcutAction.PREV_TRACK -> onPlayAdjacent(-1)
            HardwareShortcutAction.NEXT_TRACK -> onPlayAdjacent(1)
            null -> Unit
        }
    }

    LaunchedEffect(player, abLoop, playerPrefs.skipOutroSec) {
        while (true) {
            isPlaying = player.isPlaying
            currentMs = player.currentPosition.coerceAtLeast(0L)
            durationMs = player.duration.coerceAtLeast(1L)
            if (playerPrefs.skipOutroSec > 0 && durationMs > (playerPrefs.skipIntroSec + playerPrefs.skipOutroSec + 10) * 1000L) {
                if (currentMs >= durationMs - playerPrefs.skipOutroSec * 1000L && queueItems.size > 1) {
                    hudText = "已自动跳过片尾 (${playerPrefs.skipOutroSec}s)"
                    onPlayAdjacent(1)
                }
            }
            if (abLoop.enabled && abLoop.startMs >= 0L && abLoop.endMs > abLoop.startMs) {
                if (currentMs >= abLoop.endMs) {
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
            delay(180L)
        }
    }

    LaunchedEffect(hudText) {
        if (hudText.isNotEmpty()) {
            delay(1800L)
            hudText = ""
        }
    }

    val activeCue = remember(subtitles, currentMs) {
        SubtitleStudyEngine.findActiveCueAtMs(subtitles, currentMs)
    }

    Column(modifier = Modifier.fillMaxSize()) {
        if (!screenLocked) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xFF0F172A))
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = activeItem?.title ?: "PinShot 全能影音播放台",
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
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
                        color = Color(0xFF94A3B8),
                        maxLines = 1
                    )
                }
                SmallActionPill("队列(${queueItems.size})") { showQueueOverlay = !showQueueOverlay }
                Spacer(Modifier.width(6.dp))
                Button(
                    onClick = onPickLocalMedia,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                    modifier = Modifier.height(32.dp)
                ) {
                    Text("打开文件", fontSize = 12.sp)
                }
            }
        }

        // Video / Audio Cinema Viewport with Configurable Touch Gestures & Screen Lock
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .background(Color(0xFF020617))
                .onSizeChanged { viewportWidthPx = it.width.toFloat().coerceAtLeast(1f) }
                .pointerInput(screenLocked, playerPrefs) {
                    if (screenLocked) return@pointerInput
                    var longPressBoosting = false
                    detectTapGestures(
                        onDoubleTap = { offset ->
                            val stepMs = playerPrefs.doubleTapSeekSec * 1000L
                            when {
                                offset.x < viewportWidthPx * 0.33f -> {
                                    player.seekTo((player.currentPosition - stepMs).coerceAtLeast(0L))
                                    hudText = "快退 ${playerPrefs.doubleTapSeekSec} 秒"
                                }
                                offset.x > viewportWidthPx * 0.67f -> {
                                    player.seekTo((player.currentPosition + stepMs).coerceAtMost(durationMs))
                                    hudText = "快进 ${playerPrefs.doubleTapSeekSec} 秒"
                                }
                                else -> {
                                    if (player.isPlaying) player.pause() else player.play()
                                }
                            }
                        },
                        onLongPress = {
                            preBoostSpeed = speed
                            longPressBoosting = true
                            speed = playerController.setPlaybackSpeed(playerPrefs.longPressSpeed, playerPrefs.preservePitch)
                            hudText = "长按极速 ${String.format(Locale.ROOT, "%.2f", speed)}×"
                        },
                        onPress = {
                            tryAwaitRelease()
                            if (longPressBoosting) {
                                longPressBoosting = false
                                speed = playerController.setPlaybackSpeed(preBoostSpeed, playerPrefs.preservePitch)
                                hudText = "恢复原速 ${String.format(Locale.ROOT, "%.2f", speed)}×"
                            }
                        }
                    )
                }
                .pointerInput(screenLocked, playerPrefs) {
                    if (screenLocked) return@pointerInput
                    var startRatio = 0.5f
                    var totalDx = 0f
                    var totalDy = 0f
                    var startPos = 0L
                    var startVol = 100
                    var startBright = 0.75f
                    detectDragGestures(
                        onDragStart = { offset ->
                            startRatio = (offset.x / viewportWidthPx).coerceIn(0f, 1f)
                            totalDx = 0f
                            totalDy = 0f
                            startPos = player.currentPosition.coerceAtLeast(0L)
                            startVol = volumePercent
                            startBright = brightness
                        },
                        onDrag = { change, dragAmount ->
                            change.consume()
                            totalDx += dragAmount.x
                            totalDy += dragAmount.y
                            when (SubtitleStudyEngine.classifyTouchGesture(totalDx, totalDy, startRatio)) {
                                TouchGestureIntent.SEEK -> {
                                    val deltaMs = (totalDx * 85f * playerPrefs.seekSensitivity).toLong()
                                    val target = (startPos + deltaMs).coerceIn(0L, durationMs)
                                    player.seekTo(target)
                                    hudText = "手势精调 ${SubtitleStudyEngine.formatMsToClock(target)}"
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
                                            hudText = "屏幕亮度 ${(next * 100).toInt()}%"
                                        }
                                        SwipeGestureAction.VOLUME -> {
                                            val nextVol = (startVol - (totalDy / 3.5f).toInt()).coerceIn(0, playerPrefs.maxVolumePercent)
                                            volumePercent = nextVol
                                            playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                                            hudText = "音量 $nextVol%"
                                        }
                                        SwipeGestureAction.DISABLED -> Unit
                                    }
                                }
                                TouchGestureIntent.VOLUME -> {
                                    when (playerPrefs.rightSwipeAction) {
                                        SwipeGestureAction.VOLUME -> {
                                            val nextVol = (startVol - (totalDy / 3.5f).toInt()).coerceIn(0, playerPrefs.maxVolumePercent)
                                            volumePercent = nextVol
                                            playerController.setSoftwareVolumePercent(nextVol, playerPrefs.maxVolumePercent)
                                            hudText = if (nextVol > 100) "音量增益 $nextVol%" else "音量 $nextVol%"
                                        }
                                        SwipeGestureAction.BRIGHTNESS -> {
                                            val next = (startBright - totalDy / 600f).coerceIn(0.05f, 1.0f)
                                            brightness = next
                                            activity?.window?.let { win ->
                                                val lp = win.attributes
                                                lp.screenBrightness = next
                                                win.attributes = lp
                                            }
                                            hudText = "屏幕亮度 ${(next * 100).toInt()}%"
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
                    playerViewRef = view
                    view
                },
                update = { view ->
                    if (view.player !== player) view.player = player
                    playerController.applyAspectMode(view, playerPrefs.aspectMode)
                    playerController.applyVideoEnhanceEffect(view.videoSurfaceView, enhancePreset)
                }
            )

            // Floating Screen Lock Button (always accessible)
            IconButton(
                onClick = {
                    screenLocked = !screenLocked
                    hudText = if (screenLocked) "屏幕已防误触锁定（点击锁图标解锁）" else "屏幕已解锁"
                },
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .padding(start = 8.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(Color(0x99020617))
            ) {
                Icon(
                    if (screenLocked) Icons.Default.Lock else Icons.Default.LockOpen,
                    contentDescription = if (screenLocked) "解锁屏幕" else "锁定屏幕防误触",
                    tint = if (screenLocked) Color(0xFF38BDF8) else Color(0xCCFFFFFF)
                )
            }

            if (activeItem == null) {
                Column(
                    modifier = Modifier.align(Alignment.Center),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text("PinShot 全能影院与离线精听", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "支持所有常见视频与无损音频格式 · 左滑亮度 / 右滑音量 / 横滑定位 / 长按极速 / 外接键盘快捷键",
                        fontSize = 12.sp,
                        color = Color(0xFF94A3B8),
                        modifier = Modifier.padding(horizontal = 24.dp)
                    )
                    Spacer(Modifier.height(14.dp))
                    Button(onClick = onPickLocalMedia) {
                        Text("立即打开本机视频 / 音频")
                    }
                }
            } else if (activeItem.assetKind == MediaAssetKind.AUDIO) {
                Column(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .fillMaxWidth(0.9f)
                        .clip(RoundedCornerShape(16.dp))
                        .background(Color(0xCC0F172A))
                        .padding(18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Icon(Icons.Default.VolumeUp, contentDescription = null, tint = Color(0xFF38BDF8), modifier = Modifier.size(44.dp))
                    Spacer(Modifier.height(6.dp))
                    Text(activeItem.title, fontWeight = FontWeight.Bold, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        "Hi-Res 全格式音乐 · ${activeItem.extension.uppercase()} · EQ: ${playerPrefs.eqPreset.label}",
                        fontSize = 12.sp,
                        color = Color(0xFF94A3B8)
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
                                        .clip(RoundedCornerShape(6.dp))
                                        .background(if (isCur) Color(0x3338BDF8) else Color.Transparent)
                                        .clickable { player.seekTo(cue.startMs) }
                                        .padding(horizontal = 8.dp, vertical = 4.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally
                                ) {
                                    Text(
                                        cue.primaryText,
                                        color = if (isCur) Color.White else Color(0xAA94A3B8),
                                        fontWeight = if (isCur) FontWeight.Bold else FontWeight.Normal,
                                        fontSize = if (isCur) 14.sp else 12.5.sp
                                    )
                                    if (cue.secondaryText.isNotBlank()) {
                                        Text(cue.secondaryText, color = Color(0xFFBAE6FD), fontSize = 11.5.sp)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if (hudText.isNotEmpty()) {
                Surface(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 16.dp),
                    color = Color(0xCC020617),
                    shape = RoundedCornerShape(12.dp)
                ) {
                    Text(
                        text = hudText,
                        color = Color(0xFFE0F2FE),
                        fontSize = 13.sp,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)
                    )
                }
            }

            // Play Queue Overlay
            if (showQueueOverlay && !screenLocked) {
                Card(
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(10.dp)
                        .fillMaxWidth(0.75f)
                        .heightIn(max = 280.dp),
                    colors = CardDefaults.cardColors(containerColor = Color(0xF00F172A))
                ) {
                    Column(modifier = Modifier.padding(10.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("播放队列 (${queueItems.size})", fontWeight = FontWeight.Bold, fontSize = 13.5.sp, modifier = Modifier.weight(1f))
                            Text("✕", modifier = Modifier.clickable { showQueueOverlay = false }.padding(4.dp))
                        }
                        Spacer(Modifier.height(6.dp))
                        if (queueItems.isEmpty()) {
                            Text("暂无队列，请先在海报墙扫描本机或刮削片源。", fontSize = 12.sp, color = Color(0xFF94A3B8))
                        } else {
                            LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                items(queueItems, key = { it.id }) { q ->
                                    val isCur = q.id == activeItem?.id
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(6.dp))
                                            .background(if (isCur) Color(0xFF1D4ED8) else Color(0xFF1E293B))
                                            .clickable {
                                                onPlayQueueItem(q)
                                                showQueueOverlay = false
                                            }
                                            .padding(8.dp)
                                    ) {
                                        Text(q.title, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                                        Text(q.extension.uppercase(), fontSize = 10.5.sp, color = Color(0xFF94A3B8))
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
                        val tokens = SubtitleStudyEngine.tokenizeSubtitleSentence(activeCue.primaryText)
                        FlowRow(horizontalArrangement = Arrangement.Center) {
                            tokens.forEach { tok ->
                                Text(
                                    text = tok.text,
                                    color = Color.White,
                                    fontSize = playerPrefs.subtitleFontSizeSp.sp,
                                    fontWeight = FontWeight.Bold,
                                    fontFamily = customSubtitleFont ?: FontFamily.Default,
                                    modifier = if (tok.clickable && !screenLocked) {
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
            if (hit != null && !screenLocked) {
                Card(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .fillMaxWidth(0.9f),
                    colors = CardDefaults.cardColors(containerColor = Color(0xF50F172A)),
                    shape = RoundedCornerShape(14.dp)
                ) {
                    Column(modifier = Modifier.padding(14.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "${hit.query}  ${hit.phonetic}  ${hit.pos}",
                                fontWeight = FontWeight.Bold,
                                color = Color(0xFF7DD3FC),
                                fontSize = 15.sp,
                                modifier = Modifier.weight(1f)
                            )
                            IconButton(onClick = { onSpeakWord(hit.lemma.ifBlank { hit.query }) }) {
                                Icon(Icons.Default.VolumeUp, contentDescription = "英文朗读", tint = Color(0xFF38BDF8))
                            }
                            Text(
                                text = "✕",
                                color = Color(0xFF94A3B8),
                                modifier = Modifier
                                    .clickable { lookupHit = null }
                                    .padding(6.dp)
                            )
                        }
                        Text(hit.meaningZh, fontSize = 13.5.sp, color = Color.White)
                        if (lookupSentence.isNotBlank()) {
                            Spacer(Modifier.height(4.dp))
                            Text(lookupSentence, fontSize = 11.5.sp, color = Color(0xFF94A3B8))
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
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("+ 加入精听生词本（支持 Anki 导出）")
                        }
                    }
                }
            }
        }

        // Bottom Controls (hidden when screenLocked)
        if (!screenLocked) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xFF0F172A))
                    .padding(horizontal = 10.dp, vertical = 6.dp)
            ) {
                Slider(
                    value = currentMs.toFloat().coerceIn(0f, durationMs.toFloat()),
                    onValueChange = { player.seekTo(it.toLong()) },
                    valueRange = 0f..durationMs.toFloat().coerceAtLeast(1f),
                    modifier = Modifier.height(28.dp)
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    IconButton(onClick = { onPlayAdjacent(-1) }, modifier = Modifier.size(30.dp)) {
                        Icon(Icons.Default.SkipPrevious, contentDescription = "上一曲", tint = Color.White)
                    }
                    IconButton(
                        onClick = { if (isPlaying) player.pause() else player.play() },
                        modifier = Modifier.size(34.dp)
                    ) {
                        Icon(
                            if (isPlaying) Icons.Default.Pause else Icons.Default.PlayArrow,
                            contentDescription = "播放/暂停",
                            tint = Color.White
                        )
                    }
                    IconButton(onClick = { onPlayAdjacent(1) }, modifier = Modifier.size(30.dp)) {
                        Icon(Icons.Default.SkipNext, contentDescription = "下一曲", tint = Color.White)
                    }
                    Text(
                        "${SubtitleStudyEngine.formatMsToClock(currentMs)} / ${SubtitleStudyEngine.formatMsToClock(durationMs)}",
                        fontSize = 11.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Spacer(Modifier.weight(1f))
                    SmallActionPill("-1F") {
                        val t = playerController.stepFrame(-1)
                        hudText = "逐帧 -1F (${SubtitleStudyEngine.formatMsToClock(t)})"
                    }
                    SmallActionPill("+1F") {
                        val t = playerController.stepFrame(1)
                        hudText = "逐帧 +1F (${SubtitleStudyEngine.formatMsToClock(t)})"
                    }
                    SmallActionPill("${String.format(Locale.ROOT, "%.2f", speed)}×") {
                        val next = if (speed >= 2.5f) 0.5f else speed + 0.25f
                        speed = playerController.setPlaybackSpeed(next, playerPrefs.preservePitch)
                        hudText = "倍速 ${String.format(Locale.ROOT, "%.2f", speed)}×"
                    }
                }

                Spacer(Modifier.height(4.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    SmallActionPill(playerPrefs.repeatMode.label) {
                        val next = playerPrefs.repeatMode.next()
                        onUpdatePrefs(playerPrefs.copy(repeatMode = next))
                        hudText = "循环模式：${next.label}"
                    }
                    SmallActionPill(playerPrefs.aspectMode.label) {
                        val next = playerPrefs.aspectMode.next()
                        onUpdatePrefs(playerPrefs.copy(aspectMode = next))
                        playerController.applyAspectMode(playerViewRef, next)
                        hudText = "画面比例：${next.label}"
                    }
                    SmallActionPill(playerPrefs.orientationMode.label) {
                        val next = playerPrefs.orientationMode.next()
                        onUpdatePrefs(playerPrefs.copy(orientationMode = next))
                        hudText = "屏幕方向：${next.label}"
                    }
                    SmallActionPill("画中画") {
                        if (onEnterPip()) hudText = "已进入画中画" else hudText = "当前设备不支持画中画"
                    }
                    SmallActionPill(
                        when {
                            playerPrefs.sleepTimerMinutes == -1 -> "定时:播完停"
                            sleepRemainingSec > 0 -> "定时:${(sleepRemainingSec + 59) / 60}m"
                            else -> "睡眠定时"
                        }
                    ) {
                        val cycle = listOf(0, 15, 30, 60, -1)
                        val next = cycle[(cycle.indexOf(playerPrefs.sleepTimerMinutes) + 1) % cycle.size]
                        onUpdatePrefs(playerPrefs.copy(sleepTimerMinutes = next))
                        hudText = when (next) {
                            0 -> "睡眠定时已关闭"
                            -1 -> "定时：播完本曲 / 本集后暂停"
                            else -> "定时：$next 分钟后暂停"
                        }
                    }
                    SmallActionPill(if (abLoop.startMs >= 0) "A已设" else "设A点") {
                        abLoop = abLoop.copy(startMs = currentMs)
                        hudText = "已设 A 点 ${SubtitleStudyEngine.formatMsToClock(currentMs)}"
                    }
                    SmallActionPill(if (abLoop.enabled) "停复读(${abLoop.repeatCount})" else "设B复读") {
                        if (abLoop.enabled) {
                            abLoop = AbLoopState()
                            hudText = "已关闭 A-B 复读"
                        } else {
                            val a = if (abLoop.startMs >= 0) abLoop.startMs else (currentMs - 4_000L).coerceAtLeast(0L)
                            val b = currentMs.coerceAtLeast(a + 500L)
                            abLoop = abLoop.copy(enabled = true, startMs = a, endMs = b, repeatCount = 0)
                            hudText = "A-B 精听复读已开启"
                        }
                    }
                    SmallActionPill("AI双语字幕") { onRunWhisper() }
                    SmallActionPill("AI翻译字幕") { onTranslateSubtitles() }
                    SmallActionPill("字幕/歌词") { onPickSubtitle() }
                    SmallActionPill(if (customSubtitleFontName.isNotEmpty()) "字体✓" else "外挂字体") { onPickFont() }
                    SmallActionPill("画质:${enhancePreset.label}") {
                        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, entitlement)) {
                            onRequirePro("轻量画质增强为 Pro 专业版功能，请先解锁")
                        } else {
                            val values = VideoEnhancePreset.entries
                            enhancePreset = values[(enhancePreset.ordinal + 1) % values.size]
                            playerController.applyVideoEnhanceEffect(playerViewRef?.videoSurfaceView, enhancePreset)
                            hudText = "画质模式：${enhancePreset.label}"
                        }
                    }
                    SmallActionPill("EQ:${playerPrefs.eqPreset.label}") {
                        val next = playerPrefs.eqPreset.next()
                        onUpdatePrefs(playerPrefs.copy(eqPreset = next))
                        hudText = "音效模式：${next.label}"
                    }
                    SmallActionPill(
                        when (subtitleMode) {
                            "bilingual" -> "字幕:双语"
                            "primary" -> "字幕:原文"
                            else -> "字幕:关"
                        }
                    ) {
                        subtitleMode = when (subtitleMode) {
                            "bilingual" -> "primary"
                            "primary" -> "off"
                            else -> "bilingual"
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SmallActionPill(text: String, onClick: () -> Unit) {
    Surface(
        modifier = Modifier
            .clip(RoundedCornerShape(8.dp))
            .clickable(onClick = onClick),
        color = Color(0xFF1E293B)
    ) {
        Text(
            text = text,
            color = Color(0xFFE2E8F0),
            fontSize = 11.5.sp,
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp)
        )
    }
}

@Composable
private fun PosterWallTabScreen(
    posters: List<MediaPosterItem>,
    onPlay: (MediaPosterItem) -> Unit,
    onScanLocalDevice: () -> Unit,
    onPickLocalMedia: () -> Unit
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

    Column(modifier = Modifier.fillMaxSize().padding(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                Text("云盘 / NAS 刮削海报墙", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                Text("已汇总 ${posters.size} 部本机与云端片源", fontSize = 12.sp, color = Color(0xFF94A3B8))
            }
            OutlinedButton(onClick = onScanLocalDevice) {
                Text("扫描本机", fontSize = 12.sp)
            }
            Spacer(Modifier.width(6.dp))
            Button(onClick = onPickLocalMedia) {
                Text("打开", fontSize = 12.sp)
            }
        }

        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            listOf("ALL" to "全部", "MOVIE" to "电影", "TV" to "剧集", "COURSE" to "网课精听", "MUSIC" to "无损音频").forEach { (key, label) ->
                FilterChip(
                    selected = filter == key,
                    onClick = { filter = key },
                    label = { Text(label, fontSize = 12.sp) }
                )
            }
        }

        Spacer(Modifier.height(10.dp))
        if (filtered.isEmpty()) {
            Card(
                modifier = Modifier.fillMaxWidth(),
                colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
            ) {
                Column(modifier = Modifier.padding(20.dp)) {
                    Text("海报墙暂无片源", fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "点击右上角「扫描本机」索引手机里的电影/网课/无损音乐，或在「云盘/NAS」页接入 WebDAV / SMB / Emby / Jellyfin / 主流网盘自动刮削封面与双语字幕。",
                        fontSize = 12.5.sp,
                        color = Color(0xFF94A3B8)
                    )
                }
            }
        } else {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(filtered, key = { it.id }) { item ->
                    Card(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onPlay(item) },
                        colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
                    ) {
                        Row(
                            modifier = Modifier.padding(12.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(width = 52.dp, height = 68.dp)
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0xFF1E293B)),
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(
                                    if (item.assetKind == MediaAssetKind.AUDIO) Icons.Default.VolumeUp else Icons.Default.Movie,
                                    contentDescription = null,
                                    tint = Color(0xFF38BDF8)
                                )
                            }
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(item.title, fontWeight = FontWeight.Bold, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val badges = listOfNotNull(
                                    item.extension.uppercase(),
                                    item.resolution.takeIf { it.isNotEmpty() },
                                    item.hdrTag.takeIf { it.isNotEmpty() },
                                    item.audioTag.takeIf { it.isNotEmpty() },
                                    item.year?.toString()
                                ).joinToString(" · ")
                                Text(badges, fontSize = 11.5.sp, color = Color(0xFF7DD3FC))
                                if (item.overview.isNotBlank()) {
                                    Text(item.overview, fontSize = 11.5.sp, color = Color(0xFF94A3B8), maxLines = 2, overflow = TextOverflow.Ellipsis)
                                }
                            }
                            Button(onClick = { onPlay(item) }, contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp)) {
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

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text("接入云盘 / NAS / 媒体服务器", fontSize = 18.sp, fontWeight = FontWeight.Bold)
        Text(
            "当前状态：${entitlement.tierLabel} · 支持 WebDAV / SMB2-3 / Emby / Jellyfin / 主流网盘聚合",
            fontSize = 12.sp,
            color = Color(0xFF94A3B8)
        )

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
                    label = { Text(preset.name.substringBefore("（"), fontSize = 11.5.sp) }
                )
            }
        }

        Text(presetHint, fontSize = 11.5.sp, color = Color(0xFF7DD3FC))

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
            modifier = Modifier.fillMaxWidth()
        ) {
            Text("保存媒体源")
        }

        if (sources.isNotEmpty()) {
            Spacer(Modifier.height(6.dp))
            Text("已配置片源 (${sources.size})", fontWeight = FontWeight.Bold, fontSize = 15.sp)
            sources.forEach { src ->
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
                ) {
                    Row(
                        modifier = Modifier.padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text("${src.name} [${src.kind.label}]", fontWeight = FontWeight.Bold, fontSize = 13.5.sp)
                            Text("${src.endpoint} · ${src.itemCount} 部", fontSize = 11.5.sp, color = Color(0xFF94A3B8), maxLines = 1)
                        }
                        Button(onClick = { onScrapeSource(src) }, contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)) {
                            Text("刮削", fontSize = 12.sp)
                        }
                        Spacer(Modifier.width(6.dp))
                        OutlinedButton(onClick = { onDeleteSource(src.id) }, contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)) {
                            Text("删除", fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun StudySettingsAndProTabScreen(
    entitlement: EntitlementSnapshot,
    playerPrefs: MobilePlayerPreferences,
    storeOffers: List<StoreProductOffer>,
    vocabCards: List<VocabCardItem>,
    whisperBridgeUrl: String,
    translateEndpoint: String,
    translateApiKey: String,
    translateModel: String,
    installedWhisperModels: Set<String>,
    modelDownloadPct: Pair<String, Int>?,
    onUpdatePrefs: (MobilePlayerPreferences) -> Unit,
    onPurchaseStoreProduct: (String) -> Unit,
    onRestorePurchases: () -> Unit,
    onSaveAiConfig: (String, String, String, String) -> Unit,
    onDownloadModel: (WhisperModelSpec) -> Unit,
    onDeleteVocab: (String) -> Unit,
    onExportAnki: () -> Unit,
    onExportMarkdown: () -> Unit,
    onStartTrial: () -> Unit,
    onActivateCode: (String) -> Unit,
    onOpenWebUrl: (String) -> Unit,
    onClearAllLocalData: () -> Unit
) {
    var whUrl by remember(whisperBridgeUrl) { mutableStateOf(whisperBridgeUrl) }
    var trUrl by remember(translateEndpoint) { mutableStateOf(translateEndpoint) }
    var trKey by remember(translateApiKey) { mutableStateOf(translateApiKey) }
    var trModel by remember(translateModel) { mutableStateOf(translateModel) }
    var licenseInput by remember { mutableStateOf("") }
    var showShortcutGuide by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // 1. Pro Membership Card (Google Play Billing in `play` flavor vs Direct Code in `direct` flavor)
        Card(
            modifier = Modifier.fillMaxWidth(),
            colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("PinShot 会员权益：${entitlement.tierLabel}", fontWeight = FontWeight.Bold, fontSize = 16.sp, color = Color(0xFF7DD3FC))
                Text(
                    "免费版永久包含全格式视频/音频播放、外挂字幕、手势调速与逐帧步进；Pro 专业版解锁离线 AI 双语字幕精听、云盘/NAS 刮削海报墙与画质增强/外挂字体。",
                    fontSize = 12.sp,
                    color = Color(0xFFCBD5E1)
                )

                if (BuildConfig.IS_PLAY_STORE) {
                    // Google Play Payments Policy compliant UI (ONLY Google Play Billing + Restore + Terms)
                    storeOffers.forEach { offer ->
                        Button(
                            onClick = { onPurchaseStoreProduct(offer.productId) },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF2563EB)),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("${offer.title} · ${offer.formattedPrice}")
                        }
                    }
                    OutlinedButton(onClick = onRestorePurchases, modifier = Modifier.fillMaxWidth()) {
                        Text("恢复 Google Play 购买记录")
                    }
                    Text(
                        "订阅说明：按年订阅含 7 天免费试用，试用结束后自动续费，您可随时在 Google Play 商店 → 付款和订阅中取消；永久买断为一次性付费。",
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
                            label = { Text("输入跨端激活码 (PS-XXXX-...)") },
                            modifier = Modifier.weight(1f),
                            singleLine = true
                        )
                        Button(onClick = { onActivateCode(licenseInput) }) {
                            Text("激活")
                        }
                    }
                }
            }
        }

        // 2. Comprehensive Playback & Touch Gesture Settings (PotPlayer / Infuse / Poweramp style)
        Card(
            modifier = Modifier.fillMaxWidth(),
            colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("播放操控与手势偏好设置", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = Color(0xFF7DD3FC))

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
                        Text("额外支持数字键 0–9 跳 0%–90% 及蓝牙耳机/锁屏媒体按键", fontSize = 11.sp, color = Color(0xFF94A3B8))
                        HardwareShortcutAction.entries.forEach { act ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(6.dp))
                                    .background(Color(0xFF1E293B))
                                    .padding(horizontal = 8.dp, vertical = 5.dp)
                            ) {
                                Text(act.label, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                Text(act.keyHint, fontSize = 11.5.sp, color = Color(0xFF7DD3FC), fontWeight = FontWeight.Medium)
                            }
                        }
                    }
                }
            }
        }

        // 3. Offline Whisper Models & AI Bilingual Subtitle Config
        Card(
            modifier = Modifier.fillMaxWidth(),
            colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Default.Subtitles, contentDescription = null, tint = Color(0xFF38BDF8))
                    Spacer(Modifier.width(6.dp))
                    Text("离线 Whisper 模型库 & 双语翻译配置", fontWeight = FontWeight.Bold, fontSize = 15.sp)
                }

                WhisperAndEntitlementCore.WHISPER_MODELS.forEach { spec ->
                    val installed = spec.id in installedWhisperModels
                    val pct = if (modelDownloadPct?.first == spec.id) modelDownloadPct.second else null
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(Color(0xFF1E293B))
                            .padding(10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(spec.label, fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
                            Text(spec.description, fontSize = 11.sp, color = Color(0xFF94A3B8))
                        }
                        if (installed) {
                            Text("已下载 ✓", color = Color(0xFF4ADE80), fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        } else if (pct != null) {
                            Text("$pct%", color = Color(0xFF38BDF8), fontSize = 12.sp)
                        } else {
                            OutlinedButton(onClick = { onDownloadModel(spec) }, contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp)) {
                                Text("下载", fontSize = 12.sp)
                            }
                        }
                    }
                }

                OutlinedTextField(value = whUrl, onValueChange = { whUrl = it }, label = { Text("局域网 PinShot PC / 本机 Whisper 服务地址") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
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
            colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("精听生词本 (${vocabCards.size})", fontWeight = FontWeight.Bold, fontSize = 15.sp, modifier = Modifier.weight(1f))
                    OutlinedButton(onClick = onExportAnki, enabled = vocabCards.isNotEmpty(), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                        Text("复制 Anki", fontSize = 11.5.sp)
                    }
                    Spacer(Modifier.width(6.dp))
                    OutlinedButton(onClick = onExportMarkdown, enabled = vocabCards.isNotEmpty(), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                        Text("复制 MD", fontSize = 11.5.sp)
                    }
                }
                if (vocabCards.isEmpty()) {
                    Text("播放英文视频或网课时，直接点击字幕里的英文单词即可离线查词并收藏到生词本。", fontSize = 12.sp, color = Color(0xFF94A3B8))
                } else {
                    vocabCards.forEach { card ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(Color(0xFF1E293B))
                                .padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text("${card.word}  ${card.phonetic}  ${card.pos}", fontWeight = FontWeight.Bold, color = Color(0xFF7DD3FC), fontSize = 13.5.sp)
                                Text(card.meaningZh, fontSize = 12.5.sp)
                                if (card.contextSentence.isNotBlank()) {
                                    Text(card.contextSentence, fontSize = 11.sp, color = Color(0xFF94A3B8))
                                }
                            }
                            OutlinedButton(onClick = { onDeleteVocab(card.id) }, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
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
            colors = CardDefaults.cardColors(containerColor = Color(0xFF0F172A))
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("隐私安全与合规（fwpt.cn）", fontWeight = FontWeight.Bold, fontSize = 15.sp)
                Text(
                    "PinShot 遵循本地离线优先原则：不收集、不上传用户媒体文件、播放记录与 NAS 凭据。联系支持：admin@fwpt.cn",
                    fontSize = 11.5.sp,
                    color = Color(0xFF94A3B8)
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { onOpenWebUrl("https://fwpt.cn/pinshot-privacy.html") }, modifier = Modifier.weight(1f)) {
                        Text("隐私政策", fontSize = 12.sp)
                    }
                    OutlinedButton(onClick = { onOpenWebUrl("https://fwpt.cn/pinshot-terms.html") }, modifier = Modifier.weight(1f)) {
                        Text("用户协议", fontSize = 12.sp)
                    }
                }
                OutlinedButton(
                    onClick = onClearAllLocalData,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("一键清除本机全部数据与片源凭据", color = Color(0xFFFCA5A5), fontSize = 12.sp)
                }
            }
        }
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

private fun persistSources(prefs: android.content.SharedPreferences, list: List<MediaSourceConfig>) {
    val arr = JSONArray()
    list.forEach { s ->
        arr.put(
            JSONObject().apply {
                put("id", s.id)
                put("name", s.name)
                put("kind", s.kind.name)
                put("endpoint", s.endpoint)
                put("rootPath", s.rootPath)
                put("username", s.username)
                put("secret", s.secret)
                put("tmdbApiKey", s.tmdbApiKey)
                put("itemCount", s.itemCount)
            }
        )
    }
    prefs.edit().putString("media_sources_json", arr.toString()).apply()
}

private fun loadSavedSources(prefs: android.content.SharedPreferences): List<MediaSourceConfig> {
    val raw = prefs.getString("media_sources_json", "") ?: ""
    if (raw.isBlank()) return emptyList()
    return runCatching {
        val arr = JSONArray(raw)
        (0 until arr.length()).mapNotNull { idx ->
            val o = arr.optJSONObject(idx) ?: return@mapNotNull null
            MediaSourceConfig(
                id = o.optString("id"),
                name = o.optString("name"),
                kind = runCatching { MediaSourceKind.valueOf(o.optString("kind")) }.getOrDefault(MediaSourceKind.WEB_DAV),
                endpoint = o.optString("endpoint"),
                rootPath = o.optString("rootPath", "/"),
                username = o.optString("username", ""),
                secret = o.optString("secret", ""),
                tmdbApiKey = o.optString("tmdbApiKey", ""),
                itemCount = o.optInt("itemCount", 0)
            )
        }
    }.getOrDefault(emptyList())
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
