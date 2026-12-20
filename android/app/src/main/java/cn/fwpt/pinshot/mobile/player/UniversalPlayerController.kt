package cn.fwpt.pinshot.mobile.player

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.RenderEffect
import android.graphics.Typeface
import android.media.audiofx.Equalizer
import android.media.audiofx.LoudnessEnhancer
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.view.View
import androidx.annotation.OptIn
import androidx.compose.ui.text.font.FontFamily
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceException
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.SeekParameters
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
import cn.fwpt.pinshot.mobile.core.MediaPosterItem
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MobileAspectMode
import cn.fwpt.pinshot.mobile.core.MobileEqPreset
import cn.fwpt.pinshot.mobile.core.SubtitleStudyEngine
import jcifs.CIFSContext
import jcifs.smb.SmbFile
import jcifs.smb.SmbRandomAccessFile
import okhttp3.OkHttpClient
import java.io.File
import java.io.FileOutputStream
import java.util.Locale
import java.util.concurrent.Future
import java.util.concurrent.TimeUnit

enum class VideoEnhancePreset(val label: String, val contrast: Float, val saturation: Float, val brightnessOffset: Float) {
    ORIGINAL("原画直出", 1.0f, 1.0f, 0f),
    LECTURE_SHARP("网课超清", 1.14f, 1.04f, 6f),
    CINEMA_HDR("影院鲜明", 1.12f, 1.24f, 4f),
    NIGHT_VISION("暗部夜视", 1.06f, 1.06f, 34f)
}

@OptIn(UnstableApi::class)
class SmbMediaDataSource(
    private val username: String,
    private val password: String
) : BaseDataSource(true) {
    private var currentUri: Uri? = null
    private var smbCtx: CIFSContext? = null
    private var smbFile: SmbFile? = null
    private var raf: SmbRandomAccessFile? = null
    private var bytesRemaining: Long = 0L
    private var opened: Boolean = false

    override fun open(dataSpec: DataSpec): Long {
        currentUri = dataSpec.uri
        transferInitializing(dataSpec)
        try {
            val ctx = MediaSourceClient.createSmbContext(username, password)
            smbCtx = ctx
            val file = SmbFile(dataSpec.uri.toString(), ctx)
            smbFile = file
            val access = SmbRandomAccessFile(file, "r")
            raf = access
            val totalLen = access.length()
            if (dataSpec.position > totalLen) {
                throw DataSourceException(PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE)
            }
            access.seek(dataSpec.position)
            bytesRemaining = if (dataSpec.length != C.LENGTH_UNSET.toLong()) {
                dataSpec.length
            } else {
                totalLen - dataSpec.position
            }
            opened = true
            transferStarted(dataSpec)
            return bytesRemaining
        } catch (t: Throwable) {
            close()
            throw t
        }
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (bytesRemaining == 0L) return C.RESULT_END_OF_INPUT
        val toRead = minOf(length.toLong(), bytesRemaining).toInt()
        val count = raf?.read(buffer, offset, toRead) ?: -1
        if (count == -1) return C.RESULT_END_OF_INPUT
        bytesRemaining -= count
        bytesTransferred(count)
        return count
    }

    override fun getUri(): Uri? = currentUri

    override fun close() {
        currentUri = null
        try {
            runCatching { raf?.close() }
            runCatching { smbFile?.close() }
            runCatching { smbCtx?.close() }
        } finally {
            raf = null
            smbFile = null
            smbCtx = null
            if (opened) {
                opened = false
                transferEnded()
            }
        }
    }
}

private fun uriOrigin(uri: Uri?): String {
    if (uri == null) return ""
    val scheme = uri.scheme?.lowercase(Locale.ROOT) ?: return ""
    val host = uri.host?.lowercase(Locale.ROOT) ?: return ""
    val port = if (uri.port > 0) uri.port else if (scheme == "https") 443 else 80
    return "$scheme://$host:$port"
}

@OptIn(UnstableApi::class)
class RoutingMediaDataSource(
    private val context: Context,
    private val httpClient: OkHttpClient,
    private val authHeaderProvider: () -> String,
    private val allowedAuthOriginProvider: () -> String,
    private val smbCredentialsProvider: () -> Pair<String, String>
) : DataSource {
    private val listeners = mutableListOf<TransferListener>()
    private var activeDelegate: DataSource? = null

    override fun addTransferListener(transferListener: TransferListener) {
        listeners.add(transferListener)
        activeDelegate?.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        val scheme = dataSpec.uri.scheme?.lowercase(Locale.ROOT) ?: ""
        val delegate: DataSource = when (scheme) {
            "smb" -> {
                val (user, pass) = smbCredentialsProvider()
                SmbMediaDataSource(user, pass)
            }
            "http", "https" -> {
                val factory = OkHttpDataSource.Factory(httpClient)
                val auth = authHeaderProvider().replace("\r", "").replace("\n", "").trim()
                val allowedOrigin = allowedAuthOriginProvider()
                val targetOrigin = uriOrigin(dataSpec.uri)
                if (auth.isNotBlank() && allowedOrigin.isNotEmpty() && targetOrigin.equals(allowedOrigin, ignoreCase = true)) {
                    if (auth.startsWith("X-Emby-Token:", ignoreCase = true)) {
                        val token = auth.substringAfter(':').trim()
                        if (token.isNotEmpty()) {
                            factory.setDefaultRequestProperties(mapOf("X-Emby-Token" to token))
                        }
                    } else {
                        factory.setDefaultRequestProperties(mapOf("Authorization" to auth))
                    }
                }
                factory.createDataSource()
            }
            else -> DefaultDataSource.Factory(context).createDataSource()
        }
        listeners.forEach { delegate.addTransferListener(it) }
        activeDelegate = delegate
        return delegate.open(dataSpec)
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        return activeDelegate?.read(buffer, offset, length) ?: C.RESULT_END_OF_INPUT
    }

    override fun getUri(): Uri? = activeDelegate?.uri

    override fun getResponseHeaders(): Map<String, List<String>> =
        activeDelegate?.responseHeaders ?: emptyMap()

    override fun close() {
        try {
            activeDelegate?.close()
        } finally {
            activeDelegate = null
        }
    }
}

@OptIn(UnstableApi::class)
class UniversalPlayerController(context: Context) {
    private val appContext: Context = context.applicationContext

    @Volatile
    private var currentAuthHeader: String = ""

    @Volatile
    private var currentAuthOrigin: String = ""

    @Volatile
    private var currentSmbUser: String = ""

    @Volatile
    private var currentSmbPass: String = ""

    private var pendingEqPreset: MobileEqPreset = MobileEqPreset.FLAT
    private var pendingVolumePercent: Int = 100
    private var pendingMaxVolumePercent: Int = 200

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(false)
        // Strip X-Emby-Token / Authorization if a media server redirects to a different origin (e.g. CDN)
        .addNetworkInterceptor { chain ->
            val req = chain.request()
            val url = req.url
            val reqOrigin = "${url.scheme.lowercase(Locale.ROOT)}://${url.host.lowercase(Locale.ROOT)}:${url.port}"
            val allowed = currentAuthOrigin
            val sanitized = if (allowed.isNotEmpty() && !reqOrigin.equals(allowed, ignoreCase = true)) {
                req.newBuilder()
                    .removeHeader("Authorization")
                    .removeHeader("X-Emby-Token")
                    .build()
            } else {
                req
            }
            chain.proceed(sanitized)
        }
        .build()

    private var loudnessEnhancer: LoudnessEnhancer? = null
    private var equalizer: Equalizer? = null
    private var serviceControllerFuture: Future<MediaController>? = null
    private var backgroundPlaybackEnabled: Boolean = true

    val exoPlayer: ExoPlayer

    init {
        val renderersFactory = DefaultRenderersFactory(appContext)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER)
            .setEnableDecoderFallback(true)

        val routingFactory = DataSource.Factory {
            RoutingMediaDataSource(
                context = appContext,
                httpClient = httpClient,
                authHeaderProvider = { currentAuthHeader },
                allowedAuthOriginProvider = { currentAuthOrigin },
                smbCredentialsProvider = { currentSmbUser to currentSmbPass }
            )
        }

        val audioAttrs = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
            .build()

        exoPlayer = ExoPlayer.Builder(appContext, renderersFactory)
            .setMediaSourceFactory(DefaultMediaSourceFactory(routingFactory))
            .setAudioAttributes(audioAttrs, /* handleAudioFocus= */ true)
            .setHandleAudioBecomingNoisy(true)
            .setSeekBackIncrementMs(5_000L)
            .setSeekForwardIncrementMs(5_000L)
            .build()
            .apply {
                setSeekParameters(SeekParameters.EXACT)
                addListener(object : Player.Listener {
                    override fun onAudioSessionIdChanged(audioSessionId: Int) {
                        attachAudioEffects(audioSessionId)
                    }
                })
            }

        // Share this ExoPlayer with foreground PinShotMediaPlaybackService for lock-screen & background audio
        PinShotMediaPlaybackService.attachSharedPlayer(exoPlayer)
    }

    fun setBackgroundPlaybackEnabled(enabled: Boolean) {
        backgroundPlaybackEnabled = enabled
        if (enabled) {
            if (serviceControllerFuture == null) {
                runCatching {
                    val token = SessionToken(
                        appContext,
                        ComponentName(appContext, PinShotMediaPlaybackService::class.java)
                    )
                    serviceControllerFuture = MediaController.Builder(appContext, token).buildAsync()
                }
            }
        } else {
            serviceControllerFuture?.let { future ->
                runCatching { MediaController.releaseFuture(future) }
            }
            serviceControllerFuture = null
            runCatching {
                appContext.stopService(Intent(appContext, PinShotMediaPlaybackService::class.java))
            }
        }
    }

    private fun attachAudioEffects(sessionId: Int) {
        if (sessionId == C.AUDIO_SESSION_ID_UNSET || sessionId <= 0) return
        releaseAudioEffects()
        runCatching { loudnessEnhancer = LoudnessEnhancer(sessionId).apply { enabled = false } }
        runCatching { equalizer = Equalizer(0, sessionId).apply { enabled = false } }
        applyPendingAudioEffects()
    }

    private fun applyPendingAudioEffects() {
        applyVolumeInternal(pendingVolumePercent, pendingMaxVolumePercent)
        applyEqInternal(pendingEqPreset)
    }

    private fun releaseAudioEffects() {
        runCatching { loudnessEnhancer?.release() }
        runCatching { equalizer?.release() }
        loudnessEnhancer = null
        equalizer = null
    }

    fun clearCredentials() {
        currentAuthHeader = ""
        currentAuthOrigin = ""
        currentSmbUser = ""
        currentSmbPass = ""
    }

    fun playItem(item: MediaPosterItem, startPositionMs: Long = 0L) {
        val parsedUri = Uri.parse(item.playUri)
        currentAuthHeader = item.authHeader
        currentAuthOrigin = uriOrigin(parsedUri)
        currentSmbUser = item.smbUsername
        currentSmbPass = item.smbPassword
        val meta = MediaMetadata.Builder()
            .setTitle(item.title)
            .setArtist("瞬贴 PinShot")
            .setAlbumTitle(item.extension.uppercase(Locale.ROOT))
            .build()
        val mediaItem = MediaItem.Builder()
            .setUri(parsedUri)
            .setMediaMetadata(meta)
            .build()
        if (backgroundPlaybackEnabled) {
            setBackgroundPlaybackEnabled(true)
        }
        exoPlayer.setMediaItem(mediaItem, startPositionMs.coerceAtLeast(0L))
        exoPlayer.prepare()
        exoPlayer.playWhenReady = true
    }

    fun setPlaybackSpeed(speed: Float, preservePitch: Boolean = true): Float {
        val clamped = SubtitleStudyEngine.clampPlaybackSpeed(speed)
        exoPlayer.playbackParameters = PlaybackParameters(clamped, if (preservePitch) 1.0f else clamped)
        return clamped
    }

    fun stepFrame(deltaFrames: Int): Long {
        exoPlayer.pause()
        val rawDuration = exoPlayer.duration
        val current = exoPlayer.currentPosition.coerceAtLeast(0L)
        if (rawDuration == C.TIME_UNSET || rawDuration <= 0L) return current
        val target = SubtitleStudyEngine.stepFrameMs(current, rawDuration, 24.0, deltaFrames)
        exoPlayer.setSeekParameters(SeekParameters.EXACT)
        exoPlayer.seekTo(target)
        return target
    }

    fun setSoftwareVolumePercent(percent: Int, maxPercent: Int = 200) {
        pendingMaxVolumePercent = maxPercent.coerceIn(100, 200)
        pendingVolumePercent = percent.coerceIn(0, pendingMaxVolumePercent)
        applyVolumeInternal(pendingVolumePercent, pendingMaxVolumePercent)
    }

    private fun applyVolumeInternal(clamped: Int, maxPercent: Int) {
        val safe = clamped.coerceIn(0, maxPercent.coerceIn(100, 200))
        if (safe <= 100) {
            exoPlayer.volume = safe / 100f
            runCatching {
                loudnessEnhancer?.setTargetGain(0)
                loudnessEnhancer?.enabled = false
            }
        } else {
            exoPlayer.volume = 1.0f
            val boostMb = (safe - 100) * 18
            runCatching {
                if (loudnessEnhancer == null) {
                    val sid = exoPlayer.audioSessionId
                    if (sid != C.AUDIO_SESSION_ID_UNSET && sid > 0) {
                        loudnessEnhancer = LoudnessEnhancer(sid).apply { enabled = false }
                    }
                }
                loudnessEnhancer?.setTargetGain(boostMb)
                loudnessEnhancer?.enabled = true
            }
        }
    }

    fun applyAudioEqPreset(preset: MobileEqPreset) {
        pendingEqPreset = preset
        applyEqInternal(preset)
    }

    private fun applyEqInternal(preset: MobileEqPreset) {
        runCatching {
            if (equalizer == null) {
                val sid = exoPlayer.audioSessionId
                if (sid != C.AUDIO_SESSION_ID_UNSET && sid > 0) {
                    equalizer = Equalizer(0, sid).apply { enabled = false }
                }
            }
            val eq = equalizer ?: return
            val bands = eq.numberOfBands.toInt()
            if (bands <= 0) return
            if (preset == MobileEqPreset.FLAT) {
                eq.enabled = false
                return
            }
            eq.enabled = true
            val gains = preset.bandGainsDb
            for (b in 0 until bands) {
                val mappedIdx = ((b.toFloat() / maxOf(1, bands - 1)) * (gains.size - 1)).toInt()
                    .coerceIn(0, gains.size - 1)
                val mb = (gains[mappedIdx] * 100).coerceIn(
                    eq.bandLevelRange[0].toInt(),
                    eq.bandLevelRange[1].toInt()
                ).toShort()
                eq.setBandLevel(b.toShort(), mb)
            }
        }
    }

    fun applyAspectMode(playerView: PlayerView?, mode: MobileAspectMode) {
        if (playerView == null) return
        val targetMode = when (mode) {
            MobileAspectMode.FIT -> AspectRatioFrameLayout.RESIZE_MODE_FIT
            MobileAspectMode.ZOOM -> AspectRatioFrameLayout.RESIZE_MODE_ZOOM
            MobileAspectMode.FILL -> AspectRatioFrameLayout.RESIZE_MODE_FILL
            MobileAspectMode.FIXED_WIDTH -> AspectRatioFrameLayout.RESIZE_MODE_FIXED_WIDTH
        }
        if (playerView.resizeMode != targetMode) {
            playerView.resizeMode = targetMode
        }
    }

    fun applyVideoEnhanceEffect(targetView: View?, preset: VideoEnhancePreset) {
        if (targetView == null) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
        if (preset == VideoEnhancePreset.ORIGINAL) {
            targetView.setRenderEffect(null)
            return
        }
        val satMatrix = ColorMatrix().apply { setSaturation(preset.saturation) }
        val c = preset.contrast
        val t = (1f - c) * 128f + preset.brightnessOffset
        val contrastMatrix = ColorMatrix(
            floatArrayOf(
                c, 0f, 0f, 0f, t,
                0f, c, 0f, 0f, t,
                0f, 0f, c, 0f, t,
                0f, 0f, 0f, 1f, 0f
            )
        )
        satMatrix.postConcat(contrastMatrix)
        targetView.setRenderEffect(
            RenderEffect.createColorFilterEffect(ColorMatrixColorFilter(satMatrix))
        )
    }

    fun loadExternalSubtitleFont(uri: Uri): Result<Pair<String, FontFamily>> = runCatching {
        val maxFontBytes = 32L * 1024L * 1024L
        val dir = File(appContext.filesDir, "subtitle-fonts").apply { mkdirs() }
        // Clean up any legacy unbounded font files
        dir.listFiles()?.forEach { old ->
            if (old.name.startsWith("ext_font_")) old.delete()
        }
        val tmp = File(dir, "active_custom_font.tmp")
        val dest = File(dir, "active_custom_font.ttf")
        try {
            appContext.contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(tmp).use { output ->
                    val buf = ByteArray(16 * 1024)
                    var total = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > maxFontBytes) error("字体文件超过 32 MB 限制")
                        output.write(buf, 0, n)
                    }
                    if (total < 12L) error("字体文件损坏或为空")
                }
            } ?: error("无法读取所选字体文件")
            if (dest.exists()) dest.delete()
            if (!tmp.renameTo(dest)) {
                tmp.copyTo(dest, overwrite = true)
                tmp.delete()
            }
            val tf = Typeface.createFromFile(dest)
            val displayName = resolveUriDisplayName(uri) ?: dest.name
            displayName to FontFamily(tf)
        } catch (t: Throwable) {
            tmp.delete()
            throw t
        }
    }

    private fun resolveUriDisplayName(uri: Uri): String? {
        runCatching {
            appContext.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val name = c.getString(0)
                    if (!name.isNullOrBlank()) return name
                }
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/')
    }

    fun release() {
        clearCredentials()
        releaseAudioEffects()
        setBackgroundPlaybackEnabled(false)
        PinShotMediaPlaybackService.detachSharedPlayer(exoPlayer)
        exoPlayer.release()
        runCatching { httpClient.dispatcher.cancelAll() }
        runCatching { httpClient.connectionPool.evictAll() }
        runCatching { httpClient.dispatcher.executorService.shutdown() }
    }
}
