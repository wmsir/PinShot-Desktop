package cn.fwpt.pinshot.mobile.capture

import android.app.Service
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.PixelFormat
import android.graphics.drawable.Animatable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import java.io.File
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Cross-app floating Pin window with drag, resize, opacity, screen-edge magnetic auto-hide peek pill,
 * and animated GIF pin playback support.
 */
class FloatingPinOverlayService : Service() {
    companion object {
        const val EXTRA_TITLE = "pin_title"
        const val EXTRA_IMAGE_PATH = "pin_image_path"
        const val EXTRA_TEXT = "pin_text"
        const val EXTRA_IS_TEXT = "pin_is_text"
        const val EXTRA_OPACITY = "pin_opacity"
        const val ACTION_CLOSE_ALL = "cn.fwpt.pinshot.mobile.action.CLOSE_FLOATING_PINS"

        fun showFloatingPin(
            context: Context,
            title: String,
            imagePath: String,
            isText: Boolean,
            cardText: String,
            opacity: Float = 0.96f
        ): Boolean {
            if (!Settings.canDrawOverlays(context)) return false
            val intent = Intent(context, FloatingPinOverlayService::class.java).apply {
                putExtra(EXTRA_TITLE, title)
                putExtra(EXTRA_IMAGE_PATH, imagePath)
                putExtra(EXTRA_IS_TEXT, isText)
                putExtra(EXTRA_TEXT, cardText)
                putExtra(EXTRA_OPACITY, opacity)
            }
            context.startService(intent)
            return true
        }

        fun closeAll(context: Context) {
            context.startService(Intent(context, FloatingPinOverlayService::class.java).apply {
                action = ACTION_CLOSE_ALL
            })
        }

        fun isGifFile(path: String): Boolean {
            if (path.lowercase(Locale.ROOT).endsWith(".gif")) return true
            val f = File(path)
            if (!f.exists() || f.length() < 6L) return false
            return runCatching {
                f.inputStream().use { ins ->
                    val hdr = ByteArray(6)
                    if (ins.read(hdr) < 6) false
                    else String(hdr, Charsets.US_ASCII).let { it == "GIF89a" || it == "GIF87a" }
                }
            }.getOrDefault(false)
        }
    }

    private data class OverlayRecord(
        val rootView: View,
        val onCleanup: () -> Unit
    )

    private var wm: WindowManager? = null
    private val activeOverlays = mutableListOf<OverlayRecord>()
    private val mainHandler = Handler(Looper.getMainLooper())

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_CLOSE_ALL) {
            removeAllOverlays()
            stopSelf()
            return START_NOT_STICKY
        }
        if (!Settings.canDrawOverlays(this)) {
            stopSelf()
            return START_NOT_STICKY
        }
        val title = intent?.getStringExtra(EXTRA_TITLE).orEmpty().ifBlank { "瞬贴悬浮窗" }
        val imagePath = intent?.getStringExtra(EXTRA_IMAGE_PATH).orEmpty()
        val isText = intent?.getBooleanExtra(EXTRA_IS_TEXT, false) ?: false
        val cardText = intent?.getStringExtra(EXTRA_TEXT).orEmpty()
        val opacity = (intent?.getFloatExtra(EXTRA_OPACITY, 0.96f) ?: 0.96f).coerceIn(0.25f, 1.0f)
        addPinOverlay(title, imagePath, isText, cardText, opacity)
        return START_NOT_STICKY
    }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).roundToInt()

    private fun addPinOverlay(title: String, imagePath: String, isText: Boolean, cardText: String, initialOpacity: Float) {
        val windowManager = wm ?: return
        val screenWidthPx = resources.displayMetrics.widthPixels.coerceAtLeast(dp(360))
        val edgeSnapThresholdPx = dp(28)
        var widthDp = 244
        var alphaVal = initialOpacity
        var isDockedPeek = false
        var dockedRightSide = true
        var restoredX = dp(24) + (activeOverlays.size % 4) * dp(18)
        var animatedDrawable: Animatable? = null
        var gifPlaying = true

        val container = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            alpha = alphaVal
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#E6141A26"))
                cornerRadius = dp(12).toFloat()
                setStroke(dp(1), Color.parseColor("#60A5FA"))
            }
            setPadding(dp(8), dp(6), dp(8), dp(8))
        }

        val params = WindowManager.LayoutParams(
            dp(widthDp),
            WindowManager.LayoutParams.WRAP_CONTENT,
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
            } else {
                @Suppress("DEPRECATION")
                WindowManager.LayoutParams.TYPE_PHONE
            },
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = restoredX
            y = dp(120) + (activeOverlays.size % 4) * dp(24)
        }

        val fullContent = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        val peekPill = TextView(this).apply {
            text = "贴\n图"
            gravity = Gravity.CENTER
            setTextColor(Color.parseColor("#F8FAFC"))
            textSize = 11f
            visibility = View.GONE
            setPadding(dp(4), dp(14), dp(4), dp(14))
        }

        fun setDockedPeek(dock: Boolean, toRight: Boolean) {
            isDockedPeek = dock
            dockedRightSide = toRight
            if (dock) {
                fullContent.visibility = View.GONE
                peekPill.visibility = View.VISIBLE
                peekPill.text = if (toRight) "◀\n贴" else "▶\n贴"
                params.width = dp(28)
                params.x = if (toRight) screenWidthPx - dp(28) else 0
                container.setPadding(dp(2), dp(4), dp(2), dp(4))
                container.background = GradientDrawable().apply {
                    setColor(Color.parseColor("#E62563EB"))
                    cornerRadius = dp(14).toFloat()
                    setStroke(dp(1), Color.parseColor("#93C5FD"))
                }
            } else {
                peekPill.visibility = View.GONE
                fullContent.visibility = View.VISIBLE
                params.width = dp(widthDp)
                params.x = restoredX.coerceIn(dp(8), (screenWidthPx - dp(widthDp) - dp(8)).coerceAtLeast(dp(8)))
                container.setPadding(dp(8), dp(6), dp(8), dp(8))
                container.background = GradientDrawable().apply {
                    setColor(Color.parseColor("#E6141A26"))
                    cornerRadius = dp(12).toFloat()
                    setStroke(dp(1), Color.parseColor("#60A5FA"))
                }
            }
            runCatching { windowManager.updateViewLayout(container, params) }
        }

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleTv = TextView(this).apply {
            text = title.take(12)
            setTextColor(Color.parseColor("#F1F5F9"))
            textSize = 11.5f
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        fun miniBtn(label: String, onClick: () -> Unit): TextView = TextView(this).apply {
            text = label
            setTextColor(Color.parseColor("#60A5FA"))
            textSize = 12f
            setPadding(dp(5), dp(2), dp(5), dp(2))
            setOnClickListener { onClick() }
        }
        val smallerBtn = miniBtn("－") {
            widthDp = (widthDp - 36).coerceAtLeast(150)
            params.width = dp(widthDp)
            runCatching { windowManager.updateViewLayout(container, params) }
        }
        val biggerBtn = miniBtn("＋") {
            widthDp = (widthDp + 36).coerceAtMost(380)
            params.width = dp(widthDp)
            runCatching { windowManager.updateViewLayout(container, params) }
        }
        val alphaBtn = miniBtn("透") {
            alphaVal = if (alphaVal > 0.75f) 0.55f else if (alphaVal > 0.45f) 0.35f else 0.98f
            container.alpha = alphaVal
        }
        val dockBtn = miniBtn("藏") {
            restoredX = params.x
            val toRight = (params.x + dp(widthDp) / 2) >= (screenWidthPx / 2)
            setDockedPeek(true, toRight)
        }
        val cleanupAction = {
            runCatching { animatedDrawable?.stop() }
            Unit
        }
        val closeBtn = miniBtn("✕") {
            cleanupAction()
            runCatching { windowManager.removeView(container) }
            activeOverlays.removeAll { it.rootView === container }
            if (activeOverlays.isEmpty()) stopSelf()
        }.apply { setTextColor(Color.parseColor("#F87171")) }

        header.addView(titleTv)
        header.addView(smallerBtn)
        header.addView(biggerBtn)
        header.addView(alphaBtn)
        header.addView(dockBtn)

        val isAnimatedGif = !isText && imagePath.isNotBlank() && isGifFile(imagePath)
        if (isAnimatedGif) {
            val gifToggleBtn = miniBtn("⏯") {
                val anim = animatedDrawable ?: return@miniBtn
                gifPlaying = !gifPlaying
                if (gifPlaying) anim.start() else anim.stop()
            }
            header.addView(gifToggleBtn)
        }
        header.addView(closeBtn)
        fullContent.addView(header)

        if (isText || imagePath.isBlank()) {
            val tv = TextView(this).apply {
                text = cardText.ifBlank { title }
                setTextColor(Color.parseColor("#E2E8F0"))
                textSize = 13f
                setPadding(dp(4), dp(6), dp(4), dp(4))
            }
            fullContent.addView(tv)
        } else {
            val iv = ImageView(this).apply {
                adjustViewBounds = true
                scaleType = ImageView.ScaleType.FIT_CENTER
                maxHeight = dp(340)
                setPadding(0, dp(4), 0, 0)
            }
            var loadedAnim = false
            if (isAnimatedGif && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                runCatching {
                    val src = ImageDecoder.createSource(File(imagePath))
                    val drawable = ImageDecoder.decodeDrawable(src)
                    iv.setImageDrawable(drawable)
                    if (drawable is Animatable) {
                        animatedDrawable = drawable
                        drawable.start()
                        loadedAnim = true
                    }
                }
            }
            if (!loadedAnim) {
                val bmp = StudioBitmapEngine.loadBitmapFromFile(imagePath, 1080)
                iv.setImageBitmap(bmp)
            }
            fullContent.addView(iv)
        }

        container.addView(fullContent)
        container.addView(peekPill)

        // Smooth drag + magnetic screen-edge auto-hide on release + tap peek pill to expand
        var downRawX = 0f
        var downRawY = 0f
        var startX = 0
        var startY = 0
        var moved = false
        container.setOnTouchListener { _, ev ->
            when (ev.action) {
                MotionEvent.ACTION_DOWN -> {
                    downRawX = ev.rawX
                    downRawY = ev.rawY
                    startX = params.x
                    startY = params.y
                    moved = false
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = ev.rawX - downRawX
                    val dy = ev.rawY - downRawY
                    if (abs(dx) > dp(4) || abs(dy) > dp(4)) moved = true
                    params.x = startX + dx.roundToInt()
                    params.y = startY + dy.roundToInt()
                    runCatching { windowManager.updateViewLayout(container, params) }
                    true
                }
                MotionEvent.ACTION_UP -> {
                    if (isDockedPeek && !moved) {
                        setDockedPeek(false, dockedRightSide)
                        return@setOnTouchListener true
                    }
                    if (!isDockedPeek && moved) {
                        val cardW = dp(widthDp)
                        val nearLeft = params.x <= -edgeSnapThresholdPx
                        val nearRight = params.x + cardW >= screenWidthPx + edgeSnapThresholdPx
                        if (nearLeft || nearRight) {
                            restoredX = if (nearRight) screenWidthPx - cardW - dp(16) else dp(16)
                            setDockedPeek(true, nearRight)
                        }
                    }
                    true
                }
                else -> false
            }
        }

        runCatching {
            windowManager.addView(container, params)
            activeOverlays.add(OverlayRecord(container, cleanupAction))
        }
    }

    private fun removeAllOverlays() {
        mainHandler.removeCallbacksAndMessages(null)
        val windowManager = wm ?: return
        activeOverlays.forEach { rec ->
            rec.onCleanup()
            runCatching { windowManager.removeView(rec.rootView) }
        }
        activeOverlays.clear()
    }

    override fun onDestroy() {
        removeAllOverlays()
        super.onDestroy()
    }
}
