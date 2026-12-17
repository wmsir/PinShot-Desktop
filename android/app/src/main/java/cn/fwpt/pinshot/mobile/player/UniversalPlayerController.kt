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
import androidx.media3.common.C
import androidx.media3.common.MediaItem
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
import cn.fwpt.pinshot.mobile.core.MediaPosterItem
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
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

enum class AudioEqPreset(val label: String) {
    FLAT("原声直出"),
    VOICE_STUDY("人声精听增强"),
    CINEMA_BASS("影院低频氛围")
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

    val exoPlayer: ExoPlayer

    init {
        // EXTENSION_RENDERER_MODE_PREFER activates org.jellyfin.media3:media3-ffmpeg-decoder
        // for AC3/EAC3/DTS/TrueHD/FLAC/ALAC/APE/WMA/Vorbis/Opus + MKV/AVI/RMVB/FLV/TS playback.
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

        val mediaSourceFactory = DefaultMediaSourceFactory(routingFactory)

        exoPlayer = ExoPlayer.Builder(context, renderersFactory)
            .setMediaSourceFactory(mediaSourceFactory)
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
    }

    private fun attachAudioEffects(sessionId: Int) {
        if (sessionId == C.AUDIO_SESSION_ID_UNSET || sessionId <= 0) return
        releaseAudioEffects()
        runCatching {
            loudnessEnhancer = LoudnessEnhancer(sessionId).apply { enabled = false }
        }
        runCatching {
            equalizer = Equalizer(0, sessionId).apply { enabled = false }
        }
    }

    private fun releaseAudioEffects() {
        runCatching { loudnessEnhancer?.release() }
        runCatching { equalizer?.release() }
        loudnessEnhancer = null
        equalizer = null
    }

    fun playItem(item: MediaPosterItem) {
        currentAuthHeader = item.authHeader
        currentSmbUser = item.smbUsername
        currentSmbPass = item.smbPassword
        val mediaItem = MediaItem.fromUri(Uri.parse(item.playUri))
        exoPlayer.setMediaItem(mediaItem)
        exoPlayer.prepare()
        exoPlayer.playWhenReady = true
    }

    fun setPlaybackSpeed(speed: Float): Float {
        val clamped = SubtitleStudyEngine.clampPlaybackSpeed(speed)
        exoPlayer.playbackParameters = PlaybackParameters(clamped, 1.0f)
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

    fun setSoftwareVolumePercent(percent: Int) {
        val clamped = percent.coerceIn(0, 200)
        if (clamped <= 100) {
            exoPlayer.volume = clamped / 100f
            runCatching {
                loudnessEnhancer?.setTargetGain(0)
                loudnessEnhancer?.enabled = false
            }
        } else {
            exoPlayer.volume = 1.0f
            val boostMb = (clamped - 100) * 18 // up to +18dB (~200% perceived loudness)
            runCatching {
                if (loudnessEnhancer == null) attachAudioEffects(exoPlayer.audioSessionId)
                loudnessEnhancer?.setTargetGain(boostMb)
                loudnessEnhancer?.enabled = true
            }
        }
    }

    fun applyAudioEqPreset(preset: AudioEqPreset) {
        runCatching {
            if (equalizer == null) attachAudioEffects(exoPlayer.audioSessionId)
            val eq = equalizer ?: return
            val bands = eq.numberOfBands.toInt()
            if (bands <= 0) return
            when (preset) {
                AudioEqPreset.FLAT -> eq.enabled = false
                AudioEqPreset.VOICE_STUDY -> {
                    eq.enabled = true
                    for (b in 0 until bands) {
                        val freqKhz = eq.getCenterFreq(b.toShort()) / 1_000_000f
                        val level: Short = when {
                            freqKhz in 0.8f..4.2f -> 450
                            freqKhz < 0.25f -> -250
                            else -> 0
                        }
                        eq.setBandLevel(b.toShort(), level)
                    }
                }
                AudioEqPreset.CINEMA_BASS -> {
                    eq.enabled = true
                    for (b in 0 until bands) {
                        val freqKhz = eq.getCenterFreq(b.toShort()) / 1_000_000f
                        val level: Short = when {
                            freqKhz < 0.25f -> 500
                            freqKhz > 6.0f -> 300
                            else -> 100
                        }
                        eq.setBandLevel(b.toShort(), level)
                    }
                }
            }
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
        exoPlayer.release()
    }
}
