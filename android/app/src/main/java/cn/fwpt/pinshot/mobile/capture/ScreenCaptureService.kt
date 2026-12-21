package cn.fwpt.pinshot.mobile.capture

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.MediaRecorder
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.util.DisplayMetrics
import android.view.WindowManager
import androidx.core.app.NotificationCompat
import cn.fwpt.pinshot.mobile.MainActivity
import cn.fwpt.pinshot.mobile.R
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.io.File
import java.io.FileOutputStream

sealed class ScreenCaptureEvent {
    data class ScreenshotReady(val filePath: String, val width: Int, val height: Int, val timestamp: Long = System.currentTimeMillis()) : ScreenCaptureEvent()
    data class RecordingFinished(val filePath: String, val durationMs: Long, val timestamp: Long = System.currentTimeMillis()) : ScreenCaptureEvent()
    data class Error(val message: String, val timestamp: Long = System.currentTimeMillis()) : ScreenCaptureEvent()
}

object ScreenCaptureBridge {
    private val _isRecording = MutableStateFlow(false)
    val isRecording: StateFlow<Boolean> = _isRecording

    private val _recordingStartMs = MutableStateFlow(0L)
    val recordingStartMs: StateFlow<Long> = _recordingStartMs

    private val _lastEvent = MutableStateFlow<ScreenCaptureEvent?>(null)
    val lastEvent: StateFlow<ScreenCaptureEvent?> = _lastEvent

    internal fun setRecording(active: Boolean) {
        _isRecording.value = active
        _recordingStartMs.value = if (active) System.currentTimeMillis() else 0L
    }

    internal fun postEvent(event: ScreenCaptureEvent) {
        _lastEvent.value = event
    }

    fun consumeEvent() {
        _lastEvent.value = null
    }
}

class ScreenCaptureService : Service() {
    companion object {
        const val ACTION_TAKE_SCREENSHOT = "cn.fwpt.pinshot.mobile.action.TAKE_SCREENSHOT"
        const val ACTION_START_RECORDING = "cn.fwpt.pinshot.mobile.action.START_RECORDING"
        const val ACTION_STOP_RECORDING = "cn.fwpt.pinshot.mobile.action.STOP_RECORDING"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
        const val EXTRA_DELAY_MS = "delay_ms"
        const val EXTRA_WITH_AUDIO = "with_audio"

        private const val CHANNEL_ID = "pinshot_screen_capture"
        private const val NOTIF_ID = 4102

        fun startScreenshot(context: Context, resultCode: Int, data: Intent, delayMs: Long = 350L) {
            val intent = Intent(context, ScreenCaptureService::class.java).apply {
                action = ACTION_TAKE_SCREENSHOT
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_RESULT_DATA, data)
                putExtra(EXTRA_DELAY_MS, delayMs)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun startRecording(context: Context, resultCode: Int, data: Intent, withAudio: Boolean) {
            val intent = Intent(context, ScreenCaptureService::class.java).apply {
                action = ACTION_START_RECORDING
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_RESULT_DATA, data)
                putExtra(EXTRA_WITH_AUDIO, withAudio)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stopRecording(context: Context) {
            val intent = Intent(context, ScreenCaptureService::class.java).apply {
                action = ACTION_STOP_RECORDING
            }
            context.startService(intent)
        }
    }

    private var projection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var mediaRecorder: MediaRecorder? = null
    private var workerThread: HandlerThread? = null
    private var workerHandler: Handler? = null
    private var activeRecordingFile: File? = null
    private var recordingStartedAtMs: Long = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ensureChannel()
        workerThread = HandlerThread("PinShotCaptureWorker").apply { start() }
        workerHandler = Handler(workerThread!!.looper)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP_RECORDING -> {
                stopActiveRecording(emitFinished = true)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_TAKE_SCREENSHOT -> {
                startForegroundCompat("正在准备屏幕捕获…", showStop = false)
                val code = intent.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED)
                val data = extractResultIntent(intent)
                val delayMs = intent.getLongExtra(EXTRA_DELAY_MS, 350L).coerceIn(150L, 10_000L)
                if (code != Activity.RESULT_OK || data == null) {
                    ScreenCaptureBridge.postEvent(ScreenCaptureEvent.Error("未获得系统屏幕捕获授权"))
                    stopSelf()
                    return START_NOT_STICKY
                }
                workerHandler?.postDelayed({
                    captureSingleScreenshot(code, data)
                }, delayMs)
            }
            ACTION_START_RECORDING -> {
                startForegroundCompat("瞬贴 PinShot 正在录制高清屏幕…", showStop = true)
                val code = intent.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED)
                val data = extractResultIntent(intent)
                val withAudio = intent.getBooleanExtra(EXTRA_WITH_AUDIO, false)
                if (code != Activity.RESULT_OK || data == null) {
                    ScreenCaptureBridge.postEvent(ScreenCaptureEvent.Error("未获得系统录屏授权"))
                    stopSelf()
                    return START_NOT_STICKY
                }
                beginScreenRecording(code, data, withAudio)
            }
        }
        return START_NOT_STICKY
    }

    @Suppress("DEPRECATION")
    private fun extractResultIntent(intent: Intent): Intent? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
        } else {
            intent.getParcelableExtra(EXTRA_RESULT_DATA)
        }
    }

    private fun screenMetrics(): Triple<Int, Int, Int> {
        val wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        val dm = DisplayMetrics()
        @Suppress("DEPRECATION")
        wm.defaultDisplay.getRealMetrics(dm)
        val w = dm.widthPixels.coerceAtLeast(320)
        val h = dm.heightPixels.coerceAtLeast(320)
        val dpi = dm.densityDpi.coerceAtLeast(160)
        return Triple(w, h, dpi)
    }

    private fun captureSingleScreenshot(resultCode: Int, data: Intent) {
        try {
            val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
            val mp = mgr.getMediaProjection(resultCode, data) ?: error("系统拒绝创建屏幕捕获会话")
            projection = mp
            mp.registerCallback(object : MediaProjection.Callback() {
                override fun onStop() {
                    releaseProjectionResources()
                }
            }, workerHandler)

            val (w, h, dpi) = screenMetrics()
            val reader = ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, 2)
            imageReader = reader
            virtualDisplay = mp.createVirtualDisplay(
                "PinShotScreenshot",
                w, h, dpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                reader.surface,
                null,
                workerHandler
            )

            var captured = false
            reader.setOnImageAvailableListener({ r ->
                if (captured) return@setOnImageAvailableListener
                val img = r.acquireLatestImage() ?: return@setOnImageAvailableListener
                captured = true
                try {
                    val plane = img.planes[0]
                    val buf = plane.buffer
                    val pixelStride = plane.pixelStride
                    val rowStride = plane.rowStride
                    val rowPadding = rowStride - pixelStride * w
                    val rawBmp = Bitmap.createBitmap(
                        w + rowPadding / pixelStride,
                        h,
                        Bitmap.Config.ARGB_8888
                    )
                    rawBmp.copyPixelsFromBuffer(buf)
                    val cropped = Bitmap.createBitmap(rawBmp, 0, 0, w, h)
                    rawBmp.recycle()

                    val outDir = File(filesDir, "pinshot_studio/captures").apply { mkdirs() }
                    val outFile = File(outDir, "screen_${System.currentTimeMillis()}.png")
                    FileOutputStream(outFile).use { fos ->
                        cropped.compress(Bitmap.CompressFormat.PNG, 100, fos)
                    }
                    cropped.recycle()
                    ScreenCaptureBridge.postEvent(ScreenCaptureEvent.ScreenshotReady(outFile.absolutePath, w, h))
                    val reopen = Intent(this, MainActivity::class.java).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                    }
                    runCatching { startActivity(reopen) }
                } catch (t: Throwable) {
                    ScreenCaptureBridge.postEvent(ScreenCaptureEvent.Error("截图保存失败：${t.message}"))
                } finally {
                    img.close()
                    releaseProjectionResources()
                    stopSelf()
                }
            }, workerHandler)
        } catch (t: Throwable) {
            ScreenCaptureBridge.postEvent(ScreenCaptureEvent.Error("屏幕捕获失败：${t.message}"))
            releaseProjectionResources()
            stopSelf()
        }
    }

    private fun beginScreenRecording(resultCode: Int, data: Intent, withAudio: Boolean) {
        try {
            val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
            val mp = mgr.getMediaProjection(resultCode, data) ?: error("系统拒绝创建录屏会话")
            projection = mp
            mp.registerCallback(object : MediaProjection.Callback() {
                override fun onStop() {
                    stopActiveRecording(emitFinished = true)
                    stopSelf()
                }
            }, workerHandler)

            val (rawW, rawH, dpi) = screenMetrics()
            // Cap video encoding dimensions at 1080p even numbers for universal H.264 encoder compatibility
            val scale = minOf(1f, 1920f / maxOf(rawW, rawH))
            val encW = ((rawW * scale).toInt() / 2) * 2
            val encH = ((rawH * scale).toInt() / 2) * 2

            val outDir = File(filesDir, "pinshot_studio/exports").apply { mkdirs() }
            val outFile = File(outDir, "PinShot_Rec_${System.currentTimeMillis()}.mp4")
            activeRecordingFile = outFile

            val mr = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                MediaRecorder(this)
            } else {
                @Suppress("DEPRECATION")
                MediaRecorder()
            }
            if (withAudio) {
                mr.setAudioSource(MediaRecorder.AudioSource.MIC)
            }
            mr.setVideoSource(MediaRecorder.VideoSource.SURFACE)
            mr.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            mr.setVideoEncoder(MediaRecorder.VideoEncoder.H264)
            if (withAudio) {
                mr.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
                mr.setAudioEncodingBitRate(128_000)
                mr.setAudioSamplingRate(44_100)
            }
            mr.setVideoSize(encW.coerceAtLeast(320), encH.coerceAtLeast(320))
            mr.setVideoFrameRate(30)
            mr.setVideoEncodingBitRate(6_000_000)
            mr.setOutputFile(outFile.absolutePath)
            mr.prepare()

            mediaRecorder = mr
            virtualDisplay = mp.createVirtualDisplay(
                "PinShotScreenRecord",
                encW.coerceAtLeast(320),
                encH.coerceAtLeast(320),
                dpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                mr.surface,
                null,
                workerHandler
            )
            mr.start()
            recordingStartedAtMs = System.currentTimeMillis()
            ScreenCaptureBridge.setRecording(true)
        } catch (t: Throwable) {
            ScreenCaptureBridge.setRecording(false)
            ScreenCaptureBridge.postEvent(ScreenCaptureEvent.Error("启动系统录屏失败：${t.message}"))
            releaseProjectionResources()
            stopSelf()
        }
    }

    private fun stopActiveRecording(emitFinished: Boolean) {
        val file = activeRecordingFile
        val dur = (System.currentTimeMillis() - recordingStartedAtMs).coerceAtLeast(500L)
        activeRecordingFile = null
        ScreenCaptureBridge.setRecording(false)
        runCatching {
            mediaRecorder?.stop()
        }
        runCatching {
            mediaRecorder?.reset()
            mediaRecorder?.release()
        }
        mediaRecorder = null
        releaseProjectionResources()
        if (emitFinished && file != null && file.isFile && file.length() > 1024L) {
            ScreenCaptureBridge.postEvent(ScreenCaptureEvent.RecordingFinished(file.absolutePath, dur))
        }
    }

    private fun releaseProjectionResources() {
        runCatching { virtualDisplay?.release() }
        virtualDisplay = null
        runCatching { imageReader?.close() }
        imageReader = null
        runCatching { projection?.stop() }
        projection = null
    }

    private fun startForegroundCompat(text: String, showStop: Boolean) {
        val openPending = PendingIntent.getActivity(
            this,
            1,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_pinshot_launcher)
            .setContentTitle("瞬贴 PinShot")
            .setContentText(text)
            .setOngoing(true)
            .setContentIntent(openPending)
        if (showStop) {
            val stopPending = PendingIntent.getService(
                this,
                2,
                Intent(this, ScreenCaptureService::class.java).apply { action = ACTION_STOP_RECORDING },
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            )
            builder.addAction(0, "停止录屏", stopPending)
        }
        val notif: Notification = builder.build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        } else {
            startForeground(NOTIF_ID, notif)
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            val ch = NotificationChannel(
                CHANNEL_ID,
                "瞬贴截屏与录屏服务",
                NotificationManager.IMPORTANCE_LOW
            )
            nm.createNotificationChannel(ch)
        }
    }

    override fun onDestroy() {
        if (mediaRecorder != null) {
            stopActiveRecording(emitFinished = false)
        } else {
            releaseProjectionResources()
        }
        workerThread?.quitSafely()
        super.onDestroy()
    }
}
