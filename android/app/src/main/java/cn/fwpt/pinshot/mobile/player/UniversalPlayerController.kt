package cn.fwpt.pinshot.mobile.player

import android.content.Context
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.RenderEffect
import android.graphics.Typeface
import android.media.audiofx.Equalizer
import android.media.audiofx.LoudnessEnhancer
import android.net.Uri
import android.os.Build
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
import androidx.media3.session.MediaSession
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
import cn.fwpt.pinshot.mobile.core.MediaPosterItem
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MobileAspectMode
import cn.fwpt.pinshot.mobile.core.MobileEqPreset
import cn.fwpt.pinshot.mobile.core.SubtitleStudyEngine
import jcifs.smb.SmbFile
import jcifs.smb.SmbRandomAccessFile
import okhttp3.OkHttpClient
import java.io.File
import java.io.FileOutputStream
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
    private var raf: SmbRandomAccessFile? = null
    private var bytesRemaining: Long = 0L
    private var opened: Boolean = false

    override fun open(dataSpec: DataSpec): Long {
        currentUri = dataSpec.uri
        transferInitializing(dataSpec)
        val ctx = MediaSourceClient.createSmbContext(username, password)
        val file = SmbFile(dataSpec.uri.toString(), ctx)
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
            raf?.close()
        } finally {
            raf = null
            if (opened) {
                opened = false
                transferEnded()
            }
        }
    }
}

@OptIn(UnstableApi::class)
class RoutingMediaDataSource(
    private val context: Context,
    private val httpClient: OkHttpClient,
    private val authHeaderProvider: () -> String,
    private val smbCredentialsProvider: () -> Pair<String, String>
) : DataSource {
    private val listeners = mutableListOf<TransferListener>()
    private var activeDelegate: DataSource? = null

    override fun addTransferListener(transferListener: TransferListener) {
        listeners.add(transferListener)
        activeDelegate?.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        val scheme = dataSpec.uri.scheme?.lowercase() ?: ""
        val delegate: DataSource = when (scheme) {
            "smb" -> {
                val (user, pass) = smbCredentialsProvider()
                SmbMediaDataSource(user, pass)
            }
            "http", "https" -> {
                val factory = OkHttpDataSource.Factory(httpClient)
                val auth = authHeaderProvider()
                if (auth.isNotBlank()) {
                    factory.setDefaultRequestProperties(mapOf("Authorization" to auth))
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

    override fun close() {
        try {
            activeDelegate?.close()
        } finally {
            activeDelegate = null
        }
    }
}

@OptIn(UnstableApi::class)
class UniversalPlayerController(private val context: Context) {
    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    @Volatile
    private var currentAuthHeader: String = ""

    @Volatile
    private var currentSmbUser: String = ""

    @Volatile
    private var currentSmbPass: String = ""

    private var loudnessEnhancer: LoudnessEnhancer? = null
    private var equalizer: Equalizer? = null
    private var activeSession: MediaSession? = null

    val exoPlayer: ExoPlayer

    init {
        val renderersFactory = DefaultRenderersFactory(context)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER)
            .setEnableDecoderFallback(true)

        val routingFactory = DataSource.Factory {
            RoutingMediaDataSource(
                context = context,
                httpClient = httpClient,
                authHeaderProvider = { currentAuthHeader },
                smbCredentialsProvider = { currentSmbUser to currentSmbPass }
            )
        }

        val audioAttrs = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
            .build()

        exoPlayer = ExoPlayer.Builder(context, renderersFactory)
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

        // Attach Media3 MediaSession for lock-screen controls & Bluetooth headset buttons
        activeSession = runCatching {
            MediaSession.Builder(context, exoPlayer)
                .setId("pinshot_active_session_${System.currentTimeMillis()}")
                .build()
        }.getOrNull()
    }

    private fun attachAudioEffects(sessionId: Int) {
        if (sessionId == C.AUDIO_SESSION_ID_UNSET || sessionId <= 0) return
        releaseAudioEffects()
        runCatching { loudnessEnhancer = LoudnessEnhancer(sessionId).apply { enabled = false } }
        runCatching { equalizer = Equalizer(0, sessionId).apply { enabled = false } }
    }

    private fun releaseAudioEffects() {
        runCatching { loudnessEnhancer?.release() }
        runCatching { equalizer?.release() }
        loudnessEnhancer = null
        equalizer = null
    }

    fun playItem(item: MediaPosterItem, startPositionMs: Long = 0L) {
        currentAuthHeader = item.authHeader
        currentSmbUser = item.smbUsername
        currentSmbPass = item.smbPassword
        val meta = MediaMetadata.Builder()
            .setTitle(item.title)
            .setArtist("瞬贴 PinShot")
            .setAlbumTitle(item.extension.uppercase())
            .build()
        val mediaItem = MediaItem.Builder()
            .setUri(Uri.parse(item.playUri))
            .setMediaMetadata(meta)
            .build()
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
        val duration = exoPlayer.duration.coerceAtLeast(1L)
        val current = exoPlayer.currentPosition.coerceAtLeast(0L)
        val target = SubtitleStudyEngine.stepFrameMs(current, duration, 24.0, deltaFrames)
        exoPlayer.setSeekParameters(SeekParameters.EXACT)
        exoPlayer.seekTo(target)
        return target
    }

    fun setSoftwareVolumePercent(percent: Int, maxPercent: Int = 200) {
        val clamped = percent.coerceIn(0, maxPercent.coerceIn(100, 200))
        if (clamped <= 100) {
            exoPlayer.volume = clamped / 100f
            runCatching {
                loudnessEnhancer?.setTargetGain(0)
                loudnessEnhancer?.enabled = false
            }
        } else {
            exoPlayer.volume = 1.0f
            val boostMb = (clamped - 100) * 18
            runCatching {
                if (loudnessEnhancer == null) attachAudioEffects(exoPlayer.audioSessionId)
                loudnessEnhancer?.setTargetGain(boostMb)
                loudnessEnhancer?.enabled = true
            }
        }
    }

    fun applyAudioEqPreset(preset: MobileEqPreset) {
        runCatching {
            if (equalizer == null) attachAudioEffects(exoPlayer.audioSessionId)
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
        playerView.resizeMode = when (mode) {
            MobileAspectMode.FIT -> AspectRatioFrameLayout.RESIZE_MODE_FIT
            MobileAspectMode.ZOOM -> AspectRatioFrameLayout.RESIZE_MODE_ZOOM
            MobileAspectMode.FILL -> AspectRatioFrameLayout.RESIZE_MODE_FILL
            MobileAspectMode.FIXED_WIDTH -> AspectRatioFrameLayout.RESIZE_MODE_FIXED_WIDTH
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
        val dir = File(context.filesDir, "subtitle-fonts").apply { mkdirs() }
        val dest = File(dir, "ext_font_${System.currentTimeMillis()}.ttf")
        context.contentResolver.openInputStream(uri)?.use { input ->
            FileOutputStream(dest).use { output -> input.copyTo(output) }
        } ?: error("无法读取所选字体文件")
        val tf = Typeface.createFromFile(dest)
        val label = uri.lastPathSegment?.substringAfterLast('/') ?: dest.name
        label to FontFamily(tf)
    }

    fun release() {
        releaseAudioEffects()
        runCatching { activeSession?.release() }
        activeSession = null
        exoPlayer.release()
    }
}
