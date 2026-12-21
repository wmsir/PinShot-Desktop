package cn.fwpt.pinshot.mobile.capture

import android.app.Service
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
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
import kotlin.math.roundToInt

/**
 * Cross-app floating Pin window powered by Android WindowManager (TYPE_APPLICATION_OVERLAY).
 * Users can drag, resize (+/-), adjust opacity, toggle grayscale, or close the floating reference pin
 * while working in any other app on Android.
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
    }

    private var wm: WindowManager? = null
    private val activeViews = mutableListOf<View>()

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
        var widthDp = 240
        var alphaVal = initialOpacity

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
            x = dp(24) + (activeViews.size % 4) * dp(18)
            y = dp(120) + (activeViews.size % 4) * dp(24)
        }

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleTv = TextView(this).apply {
            text = title.take(14)
            setTextColor(Color.parseColor("#F1F5F9"))
            textSize = 11.5f
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        fun miniBtn(label: String, onClick: () -> Unit): TextView = TextView(this).apply {
            text = label
            setTextColor(Color.parseColor("#60A5FA"))
            textSize = 12f
            setPadding(dp(6), dp(2), dp(6), dp(2))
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
        val closeBtn = miniBtn("✕") {
            runCatching { windowManager.removeView(container) }
            activeViews.remove(container)
            if (activeViews.isEmpty()) stopSelf()
        }.apply { setTextColor(Color.parseColor("#F87171")) }

        header.addView(titleTv)
        header.addView(smallerBtn)
        header.addView(biggerBtn)
        header.addView(alphaBtn)
        header.addView(closeBtn)
        container.addView(header)

        if (isText || imagePath.isBlank()) {
            val tv = TextView(this).apply {
                text = cardText.ifBlank { title }
                setTextColor(Color.parseColor("#E2E8F0"))
                textSize = 13f
                setPadding(dp(4), dp(6), dp(4), dp(4))
            }
            container.addView(tv)
        } else {
            val bmp = StudioBitmapEngine.loadBitmapFromFile(imagePath, 1080)
            val iv = ImageView(this).apply {
                adjustViewBounds = true
                scaleType = ImageView.ScaleType.FIT_CENTER
                maxHeight = dp(340)
                setImageBitmap(bmp)
                setPadding(0, dp(4), 0, 0)
            }
            container.addView(iv)
        }

        // Smooth drag anywhere on the floating card
        var downRawX = 0f
        var downRawY = 0f
        var startX = 0
        var startY = 0
        container.setOnTouchListener { _, ev ->
            when (ev.action) {
                MotionEvent.ACTION_DOWN -> {
                    downRawX = ev.rawX
                    downRawY = ev.rawY
                    startX = params.x
                    startY = params.y
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    params.x = startX + (ev.rawX - downRawX).roundToInt()
                    params.y = startY + (ev.rawY - downRawY).roundToInt()
                    runCatching { windowManager.updateViewLayout(container, params) }
                    true
                }
                else -> false
            }
        }

        runCatching {
            windowManager.addView(container, params)
            activeViews.add(container)
        }
    }

    private fun removeAllOverlays() {
        val windowManager = wm ?: return
        activeViews.forEach { v -> runCatching { windowManager.removeView(v) } }
        activeViews.clear()
    }

    override fun onDestroy() {
        removeAllOverlays()
        super.onDestroy()
    }
}
