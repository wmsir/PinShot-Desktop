package cn.fwpt.pinshot.mobile.core

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.media.ExifInterface
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.FileProvider
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.chinese.ChineseTextRecognizerOptions
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.coroutines.resume
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

object StudioBitmapEngine {
    private const val MAX_DECODE_DIM = 3200

    fun parseColorSafe(hex: String, fallback: Int = Color.RED): Int {
        return runCatching {
            val clean = hex.trim()
            if (clean.equals("transparent", ignoreCase = true) || clean.isEmpty()) {
                Color.TRANSPARENT
            } else {
                Color.parseColor(if (clean.startsWith("#")) clean else "#$clean")
            }
        }.getOrDefault(fallback)
    }

    fun loadBitmapFromFile(path: String, maxDim: Int = MAX_DECODE_DIM): Bitmap? {
        val f = File(path)
        if (!f.isFile) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (max(bounds.outWidth / sample, bounds.outHeight / sample) > maxDim) {
            sample *= 2
        }
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val raw = BitmapFactory.decodeFile(path, opts) ?: return null
        val orientation = runCatching {
            ExifInterface(path).getAttributeInt(
                ExifInterface.TAG_ORIENTATION,
                ExifInterface.ORIENTATION_NORMAL
            )
        }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
        return applyExifOrientation(raw, orientation)
    }

    fun loadBitmapFromUri(context: Context, uri: Uri, maxDim: Int = MAX_DECODE_DIM): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, bounds)
        } ?: return null
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (max(bounds.outWidth / sample, bounds.outHeight / sample) > maxDim) {
            sample *= 2
        }
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val raw = context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, opts)
        } ?: return null
        val orientation = runCatching {
            context.contentResolver.openInputStream(uri)?.use {
                ExifInterface(it).getAttributeInt(
                    ExifInterface.TAG_ORIENTATION,
                    ExifInterface.ORIENTATION_NORMAL
                )
            }
        }.getOrNull() ?: ExifInterface.ORIENTATION_NORMAL
        return applyExifOrientation(raw, orientation)
    }

    private fun applyExifOrientation(src: Bitmap, orientation: Int): Bitmap {
        val m = Matrix()
        when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> m.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> m.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> m.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> m.postScale(-1f, 1f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> m.postScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> {
                m.postRotate(90f)
                m.postScale(-1f, 1f)
            }
            ExifInterface.ORIENTATION_TRANSVERSE -> {
                m.postRotate(270f)
                m.postScale(-1f, 1f)
            }
            else -> return src
        }
        val rotated = Bitmap.createBitmap(src, 0, 0, src.width, src.height, m, true)
        if (rotated !== src) src.recycle()
        return rotated
    }

    fun encodeBitmapBytes(
        bitmap: Bitmap,
        format: ExportImageFormat = ExportImageFormat.PNG,
        quality: Int = 92
    ): ByteArray {
        val bos = ByteArrayOutputStream()
        val q = quality.coerceIn(40, 100)
        val cf = when (format) {
            ExportImageFormat.PNG -> Bitmap.CompressFormat.PNG
            ExportImageFormat.JPEG -> Bitmap.CompressFormat.JPEG
            ExportImageFormat.WEBP -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Bitmap.CompressFormat.WEBP_LOSSY
            } else {
                @Suppress("DEPRECATION")
                Bitmap.CompressFormat.WEBP
            }
        }
        bitmap.compress(cf, q, bos)
        return bos.toByteArray()
    }

    fun bitmapToRgbaBytes(bitmap: Bitmap): ByteArray {
        val w = bitmap.width
        val h = bitmap.height
        val pixels = IntArray(w * h)
        bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
        val out = ByteArray(w * h * 4)
        var j = 0
        for (px in pixels) {
            out[j++] = ((px ushr 16) and 0xFF).toByte()
            out[j++] = ((px ushr 8) and 0xFF).toByte()
            out[j++] = (px and 0xFF).toByte()
            out[j++] = ((px ushr 24) and 0xFF).toByte()
        }
        return out
    }

    fun rgbaBytesToBitmap(rgba: ByteArray, width: Int, height: Int): Bitmap {
        val pixels = IntArray(width * height)
        var j = 0
        for (i in pixels.indices) {
            val r = rgba[j++].toInt() and 0xFF
            val g = rgba[j++].toInt() and 0xFF
            val b = rgba[j++].toInt() and 0xFF
            val a = rgba[j++].toInt() and 0xFF
            pixels[i] = (a shl 24) or (r shl 16) or (g shl 8) or b
        }
        return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
    }

    // =========================================================================
    // 1. 15-Tool Non-Destructive Annotation Engine (Mosaic & Blur always FREE)
    // =========================================================================
    fun renderAnnotations(base: Bitmap, annotations: List<AnnotationItem>): Bitmap {
        val out = base.copy(Bitmap.Config.ARGB_8888, true)
        if (annotations.isEmpty()) return out
        val canvas = Canvas(out)
        val w = out.width
        val h = out.height

        // First pass: spotlight masks (dim outside regions)
        val spotlights = annotations.filter { it.tool == AnnotationToolId.SPOTLIGHT }
        if (spotlights.isNotEmpty()) {
            val saveLayer = canvas.saveLayer(0f, 0f, w.toFloat(), h.toFloat(), null)
            canvas.drawColor(Color.argb(148, 8, 12, 20))
            val clearPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
            }
            for (sp in spotlights) {
                val r = normalizedRect(sp.startX, sp.startY, sp.endX, sp.endY)
                canvas.drawRoundRect(r, 12f, 12f, clearPaint)
            }
            canvas.restoreToCount(saveLayer)
            val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeWidth = 3f
                color = Color.argb(210, 255, 255, 255)
            }
            for (sp in spotlights) {
                val r = normalizedRect(sp.startX, sp.startY, sp.endX, sp.endY)
                canvas.drawRoundRect(r, 12f, 12f, borderPaint)
            }
        }

        for (ann in annotations) {
            if (ann.tool == AnnotationToolId.SPOTLIGHT || ann.tool == AnnotationToolId.SELECT) continue
            val col = parseColorSafe(ann.colorHex, Color.RED)
            when (ann.tool) {
                AnnotationToolId.MOSAIC -> applyMosaicRegion(out, ann)
                AnnotationToolId.BLUR -> applyBlurRegion(out, ann)
                AnnotationToolId.ERASER -> applySmartEraserRegion(out, ann)
                AnnotationToolId.RECT -> {
                    val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
                    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = col
                        style = if (ann.filled) Paint.Style.FILL else Paint.Style.STROKE
                        strokeWidth = max(2f, ann.strokeWidth)
                    }
                    canvas.drawRoundRect(r, 6f, 6f, p)
                }
                AnnotationToolId.ELLIPSE -> {
                    val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
                    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = col
                        style = if (ann.filled) Paint.Style.FILL else Paint.Style.STROKE
                        strokeWidth = max(2f, ann.strokeWidth)
                    }
                    canvas.drawOval(r, p)
                }
                AnnotationToolId.LINE -> {
                    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = col
                        style = Paint.Style.STROKE
                        strokeCap = Paint.Cap.ROUND
                        strokeWidth = max(2f, ann.strokeWidth)
                    }
                    canvas.drawLine(ann.startX, ann.startY, ann.endX, ann.endY, p)
                }
                AnnotationToolId.ARROW -> drawArrow(canvas, ann.startX, ann.startY, ann.endX, ann.endY, col, max(3f, ann.strokeWidth))
                AnnotationToolId.PEN -> drawStrokePath(canvas, ann.points, col, max(2f, ann.strokeWidth), 255)
                AnnotationToolId.HIGHLIGHT -> drawStrokePath(canvas, ann.points, col, max(14f, ann.strokeWidth * 3.4f), 108)
                AnnotationToolId.STEP_NUMBER -> drawStepBadge(canvas, ann.startX, ann.startY, ann.stepNumber, col, max(16f, ann.strokeWidth * 3.6f))
                AnnotationToolId.TEXT -> drawTextAnnotation(canvas, ann, col)
                AnnotationToolId.RULER -> drawRuler(canvas, ann.startX, ann.startY, ann.endX, ann.endY, col)
                AnnotationToolId.LOUPE -> drawLoupe(canvas, base, ann, col)
                else -> {}
            }
        }
        return out
    }

    private fun normalizedRect(x0: Float, y0: Float, x1: Float, y1: Float): RectF =
        RectF(min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1))

    private fun drawArrow(canvas: Canvas, x0: Float, y0: Float, x1: Float, y1: Float, color: Int, sw: Float) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            style = Paint.Style.STROKE
            strokeWidth = sw
            strokeCap = Paint.Cap.ROUND
        }
        val angle = atan2((y1 - y0).toDouble(), (x1 - x0).toDouble())
        val headLen = max(14f, sw * 3.6f)
        val bx = x1 - (headLen * 0.65f * cos(angle)).toFloat()
        val by = y1 - (headLen * 0.65f * sin(angle)).toFloat()
        canvas.drawLine(x0, y0, bx, by, paint)

        val headPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            style = Paint.Style.FILL
        }
        val path = Path().apply {
            moveTo(x1, y1)
            lineTo(
                x1 - (headLen * cos(angle - PI / 6.5)).toFloat(),
                y1 - (headLen * sin(angle - PI / 6.5)).toFloat()
            )
            lineTo(
                x1 - (headLen * cos(angle + PI / 6.5)).toFloat(),
                y1 - (headLen * sin(angle + PI / 6.5)).toFloat()
            )
            close()
        }
        canvas.drawPath(path, headPaint)
    }

    private fun drawStrokePath(canvas: Canvas, pts: List<Vec2F>, color: Int, sw: Float, alpha: Int) {
        if (pts.size < 2) return
        val path = Path().apply {
            moveTo(pts[0].x, pts[0].y)
            for (i in 1 until pts.size) {
                lineTo(pts[i].x, pts[i].y)
            }
        }
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color))
            style = Paint.Style.STROKE
            strokeWidth = sw
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        canvas.drawPath(path, paint)
    }

    private fun drawStepBadge(canvas: Canvas, cx: Float, cy: Float, num: Int, color: Int, radius: Float) {
        val shadow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = Color.argb(90, 0, 0, 0)
            style = Paint.Style.FILL
        }
        canvas.drawCircle(cx, cy + 2f, radius + 2f, shadow)
        val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            style = Paint.Style.FILL
        }
        canvas.drawCircle(cx, cy, radius, fill)
        val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = Color.WHITE
            style = Paint.Style.STROKE
            strokeWidth = 2.5f
        }
        canvas.drawCircle(cx, cy, radius, ring)
        val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = Color.WHITE
            textSize = radius * 1.15f
            typeface = Typeface.DEFAULT_BOLD
            textAlign = Paint.Align.CENTER
        }
        val fm = textPaint.fontMetrics
        val baseline = cy - (fm.ascent + fm.descent) / 2f
        canvas.drawText(num.toString(), cx, baseline, textPaint)
    }

    private fun drawTextAnnotation(canvas: Canvas, ann: AnnotationItem, color: Int) {
        val text = ann.text.trim()
        if (text.isEmpty()) return
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            textSize = ann.fontSize.coerceIn(14f, 120f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        }
        val lines = text.split('\n')
        val lineH = paint.fontSpacing
        val maxW = lines.maxOfOrNull { paint.measureText(it) } ?: 0f
        val padX = 12f
        val padY = 8f
        val bgCol = parseColorSafe(ann.backgroundColorHex, Color.TRANSPARENT)
        if (Color.alpha(bgCol) > 0) {
            val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                this.color = bgCol
                style = Paint.Style.FILL
            }
            val bgRect = RectF(
                ann.startX - padX,
                ann.startY - paint.textSize - padY,
                ann.startX + maxW + padX,
                ann.startY + (lines.size - 1) * lineH + padY * 1.4f
            )
            canvas.drawRoundRect(bgRect, 8f, 8f, bgPaint)
        }
        lines.forEachIndexed { idx, line ->
            canvas.drawText(line, ann.startX, ann.startY + idx * lineH, paint)
        }
    }

    private fun drawRuler(canvas: Canvas, x0: Float, y0: Float, x1: Float, y1: Float, color: Int) {
        val dist = hypot((x1 - x0).toDouble(), (y1 - y0).toDouble()).roundToInt()
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            strokeWidth = 3f
            style = Paint.Style.STROKE
        }
        canvas.drawLine(x0, y0, x1, y1, p)
        val ang = atan2((y1 - y0).toDouble(), (x1 - x0).toDouble()) + PI / 2.0
        val tick = 10f
        val dx = (tick * cos(ang)).toFloat()
        val dy = (tick * sin(ang)).toFloat()
        canvas.drawLine(x0 - dx, y0 - dy, x0 + dx, y0 + dy, p)
        canvas.drawLine(x1 - dx, y1 - dy, x1 + dx, y1 + dy, p)
        val label = "${dist} px"
        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = Color.WHITE
            textSize = 22f
            typeface = Typeface.DEFAULT_BOLD
            textAlign = Paint.Align.CENTER
        }
        val mx = (x0 + x1) / 2f
        val my = (y0 + y1) / 2f - 14f
        val tw = tp.measureText(label)
        val pill = RectF(mx - tw / 2f - 10f, my - 22f, mx + tw / 2f + 10f, my + 8f)
        canvas.drawRoundRect(pill, 8f, 8f, Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color })
        canvas.drawText(label, mx, my, tp)
    }

    private fun drawLoupe(canvas: Canvas, source: Bitmap, ann: AnnotationItem, borderColor: Int) {
        val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
        val radius = max(28f, min(r.width(), r.height()) / 2f)
        val cx = r.centerX()
        val cy = r.centerY()
        val srcHalf = (radius / 2.0f).roundToInt().coerceAtLeast(8)
        val sx0 = (cx.roundToInt() - srcHalf).coerceIn(0, max(0, source.width - 2))
        val sy0 = (cy.roundToInt() - srcHalf).coerceIn(0, max(0, source.height - 2))
        val sx1 = (cx.roundToInt() + srcHalf).coerceIn(sx0 + 1, source.width)
        val sy1 = (cy.roundToInt() + srcHalf).coerceIn(sy0 + 1, source.height)
        val save = canvas.save()
        val clip = Path().apply { addCircle(cx, cy, radius, Path.Direction.CW) }
        canvas.clipPath(clip)
        canvas.drawBitmap(source, Rect(sx0, sy0, sx1, sy1), RectF(cx - radius, cy - radius, cx + radius, cy + radius), Paint(Paint.FILTER_BITMAP_FLAG))
        canvas.restoreToCount(save)
        val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = borderColor
            style = Paint.Style.STROKE
            strokeWidth = 5f
        }
        canvas.drawCircle(cx, cy, radius, ring)
    }

    private fun applyMosaicRegion(target: Bitmap, ann: AnnotationItem) {
        val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
        val x0 = r.left.roundToInt().coerceIn(0, target.width - 1)
        val y0 = r.top.roundToInt().coerceIn(0, target.height - 1)
        val x1 = r.right.roundToInt().coerceIn(x0 + 1, target.width)
        val y1 = r.bottom.roundToInt().coerceIn(y0 + 1, target.height)
        val block = ann.mosaicBlockSize.coerceIn(6, 48)
        val rw = x1 - x0
        val rh = y1 - y0
        val pixels = IntArray(rw * rh)
        target.getPixels(pixels, 0, rw, x0, y0, rw, rh)
        var by = 0
        while (by < rh) {
            var bx = 0
            while (bx < rw) {
                val bw = min(block, rw - bx)
                val bh = min(block, rh - by)
                var sr = 0L; var sg = 0L; var sb = 0L; var sa = 0L
                val cnt = (bw * bh).toLong()
                for (yy in by until by + bh) {
                    val row = yy * rw
                    for (xx in bx until bx + bw) {
                        val px = pixels[row + xx]
                        sa += (px ushr 24) and 0xFF
                        sr += (px ushr 16) and 0xFF
                        sg += (px ushr 8) and 0xFF
                        sb += px and 0xFF
                    }
                }
                val avg = ((sa / cnt).toInt() shl 24) or ((sr / cnt).toInt() shl 16) or ((sg / cnt).toInt() shl 8) or (sb / cnt).toInt()
                for (yy in by until by + bh) {
                    val row = yy * rw
                    for (xx in bx until bx + bw) {
                        pixels[row + xx] = avg
                    }
                }
                bx += block
            }
            by += block
        }
        target.setPixels(pixels, 0, rw, x0, y0, rw, rh)
    }

    private fun applyBlurRegion(target: Bitmap, ann: AnnotationItem) {
        val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
        val x0 = r.left.roundToInt().coerceIn(0, target.width - 1)
        val y0 = r.top.roundToInt().coerceIn(0, target.height - 1)
        val x1 = r.right.roundToInt().coerceIn(x0 + 1, target.width)
        val y1 = r.bottom.roundToInt().coerceIn(y0 + 1, target.height)
        val rw = x1 - x0
        val rh = y1 - y0
        if (rw < 4 || rh < 4) return
        val crop = Bitmap.createBitmap(target, x0, y0, rw, rh)
        val scale = (1f / (ann.blurRadius.coerceIn(4, 24) / 2.2f)).coerceIn(0.08f, 0.35f)
        val sw = max(2, (rw * scale).roundToInt())
        val sh = max(2, (rh * scale).roundToInt())
        val small = Bitmap.createScaledBitmap(crop, sw, sh, true)
        val blurred = Bitmap.createScaledBitmap(small, rw, rh, true)
        Canvas(target).drawBitmap(blurred, x0.toFloat(), y0.toFloat(), Paint(Paint.FILTER_BITMAP_FLAG))
        crop.recycle(); small.recycle(); blurred.recycle()
    }

    private fun applySmartEraserRegion(target: Bitmap, ann: AnnotationItem) {
        val r = normalizedRect(ann.startX, ann.startY, ann.endX, ann.endY)
        val x0 = r.left.roundToInt().coerceIn(0, target.width - 1)
        val y0 = r.top.roundToInt().coerceIn(0, target.height - 1)
        val x1 = r.right.roundToInt().coerceIn(x0 + 1, target.width)
        val y1 = r.bottom.roundToInt().coerceIn(y0 + 1, target.height)
        val samples = mutableListOf<Int>()
        for (x in x0 until x1 step max(1, (x1 - x0) / 12)) {
            if (y0 > 0) samples.add(target.getPixel(x, y0 - 1))
            if (y1 < target.height) samples.add(target.getPixel(x, min(target.height - 1, y1)))
        }
        for (y in y0 until y1 step max(1, (y1 - y0) / 12)) {
            if (x0 > 0) samples.add(target.getPixel(x0 - 1, y))
            if (x1 < target.width) samples.add(target.getPixel(min(target.width - 1, x1), y))
        }
        val fillCol = if (samples.isEmpty()) Color.WHITE else {
            val ar = samples.map { Color.red(it) }.average().roundToInt()
            val ag = samples.map { Color.green(it) }.average().roundToInt()
            val ab = samples.map { Color.blue(it) }.average().roundToInt()
            Color.rgb(ar, ag, ab)
        }
        Canvas(target).drawRect(x0.toFloat(), y0.toFloat(), x1.toFloat(), y1.toFloat(), Paint().apply { color = fillCol })
    }

    // =========================================================================
    // 2. Beautifier (6 Presets + Auto Edge Gradient + Window Chrome + Watermark)
    // =========================================================================
    fun renderBeautify(source: Bitmap, config: BeautifyConfig): Bitmap {
        if (!config.enabled && !config.watermark.enabled) {
            return source.copy(Bitmap.Config.ARGB_8888, false)
        }
        val pad = if (config.enabled) config.paddingPx.coerceIn(0, 240) else 0
        val chromeH = if (config.enabled && config.showWindowChrome) 42 else 0
        val cardW = source.width
        val cardH = source.height + chromeH
        var canvasW = cardW + pad * 2
        var canvasH = cardH + pad * 2
        val ratio = config.aspectRatio.ratio
        if (config.enabled && ratio != null && ratio > 0f) {
            val cur = canvasW.toFloat() / canvasH.toFloat()
            if (cur < ratio) {
                canvasW = (canvasH * ratio).roundToInt()
            } else {
                canvasH = (canvasW / ratio).roundToInt()
            }
        }
        val out = Bitmap.createBitmap(canvasW, canvasH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)

        if (config.enabled) {
            val (cStart, cEnd) = if (config.autoEdgeGradient) {
                sampleAutoEdgeColors(source)
            } else {
                parseColorSafe(config.gradientStart, Color.parseColor("#38BDF8")) to
                    parseColorSafe(config.gradientEnd, Color.parseColor("#2563EB"))
            }
            val rad = Math.toRadians(config.angleDeg.toDouble())
            val dx = (cos(rad) * canvasW).toFloat()
            val dy = (sin(rad) * canvasH).toFloat()
            val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                shader = LinearGradient(0f, 0f, dx, dy, cStart, cEnd, Shader.TileMode.CLAMP)
            }
            canvas.drawRect(0f, 0f, canvasW.toFloat(), canvasH.toFloat(), bgPaint)
        }

        val left = (canvasW - cardW) / 2f
        val top = (canvasH - cardH) / 2f
        val cardRect = RectF(left, top, left + cardW, top + cardH)
        val radius = if (config.enabled) config.cornerRadiusPx.toFloat().coerceIn(0f, 64f) else 0f

        if (config.enabled && config.shadowBlurPx > 0) {
            val shPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = Color.argb(95, 10, 14, 24)
                setShadowLayer(config.shadowBlurPx.toFloat(), 0f, config.shadowBlurPx * 0.45f, Color.argb(120, 0, 0, 0))
            }
            canvas.drawRoundRect(cardRect, radius, radius, shPaint)
        }

        val save = canvas.save()
        val clipPath = Path().apply { addRoundRect(cardRect, radius, radius, Path.Direction.CW) }
        canvas.clipPath(clipPath)
        if (chromeH > 0) {
            val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#1E293B") }
            canvas.drawRect(left, top, left + cardW, top + chromeH, barPaint)
            val dots = listOf("#EF4444", "#F59E0B", "#22C55E")
            dots.forEachIndexed { idx, hex ->
                canvas.drawCircle(
                    left + 20f + idx * 20f,
                    top + chromeH / 2f,
                    6.5f,
                    Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor(hex) }
                )
            }
        }
        canvas.drawBitmap(source, left, top + chromeH, Paint(Paint.FILTER_BITMAP_FLAG))
        canvas.restoreToCount(save)

        if (config.watermark.enabled) {
            drawWatermark(canvas, canvasW, canvasH, config.watermark)
        }
        return out
    }

    private fun sampleAutoEdgeColors(bmp: Bitmap): Pair<Int, Int> {
        val c1 = bmp.getPixel(min(8, bmp.width - 1), min(8, bmp.height - 1))
        val c2 = bmp.getPixel(max(0, bmp.width - 9), max(0, bmp.height - 9))
        return c1 to c2
    }

    private fun drawWatermark(canvas: Canvas, w: Int, h: Int, wm: WatermarkConfig) {
        val ts = if (wm.includeTimestamp) {
            SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.getDefault()).format(Date())
        } else {
            ""
        }
        val label = listOf(wm.text.trim(), ts).filter { it.isNotEmpty() }.joinToString(" · ")
        if (label.isEmpty()) return
        val alpha = (wm.opacity.coerceIn(0.05f, 0.9f) * 255).roundToInt()
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(alpha, 255, 255, 255)
            textSize = wm.fontSizePx.coerceIn(14f, 64f)
            typeface = Typeface.DEFAULT_BOLD
            setShadowLayer(4f, 1f, 1f, Color.argb(alpha / 2, 0, 0, 0))
        }
        when (wm.position) {
            "bottom_right" -> {
                paint.textAlign = Paint.Align.RIGHT
                canvas.drawText(label, w - 28f, h - 28f, paint)
            }
            "center" -> {
                paint.textAlign = Paint.Align.CENTER
                canvas.save()
                canvas.rotate(-22f, w / 2f, h / 2f)
                canvas.drawText(label, w / 2f, h / 2f, paint)
                canvas.restore()
            }
            else -> {
                val tw = paint.measureText(label) + 120f
                val stepY = paint.textSize * 5.2f
                canvas.save()
                canvas.rotate(-24f, w / 2f, h / 2f)
                var y = -h * 0.5f
                while (y < h * 1.5f) {
                    var x = -w * 0.5f
                    while (x < w * 1.5f) {
                        canvas.drawText(label, x, y, paint)
                        x += tw
                    }
                    y += stepY
                }
                canvas.restore()
            }
        }
    }

    // =========================================================================
    // 3. Non-Destructive Photo Editor (12 Filters + 11 Sliders + Crop/Rotate/Flip)
    // =========================================================================
    fun cropRotateFlip(
        source: Bitmap,
        crop: NormalizedCropRect,
        rotateDeg: Int,
        flipH: Boolean,
        flipV: Boolean
    ): Bitmap {
        val m = Matrix()
        val rot = ((rotateDeg % 360) + 360) % 360
        if (rot != 0) m.postRotate(rot.toFloat())
        if (flipH || flipV) m.postScale(if (flipH) -1f else 1f, if (flipV) -1f else 1f)
        val transformed = if (rot != 0 || flipH || flipV) {
            Bitmap.createBitmap(source, 0, 0, source.width, source.height, m, true)
        } else {
            source
        }
        val cx = (crop.x.coerceIn(0f, 0.95f) * transformed.width).roundToInt()
        val cy = (crop.y.coerceIn(0f, 0.95f) * transformed.height).roundToInt()
        val cw = (crop.w.coerceIn(0.05f, 1f - crop.x) * transformed.width).roundToInt().coerceIn(2, transformed.width - cx)
        val ch = (crop.h.coerceIn(0.05f, 1f - crop.y) * transformed.height).roundToInt().coerceIn(2, transformed.height - cy)
        val cropped = Bitmap.createBitmap(transformed, cx, cy, cw, ch)
        if (transformed !== source && transformed !== cropped) transformed.recycle()
        return cropped
    }

    fun applyPhotoAdjustments(source: Bitmap, adj: PhotoAdjustments): Bitmap {
        val w = source.width
        val h = source.height
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)

        val cm = ColorMatrix()
        // Exposure & Brightness & Shadows/Highlights lift
        val expScale = Math.pow(2.0, (adj.exposure / 100.0) * 1.1).toFloat()
        val contrastScale = (1f + adj.contrast / 100f).coerceIn(0.2f, 2.2f)
        val brightOffset = adj.brightness * 1.4f + adj.shadows * 0.45f + adj.highlights * 0.25f
        val cOffset = 128f * (1f - contrastScale) + brightOffset
        val scale = expScale * contrastScale

        // Temperature & Tint channel multipliers
        val tempR = 1f + (adj.temperature / 100f) * 0.18f
        val tempB = 1f - (adj.temperature / 100f) * 0.18f
        val tintG = 1f + (adj.tint / 100f) * 0.14f

        val toneMatrix = ColorMatrix(
            floatArrayOf(
                scale * tempR, 0f, 0f, 0f, cOffset,
                0f, scale * tintG, 0f, 0f, cOffset,
                0f, 0f, scale * tempB, 0f, cOffset,
                0f, 0f, 0f, 1f, 0f
            )
        )
        cm.postConcat(toneMatrix)

        // Saturation & Grayscale
        val sat = if (adj.grayscale > 0.01f) {
            (1f - adj.grayscale).coerceIn(0f, 1f)
        } else {
            (1f + adj.saturation / 100f).coerceIn(0f, 2.2f)
        }
        val satMatrix = ColorMatrix().apply { setSaturation(sat) }
        cm.postConcat(satMatrix)

        // Sepia blend
        if (adj.sepia > 0.01f) {
            val s = adj.sepia.coerceIn(0f, 1f)
            val inv = 1f - s
            val sep = ColorMatrix(
                floatArrayOf(
                    inv + s * 0.393f, s * 0.769f, s * 0.189f, 0f, 0f,
                    s * 0.349f, inv + s * 0.686f, s * 0.168f, 0f, 0f,
                    s * 0.272f, s * 0.534f, inv + s * 0.131f, 0f, 0f,
                    0f, 0f, 0f, 1f, 0f
                )
            )
            cm.postConcat(sep)
        }

        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
            colorFilter = ColorMatrixColorFilter(cm)
        }
        canvas.drawBitmap(source, 0f, 0f, paint)

        // Blur (smooth downsample + upsample)
        if (adj.blur >= 0.5f) {
            val factor = (1f / (1f + adj.blur * 0.45f)).coerceIn(0.08f, 0.7f)
            val sw = max(4, (w * factor).roundToInt())
            val sh = max(4, (h * factor).roundToInt())
            val small = Bitmap.createScaledBitmap(out, sw, sh, true)
            val up = Bitmap.createScaledBitmap(small, w, h, true)
            canvas.drawBitmap(up, 0f, 0f, Paint(Paint.FILTER_BITMAP_FLAG))
            small.recycle(); up.recycle()
        }

        // Vignette overlay
        if (adj.vignette > 1f) {
            val alpha = ((adj.vignette / 100f) * 190f).roundToInt().coerceIn(0, 210)
            val radius = hypot(w / 2.0, h / 2.0).toFloat()
            val vigPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                shader = RadialGradient(
                    w / 2f, h / 2f, radius,
                    intArrayOf(Color.TRANSPARENT, Color.TRANSPARENT, Color.argb(alpha, 0, 0, 0)),
                    floatArrayOf(0f, 0.52f, 1f),
                    Shader.TileMode.CLAMP
                )
            }
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), vigPaint)
        }

        return out
    }

    // =========================================================================
    // 4. Multi-Image Stitch, Scroll Stitch & SOP Long Image
    // =========================================================================
    fun stitchBitmaps(
        bitmaps: List<Bitmap>,
        direction: String = "vertical", // vertical, horizontal, grid2
        gapPx: Int = 12,
        bgColorHex: String = "#0F172A"
    ): Bitmap? {
        if (bitmaps.isEmpty()) return null
        val bg = parseColorSafe(bgColorHex, Color.parseColor("#0F172A"))
        val gap = gapPx.coerceIn(0, 120)
        return when (direction) {
            "horizontal" -> {
                val targetH = bitmaps.maxOf { it.height }.coerceAtMost(2400)
                val scaled = bitmaps.map { b ->
                    val w = max(1, (b.width.toFloat() * targetH / b.height).roundToInt())
                    Bitmap.createScaledBitmap(b, w, targetH, true)
                }
                val totalW = scaled.sumOf { it.width } + gap * (scaled.size - 1)
                val out = Bitmap.createBitmap(totalW.coerceAtMost(12000), targetH, Bitmap.Config.ARGB_8888)
                val c = Canvas(out)
                c.drawColor(bg)
                var x = 0f
                for (s in scaled) {
                    c.drawBitmap(s, x, 0f, null)
                    x += s.width + gap
                    if (s !in bitmaps) s.recycle()
                }
                out
            }
            "grid2" -> {
                val colW = bitmaps.maxOf { it.width }.coerceAtMost(1200)
                val scaled = bitmaps.map { b ->
                    val h = max(1, (b.height.toFloat() * colW / b.width).roundToInt())
                    Bitmap.createScaledBitmap(b, colW, h, true)
                }
                val rows = scaled.chunked(2)
                val totalW = colW * 2 + gap
                val totalH = rows.sumOf { row -> row.maxOf { it.height } } + gap * (rows.size - 1)
                val out = Bitmap.createBitmap(totalW, totalH.coerceAtMost(14000), Bitmap.Config.ARGB_8888)
                val c = Canvas(out)
                c.drawColor(bg)
                var y = 0f
                for (row in rows) {
                    val rh = row.maxOf { it.height }
                    row.forEachIndexed { colIdx, bmp ->
                        c.drawBitmap(bmp, colIdx * (colW + gap).toFloat(), y, null)
                        if (bmp !in bitmaps) bmp.recycle()
                    }
                    y += rh + gap
                }
                out
            }
            else -> {
                val targetW = bitmaps.maxOf { it.width }.coerceAtMost(1800)
                val scaled = bitmaps.map { b ->
                    val h = max(1, (b.height.toFloat() * targetW / b.width).roundToInt())
                    Bitmap.createScaledBitmap(b, targetW, h, true)
                }
                val totalH = scaled.sumOf { it.height } + gap * (scaled.size - 1)
                val out = Bitmap.createBitmap(targetW, totalH.coerceAtMost(16000), Bitmap.Config.ARGB_8888)
                val c = Canvas(out)
                c.drawColor(bg)
                var y = 0f
                for (s in scaled) {
                    c.drawBitmap(s, 0f, y, null)
                    y += s.height + gap
                    if (s !in bitmaps) s.recycle()
                }
                out
            }
        }
    }

    fun stitchScrollBitmaps(rawFrames: List<Bitmap>): Result<Bitmap> = runCatching {
        if (rawFrames.isEmpty()) error("请至少选择 2 张连续滚动截图")
        if (rawFrames.size == 1) return@runCatching rawFrames[0].copy(Bitmap.Config.ARGB_8888, false)
        val normW = rawFrames[0].width.coerceAtMost(1280)
        val normH = (rawFrames[0].height.toFloat() * normW / rawFrames[0].width).roundToInt().coerceAtLeast(64)
        val normalized = rawFrames.map { b ->
            if (b.width == normW && b.height == normH) b else Bitmap.createScaledBitmap(b, normW, normH, true)
        }
        val rgbaList = normalized.map { bitmapToRgbaBytes(it) }
        val accepted = mutableListOf(rgbaList[0] to 0)
        var stickyH = 0
        var stickyF = 0
        for (i in 1 until rgbaList.size) {
            val res = ScrollStitchCore.analyzeScrollFrame(rgbaList[i - 1], rgbaList[i], normW, normH)
            if (res.statusCode == ScrollStitchCore.STATUS_MATCHED && res.deltaY > 0) {
                stickyH = max(stickyH, res.stickyHeaderPx)
                stickyF = max(stickyF, res.stickyFooterPx)
                accepted.add(rgbaList[i] to res.deltaY)
            } else {
                // Fallback overlap estimate when user skipped far between frames
                accepted.add(rgbaList[i] to (normH * 0.72f).roundToInt())
            }
        }
        normalized.forEach { if (it !in rawFrames) it.recycle() }
        val (composed, w, h) = ScrollStitchCore.composeScrollRgba(accepted, normW, normH, stickyH, stickyF).getOrThrow()
        rgbaBytesToBitmap(composed, w, h)
    }

    fun renderSopLongImage(title: String, subtitle: String, steps: List<Pair<SopStepItem, Bitmap>>): Bitmap? {
        if (steps.isEmpty()) return null
        val pageW = 1080
        val pad = 40
        val contentW = pageW - pad * 2
        val headerH = 148
        val scaled = steps.map { (st, bmp) ->
            val h = max(80, (bmp.height.toFloat() * contentW / bmp.width).roundToInt())
            st to Bitmap.createScaledBitmap(bmp, contentW, h, true)
        }
        val totalH = (headerH + scaled.sumOf { 96 + it.second.height + 32 } + 64).coerceAtMost(16000)
        val out = Bitmap.createBitmap(pageW, totalH, Bitmap.Config.ARGB_8888)
        val c = Canvas(out)
        c.drawColor(Color.parseColor("#0B0E14"))

        val titleP = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 40f
            typeface = Typeface.DEFAULT_BOLD
        }
        val subP = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#94A3B8")
            textSize = 24f
        }
        c.drawText(title.ifBlank { "瞬贴 PinShot 图文操作手册" }, pad.toFloat(), 66f, titleP)
        c.drawText(subtitle.ifBlank { "共 ${steps.size} 个步骤" }, pad.toFloat(), 110f, subP)

        var y = headerH.toFloat()
        val cardBg = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#141A26") }
        val stepTitleP = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#60A5FA")
            textSize = 28f
            typeface = Typeface.DEFAULT_BOLD
        }
        val noteP = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#CBD5E1")
            textSize = 22f
        }
        for ((st, bmp) in scaled) {
            if (y + bmp.height + 90 > totalH) {
                bmp.recycle()
                break
            }
            c.drawRoundRect(RectF(pad - 12f, y, pageW - pad + 12f, y + 84f + bmp.height + 16f), 16f, 16f, cardBg)
            c.drawText("步骤 ${st.stepNumber}：${st.title}", pad.toFloat(), y + 38f, stepTitleP)
            if (st.note.isNotBlank()) {
                c.drawText(st.note.take(52), pad.toFloat(), y + 70f, noteP)
            }
            c.drawBitmap(bmp, pad.toFloat(), y + 86f, null)
            y += 96f + bmp.height + 32f
            bmp.recycle()
        }
        return out
    }

    // =========================================================================
    // 5. Pixel Color Picker, Offline ZXing QR & Offline ML Kit Chinese OCR
    // =========================================================================
    fun samplePixelColor(bitmap: Bitmap, normX: Float, normY: Float): ColorToolkit.ColorInfo {
        val x = (normX.coerceIn(0f, 1f) * (bitmap.width - 1)).roundToInt()
        val y = (normY.coerceIn(0f, 1f) * (bitmap.height - 1)).roundToInt()
        val px = bitmap.getPixel(x, y)
        return ColorToolkit.analyze(Color.red(px), Color.green(px), Color.blue(px))
    }

    fun scanQrFromBitmap(bitmap: Bitmap): List<QrDecodedItem> {
        val scaled = if (max(bitmap.width, bitmap.height) > 1600) {
            val factor = 1600f / max(bitmap.width, bitmap.height)
            Bitmap.createScaledBitmap(bitmap, max(1, (bitmap.width * factor).roundToInt()), max(1, (bitmap.height * factor).roundToInt()), true)
        } else {
            bitmap
        }
        val w = scaled.width
        val h = scaled.height
        val pixels = IntArray(w * h)
        scaled.getPixels(pixels, 0, w, 0, 0, w, h)
        if (scaled !== bitmap) scaled.recycle()

        val source = RGBLuminanceSource(w, h, pixels)
        val hints = mapOf(
            DecodeHintType.TRY_HARDER to true,
            DecodeHintType.POSSIBLE_FORMATS to listOf(
                BarcodeFormat.QR_CODE,
                BarcodeFormat.DATA_MATRIX,
                BarcodeFormat.AZTEC,
                BarcodeFormat.PDF_417,
                BarcodeFormat.EAN_13,
                BarcodeFormat.EAN_8,
                BarcodeFormat.CODE_128,
                BarcodeFormat.CODE_39,
                BarcodeFormat.UPC_A
            )
        )
        val reader = MultiFormatReader().apply { setHints(hints) }
        val result = runCatching { reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))) }
            .recoverCatching { reader.decodeWithState(BinaryBitmap(GlobalHistogramBinarizer(source))) }
            .getOrNull() ?: return emptyList()
        val label = when (result.barcodeFormat) {
            BarcodeFormat.QR_CODE -> "QR 二维码"
            BarcodeFormat.CODE_128 -> "Code 128 条码"
            BarcodeFormat.EAN_13 -> "EAN-13 商品码"
            else -> result.barcodeFormat.name
        }
        return listOf(QrPayloadParser.parseQrPayload(result.text ?: "", label))
    }

    suspend fun recognizeOcrOffline(bitmap: Bitmap): Result<OcrResultData> = withContext(Dispatchers.Default) {
        val started = System.currentTimeMillis()
        runCatching {
            val recognizer = TextRecognition.getClient(ChineseTextRecognizerOptions.Builder().build())
            val input = InputImage.fromBitmap(bitmap, 0)
            val visionText = suspendCancellableCoroutine { cont ->
                recognizer.process(input)
                    .addOnSuccessListener { res ->
                        if (cont.isActive) cont.resume(res)
                    }
                    .addOnFailureListener { err ->
                        if (cont.isActive) cont.cancel(err)
                    }
            }
            val blocks = mutableListOf<OcrTextBlock>()
            var idx = 0
            for (tb in visionText.textBlocks) {
                for (line in tb.lines) {
                    val txt = line.text.trim()
                    val box = line.boundingBox ?: tb.boundingBox ?: Rect(0, 0, bitmap.width, 24)
                    if (txt.isNotEmpty()) {
                        blocks.add(
                            OcrTextBlock(
                                id = "ocr_${idx++}",
                                text = txt,
                                bounds = RectAreaInt(
                                    x = box.left.coerceAtLeast(0),
                                    y = box.top.coerceAtLeast(0),
                                    width = box.width().coerceAtLeast(8),
                                    height = box.height().coerceAtLeast(8)
                                ),
                                confidence = line.confidence ?: 0.94f
                            )
                        )
                    }
                }
            }
            recognizer.close()
            val fullText = blocks.joinToString("\n") { it.text }
            OcrResultData(
                sourceWidth = bitmap.width,
                sourceHeight = bitmap.height,
                fullText = fullText,
                blocks = blocks,
                elapsedMs = System.currentTimeMillis() - started,
                engineName = "端侧离线中英识字引擎"
            )
        }
    }

    // =========================================================================
    // 6. Video Studio: Frame Extract (Cover / SOP) & Video-to-GIF89a
    // =========================================================================
    fun extractVideoFrames(
        context: Context,
        videoUri: Uri,
        startMs: Long = 0L,
        endMs: Long = 5000L,
        frameCount: Int = 10,
        maxWidth: Int = 480
    ): Result<List<Bitmap>> = runCatching {
        val mmr = MediaMetadataRetriever()
        try {
            mmr.setDataSource(context, videoUri)
            val durMs = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 5000L
            val safeStart = startMs.coerceIn(0L, max(0L, durMs - 100L))
            val safeEnd = endMs.coerceIn(safeStart + 200L, max(safeStart + 200L, durMs))
            val cnt = frameCount.coerceIn(1, 45)
            val step = if (cnt <= 1) 0L else (safeEnd - safeStart) / (cnt - 1)
            buildList {
                for (i in 0 until cnt) {
                    val tUs = (safeStart + step * i) * 1000L
                    val frame = mmr.getFrameAtTime(tUs, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                        ?: mmr.getFrameAtTime(tUs, MediaMetadataRetriever.OPTION_CLOSEST)
                    if (frame != null) {
                        val scaled = if (frame.width > maxWidth) {
                            val h = max(2, (frame.height.toFloat() * maxWidth / frame.width).roundToInt())
                            Bitmap.createScaledBitmap(frame, maxWidth, h, true).also {
                                if (it !== frame) frame.recycle()
                            }
                        } else {
                            frame
                        }
                        add(scaled)
                    }
                }
            }
        } finally {
            runCatching { mmr.release() }
        }
    }

    fun convertVideoSegmentToGif(
        context: Context,
        videoUri: Uri,
        startMs: Long,
        endMs: Long,
        fps: Int = 8,
        maxWidth: Int = 400
    ): Result<ByteArray> = runCatching {
        val clampedFps = fps.coerceIn(4, 15)
        val durSec = ((endMs - startMs).coerceIn(500L, 12_000L)) / 1000.0
        val count = (durSec * clampedFps).roundToInt().coerceIn(4, 48)
        val frames = extractVideoFrames(context, videoUri, startMs, endMs, count, maxWidth).getOrThrow()
        if (frames.isEmpty()) error("未能从视频中提取到有效帧")
        val w = frames[0].width
        val h = frames[0].height
        val rgbaFrames = frames.map { bmp ->
            val norm = if (bmp.width == w && bmp.height == h) bmp else Bitmap.createScaledBitmap(bmp, w, h, true)
            val rgba = bitmapToRgbaBytes(norm)
            if (norm !== bmp) norm.recycle()
            bmp.recycle()
            rgba
        }
        Gif89aEncoder.encodeGif89a(rgbaFrames, w, h, clampedFps).getOrThrow()
    }

    // =========================================================================
    // 7. Save to Gallery / Downloads & System Share Sheet
    // =========================================================================
    fun saveImageToGallery(
        context: Context,
        bytes: ByteArray,
        displayName: String,
        mimeType: String
    ): Result<Uri> = runCatching {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
                put(MediaStore.Images.Media.MIME_TYPE, mimeType)
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/PinShot")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: error("创建系统相册条目失败")
            resolver.openOutputStream(uri)?.use { it.write(bytes) } ?: error("写入系统相册失败")
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            uri
        } else {
            val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_PICTURES), "PinShot").apply { mkdirs() }
            val file = File(dir, displayName)
            FileOutputStream(file).use { it.write(bytes) }
            FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        }
    }

    fun saveFileToDownloads(
        context: Context,
        bytes: ByteArray,
        displayName: String,
        mimeType: String
    ): Result<String> = runCatching {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, displayName)
                put(MediaStore.Downloads.MIME_TYPE, mimeType)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/PinShot")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: error("创建下载目录条目失败")
            resolver.openOutputStream(uri)?.use { it.write(bytes) } ?: error("写入下载文件失败")
            values.clear()
            values.put(MediaStore.Downloads.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            "Downloads/PinShot/$displayName"
        } else {
            val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "PinShot").apply { mkdirs() }
            val file = File(dir, displayName)
            FileOutputStream(file).use { it.write(bytes) }
            file.absolutePath
        }
    }

    fun shareFile(context: Context, file: File, mimeType: String, chooserTitle: String = "分享作品"): Result<Unit> =
        runCatching {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
            val intent = Intent(Intent.ACTION_SEND).apply {
                type = mimeType
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(intent, chooserTitle).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(chooser)
        }
}
