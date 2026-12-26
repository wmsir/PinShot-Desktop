package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.provider.ContactsContract
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import jcifs.smb.SmbFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Credentials
import okhttp3.FormBody
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import org.w3c.dom.Element
import org.xml.sax.InputSource
import java.io.BufferedReader
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStreamReader
import java.io.StringReader
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * Android native bridge for PinShot Document Scanner, High-Precision OCR/Table,
 * PDF/Office Format Converter, and Cloud Drive Document Library.
 */
object AndroidDocHubBridge {

    private const val PREFS_NAME = "pinshot_doc_scanner_hub"
    private const val KEY_SCANNED_DOCS = "scanned_docs_v1"
    private const val KEY_CONVERTED_FILES = "converted_files_v1"
    private const val KEY_DOC_CLOUD_SOURCES = "doc_cloud_sources_v1"
    private const val MAX_STORED_RECORDS = 120
    private const val MAX_PROPFIND_XML_BYTES = 8 * 1024 * 1024
    private const val MAX_CLOUD_DOWNLOAD_BYTES = 80L * 1024L * 1024L

    private val HTTP_SCHEME_PREFIX_RE = Regex("""^https?://[^/]+""", RegexOption.IGNORE_CASE)
    private val ALIYUN_DRIVE_ID_CACHE = ConcurrentHashMap<String, String>()
    private val ALIYUN_FOLDER_ID_CACHE = ConcurrentHashMap<String, String>()

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .callTimeout(90, TimeUnit.SECONDS)
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    // =========================================================================
    // 1. Document Auto-Quad Detection, Perspective Warp, Filters & ID Card A4
    // =========================================================================

    fun autoDetectQuad(bitmap: Bitmap): ScanQuad {
        val maxSide = 320
        val work = if (max(bitmap.width, bitmap.height) > maxSide) {
            val scale = maxSide.toFloat() / max(bitmap.width, bitmap.height).toFloat()
            Bitmap.createScaledBitmap(
                bitmap,
                max(8, (bitmap.width * scale).roundToInt()),
                max(8, (bitmap.height * scale).roundToInt()),
                true
            )
        } else {
            bitmap
        }
        return try {
            val rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
            DocScannerAlgorithms.detectDocumentQuadRgba(rgba, work.width, work.height)
        } finally {
            if (work !== bitmap) work.recycle()
        }
    }

    private fun isFullQuad(q: ScanQuad): Boolean {
        val eps = 0.008f
        return abs(q.tl.x) < eps && abs(q.tl.y) < eps &&
            abs(q.tr.x - 1f) < eps && abs(q.tr.y) < eps &&
            abs(q.br.x - 1f) < eps && abs(q.br.y - 1f) < eps &&
            abs(q.bl.x) < eps && abs(q.bl.y - 1f) < eps
    }

    fun warpAndEnhancePage(
        source: Bitmap,
        quad: ScanQuad,
        filter: ScanEnhanceFilter,
        rotationDeg: Int = 0,
        watermarkText: String = "",
        signatureStrokes: List<List<NormPoint>> = emptyList(),
        maxEdge: Int = 1800
    ): Bitmap {
        val safeMax = maxEdge.coerceIn(256, 3200)
        val (targetW, targetH) = DocScannerAlgorithms.computeTargetDimensions(
            source.width,
            source.height,
            quad,
            safeMax
        )

        var workingRgba: ByteArray
        val outW: Int
        val outH: Int
        if (isFullQuad(quad)) {
            val scaled = if (max(source.width, source.height) > safeMax) {
                Bitmap.createScaledBitmap(source, targetW, targetH, true)
            } else {
                source
            }
            outW = scaled.width
            outH = scaled.height
            workingRgba = StudioBitmapEngine.bitmapToRgbaBytes(scaled)
            if (scaled !== source) scaled.recycle()
        } else {
            // Downscale extreme camera photos slightly before CPU perspective warp to stay smooth
            val preCap = max(safeMax, 2200)
            val preBmp = if (max(source.width, source.height) > preCap) {
                val s = preCap.toFloat() / max(source.width, source.height).toFloat()
                Bitmap.createScaledBitmap(
                    source,
                    max(8, (source.width * s).roundToInt()),
                    max(8, (source.height * s).roundToInt()),
                    true
                )
            } else {
                source
            }
            val srcRgba = StudioBitmapEngine.bitmapToRgbaBytes(preBmp)
            val pw = preBmp.width
            val ph = preBmp.height
            if (preBmp !== source) preBmp.recycle()
            workingRgba = DocScannerAlgorithms.perspectiveWarpRgba(srcRgba, pw, ph, quad, targetW, targetH)
            outW = targetW
            outH = targetH
        }

        if (filter != ScanEnhanceFilter.ORIGINAL) {
            workingRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(workingRgba, outW, outH, filter)
        }

        var result = StudioBitmapEngine.rgbaBytesToBitmap(workingRgba, outW, outH)

        val normRot = ((rotationDeg % 360) + 360) % 360
        if (normRot != 0) {
            val m = Matrix().apply { postRotate(normRot.toFloat()) }
            val rotated = Bitmap.createBitmap(result, 0, 0, result.width, result.height, m, true)
            if (rotated !== result) result.recycle()
            result = rotated
        }

        if (signatureStrokes.isNotEmpty() || watermarkText.isNotBlank()) {
            val mutable = if (result.isMutable) result else {
                result.copy(Bitmap.Config.ARGB_8888, true).also { result.recycle() }
            }
            val canvas = Canvas(mutable)
            if (signatureStrokes.isNotEmpty()) {
                drawSignatureStrokes(canvas, mutable.width, mutable.height, signatureStrokes)
            }
            if (watermarkText.isNotBlank()) {
                drawDocumentWatermark(canvas, mutable.width, mutable.height, watermarkText)
            }
            result = mutable
        }

        return result
    }

    private fun drawSignatureStrokes(
        canvas: Canvas,
        width: Int,
        height: Int,
        strokes: List<List<NormPoint>>
    ) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#0F172A")
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            strokeWidth = max(3f, min(width, height) * 0.0055f)
        }
        val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = paint.color
            style = Paint.Style.FILL
        }
        for (stroke in strokes) {
            if (stroke.isEmpty()) continue
            if (stroke.size == 1) {
                val p = stroke[0]
                canvas.drawCircle(
                    p.x.coerceIn(0f, 1f) * width,
                    p.y.coerceIn(0f, 1f) * height,
                    paint.strokeWidth * 0.6f,
                    dotPaint
                )
                continue
            }
            val path = Path()
            val first = stroke[0]
            path.moveTo(first.x.coerceIn(0f, 1f) * width, first.y.coerceIn(0f, 1f) * height)
            for (i in 1 until stroke.size) {
                val p = stroke[i]
                path.lineTo(p.x.coerceIn(0f, 1f) * width, p.y.coerceIn(0f, 1f) * height)
            }
            canvas.drawPath(path, paint)
        }
    }

    private fun drawDocumentWatermark(canvas: Canvas, width: Int, height: Int, watermarkText: String) {
        val label = watermarkText.trim()
        if (label.isEmpty()) return
        val fontSize = (min(width, height) / 28f).coerceIn(18f, 52f)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(66, 71, 85, 105)
            textSize = fontSize
            typeface = Typeface.DEFAULT_BOLD
        }
        val stepX = max(260f, paint.measureText(label) + 120f)
        val stepY = max(170f, fontSize * 4.5f)
        canvas.save()
        canvas.rotate(-26f, width * 0.5f, height * 0.5f)
        var y = -height * 0.35f
        while (y < height * 1.35f) {
            var x = -width * 0.35f
            while (x < width * 1.35f) {
                canvas.drawText(label, x, y, paint)
                x += stepX
            }
            y += stepY
        }
        canvas.restore()
    }

    fun composeIdCardA4(
        front: Bitmap,
        back: Bitmap?,
        template: IdCardTemplate,
        watermarkText: String = ""
    ): Bitmap {
        val pageW = 1240 // 210mm @ 150 DPI
        val pageH = 1754 // 297mm @ 150 DPI
        val out = Bitmap.createBitmap(pageW, pageH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(Color.WHITE)

        val pxPerMm = pageW / 210f
        val drawPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#CBD5E1")
            style = Paint.Style.STROKE
            strokeWidth = 2.5f
        }

        fun drawCardInRect(bmp: Bitmap, dst: RectF, radius: Float) {
            val dstAspect = dst.width() / max(1f, dst.height())
            val srcAspect = bmp.width.toFloat() / max(1, bmp.height).toFloat()
            val srcRect = if (srcAspect > dstAspect) {
                val cropW = (bmp.height * dstAspect).roundToInt().coerceIn(1, bmp.width)
                val sx = (bmp.width - cropW) / 2
                Rect(sx, 0, sx + cropW, bmp.height)
            } else {
                val cropH = (bmp.width / dstAspect).roundToInt().coerceIn(1, bmp.height)
                val sy = (bmp.height - cropH) / 2
                Rect(0, sy, bmp.width, sy + cropH)
            }
            val save = canvas.save()
            val clip = Path().apply { addRoundRect(dst, radius, radius, Path.Direction.CW) }
            canvas.clipPath(clip)
            canvas.drawBitmap(bmp, srcRect, dst, drawPaint)
            canvas.restoreToCount(save)
            canvas.drawRoundRect(dst, radius, radius, borderPaint)
        }

        if (template == IdCardTemplate.BUSINESS_LICENSE_A4) {
            val maxW = pageW - 140f
            val maxH = pageH - 180f
            val aspect = template.ratioW / max(1f, template.ratioH)
            val cardW: Float
            val cardH: Float
            if (maxW / aspect <= maxH) {
                cardW = maxW
                cardH = maxW / aspect
            } else {
                cardH = maxH
                cardW = maxH * aspect
            }
            val left = (pageW - cardW) * 0.5f
            val top = (pageH - cardH) * 0.5f
            drawCardInRect(front, RectF(left, top, left + cardW, top + cardH), 12f)
        } else {
            val scaleFactor = if (template == IdCardTemplate.PASSPORT_A4) 1.05f else 1.28f
            val rawW = (template.ratioW * pxPerMm * scaleFactor).coerceAtMost(pageW - 180f)
            val rawH = (rawW * (template.ratioH / max(1f, template.ratioW))).coerceAtMost((pageH - 320f) * 0.5f)
            val left = (pageW - rawW) * 0.5f
            if (back != null) {
                val gap = 140f
                val totalBlockH = rawH * 2f + gap
                val top1 = (pageH - totalBlockH) * 0.5f
                val top2 = top1 + rawH + gap
                drawCardInRect(front, RectF(left, top1, left + rawW, top1 + rawH), 18f)
                drawCardInRect(back, RectF(left, top2, left + rawW, top2 + rawH), 18f)
            } else {
                val top = (pageH - rawH) * 0.5f
                drawCardInRect(front, RectF(left, top, left + rawW, top + rawH), 18f)
            }
        }

        if (watermarkText.isNotBlank()) {
            drawDocumentWatermark(canvas, pageW, pageH, watermarkText)
        }
        return out
    }

    // -------------------------------------------------------------------------
    // Book Scan Mode (Central Spine Split, 3D Polynomial Decurve & Finger Erase)
    // -------------------------------------------------------------------------

    fun eraseEdgeFingersBitmap(source: Bitmap): Bitmap {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(source)
        val (cleaned, _) = DocUltimateV18Engine.removeEdgeFingersV18(rgba, source.width, source.height)
        return StudioBitmapEngine.rgbaBytesToBitmap(cleaned, source.width, source.height)
    }

    fun decurveBookPageBitmap(source: Bitmap, isLeftPage: Boolean = true): Bitmap {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(source)
        val meshRes = DocUltimateV18Engine.dewarpBookCurveMeshV18(
            rgba = rgba,
            width = source.width,
            height = source.height,
            isLeftPage = isLeftPage,
            removeEdgeFingers = false
        )
        val flat = DocScannerAlgorithms.decurveBookPageRgba(meshRes.rgba, meshRes.width, meshRes.height, isLeftPage)
        return StudioBitmapEngine.rgbaBytesToBitmap(flat, source.width, source.height)
    }

    suspend fun convertPdfToRichDocV18(
        context: Context,
        pdfUri: Uri,
        title: String,
        format: RichDocExportFormat
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = 20, maxEdge = 1500).getOrThrow()
            try {
                val ocr = batchRecognizeOcr(pages, pageBreak = true).getOrThrow()
                val paras = ocr.formattedText.split('\n').map { it.trim() }.filter { it.isNotEmpty() }
                val tables = listOfNotNull(ocr.table)
                DocUltimateV18Engine.exportDocumentToRichFormat(
                    title = title.ifBlank { "PDF 转换文档" },
                    paragraphs = paras,
                    tables = tables,
                    format = format
                )
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }

    fun exportMultiTablesMergedXlsxV18(
        tables: List<Pair<String, RecognizedTable>>,
        mode: XlsxTableMergeMode,
        masterSheetName: String = "合并汇总表"
    ): Result<ByteArray> = DocUltimateV18Engine.exportMergedTablesToXlsxV18(tables, mode, masterSheetName)

    fun splitAndEnhanceBookSpreadBitmap(
        source: Bitmap,
        filter: ScanEnhanceFilter = ScanEnhanceFilter.BOOK_CURVE_CLEAN,
        eraseFingers: Boolean = true,
        decurvePages: Boolean = true,
        watermarkText: String = "",
        maxEdge: Int = 2000
    ): Pair<Bitmap, Bitmap> {
        val cap = maxEdge.coerceIn(512, 3000)
        val work = if (max(source.width, source.height) > cap) {
            val s = cap.toFloat() / max(source.width, source.height)
            Bitmap.createScaledBitmap(
                source,
                max(16, (source.width * s).roundToInt()),
                max(16, (source.height * s).roundToInt()),
                true
            )
        } else {
            source
        }
        try {
            var rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
            if (eraseFingers) {
                rgba = DocScannerAlgorithms.eraseEdgeFingersRgba(rgba, work.width, work.height)
            }
            val split = DocScannerAlgorithms.splitBookSpreadRgba(rgba, work.width, work.height)
            var leftRgba = split.leftRgba
            var rightRgba = split.rightRgba
            if (decurvePages) {
                leftRgba = DocScannerAlgorithms.decurveBookPageRgba(leftRgba, split.leftWidth, split.leftHeight, isLeftPage = true)
                rightRgba = DocScannerAlgorithms.decurveBookPageRgba(rightRgba, split.rightWidth, split.rightHeight, isLeftPage = false)
            }
            if (filter != ScanEnhanceFilter.ORIGINAL) {
                leftRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(leftRgba, split.leftWidth, split.leftHeight, filter)
                rightRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rightRgba, split.rightWidth, split.rightHeight, filter)
            }
            val leftBmp = StudioBitmapEngine.rgbaBytesToBitmap(leftRgba, split.leftWidth, split.leftHeight)
            val rightBmp = StudioBitmapEngine.rgbaBytesToBitmap(rightRgba, split.rightWidth, split.rightHeight)
            if (watermarkText.isNotBlank()) {
                drawDocumentWatermark(Canvas(leftBmp), leftBmp.width, leftBmp.height, watermarkText)
                drawDocumentWatermark(Canvas(rightBmp), rightBmp.width, rightBmp.height, watermarkText)
            }
            return leftBmp to rightBmp
        } finally {
            if (work !== source) work.recycle()
        }
    }

    // =========================================================================
    // 2. High-Precision Offline Structured OCR, Table, Formula & Batch Recognition
    // =========================================================================

    suspend fun recognizeStructuredOcr(bitmap: Bitmap): Result<OcrStructuredResult> = withContext(Dispatchers.Default) {
        runCatching {
            val ocrData = StudioBitmapEngine.recognizeOcrOffline(bitmap).getOrThrow()
            val boxes = ocrData.blocks.map { blk ->
                OcrLineBox(
                    text = blk.text,
                    left = blk.bounds.x.toFloat(),
                    top = blk.bounds.y.toFloat(),
                    right = (blk.bounds.x + blk.bounds.width).toFloat(),
                    bottom = (blk.bounds.y + blk.bounds.height).toFloat()
                )
            }
            val rawText = ocrData.fullText
            val isTwoColumn = DocScannerAlgorithms.detectTwoColumnLayout(boxes)
            val reconstructed = DocScannerAlgorithms.reconstructParagraphs(boxes)
            val formattedText = DocScannerAlgorithms.cleanAndFormatOcrText(
                reconstructed.ifBlank { rawText }
            )
            val table = DocScannerAlgorithms.reconstructTableFromBoxes(boxes)
            val formulas = DocScannerAlgorithms.recognizeFormulasFromBoxes(boxes)
            val fields = DocScannerAlgorithms.extractStructuredFields(formattedText.ifBlank { rawText })
            val charCount = formattedText.count { !it.isWhitespace() }
            OcrStructuredResult(
                rawText = rawText,
                formattedText = formattedText,
                lines = boxes,
                table = table,
                extractedFields = fields,
                charCount = charCount,
                formulas = formulas,
                columnLayoutCount = if (isTwoColumn) 2 else 1
            )
        }
    }

    suspend fun batchRecognizeOcr(
        bitmaps: List<Bitmap>,
        pageBreak: Boolean = true
    ): Result<OcrStructuredResult> = withContext(Dispatchers.Default) {
        runCatching {
            if (bitmaps.isEmpty()) error("请至少选择 1 张图片进行文字识别")
            if (bitmaps.size == 1) return@runCatching recognizeStructuredOcr(bitmaps[0]).getOrThrow()

            val rawParts = mutableListOf<String>()
            val formattedParts = mutableListOf<String>()
            val allLines = mutableListOf<OcrLineBox>()
            val detectedTables = mutableListOf<RecognizedTable>()
            val mergedFields = mutableListOf<StructuredDocField>()
            val mergedFormulas = mutableListOf<RecognizedFormula>()
            val seenFields = mutableSetOf<String>()
            val seenFormulas = mutableSetOf<String>()
            var maxColLayout = 1
            var yOffset = 0f

            bitmaps.forEachIndexed { idx, bmp ->
                val pageRes = recognizeStructuredOcr(bmp).getOrThrow()
                if (pageRes.columnLayoutCount > maxColLayout) maxColLayout = pageRes.columnLayoutCount
                val header = if (pageBreak) "--- 第 ${idx + 1} 页 ---\n" else ""
                if (pageRes.rawText.isNotBlank()) rawParts.add("$header${pageRes.rawText}")
                if (pageRes.formattedText.isNotBlank()) formattedParts.add("$header${pageRes.formattedText}")
                pageRes.lines.forEach { box ->
                    allLines.add(
                        box.copy(
                            top = box.top + yOffset,
                            bottom = box.bottom + yOffset
                        )
                    )
                }
                yOffset += bmp.height.toFloat() + 48f
                pageRes.table?.let { detectedTables.add(it) }
                pageRes.extractedFields.forEach { f ->
                    if (seenFields.add("${f.label}|${f.value}")) mergedFields.add(f)
                }
                pageRes.formulas.forEach { fm ->
                    if (fm.latex.isNotBlank() && seenFormulas.add(fm.latex)) mergedFormulas.add(fm)
                }
            }

            val sep = if (pageBreak) "\n\n" else "\n"
            val combinedRaw = rawParts.joinToString(sep)
            val combinedFormatted = formattedParts.joinToString(sep)
            val mergedTable = mergeRecognizedTables(detectedTables)
            OcrStructuredResult(
                rawText = combinedRaw,
                formattedText = combinedFormatted,
                lines = allLines,
                table = mergedTable,
                extractedFields = mergedFields,
                charCount = combinedFormatted.count { !it.isWhitespace() },
                formulas = mergedFormulas,
                columnLayoutCount = maxColLayout
            )
        }
    }

    private fun mergeRecognizedTables(tables: List<RecognizedTable>): RecognizedTable? {
        if (tables.isEmpty()) return null
        if (tables.size == 1) return tables[0]
        val primaryCols = tables.maxByOrNull { it.rows.size * it.columnCount }?.columnCount ?: return tables[0]
        val compatible = tables.filter { it.columnCount == primaryCols }
        val mergedRows = mutableListOf<List<String>>()
        var headerRow: List<String>? = null
        for (tbl in compatible) {
            tbl.rows.forEachIndexed { rIdx, row ->
                if (rIdx == 0 && headerRow != null && row == headerRow) {
                    // Skip repeated page header row
                } else {
                    if (headerRow == null && rIdx == 0) headerRow = row
                    mergedRows.add(row)
                }
            }
        }
        return if (mergedRows.size >= 2) RecognizedTable(mergedRows, primaryCols) else tables[0]
    }

    // =========================================================================
    // 3. PDF Export, Render, Split, Merge, Compress/Watermark & Office Converters
    // =========================================================================

    fun exportPagesToPdf(
        pages: List<Bitmap>,
        mode: PdfPageSizeMode = PdfPageSizeMode.A4_PORTRAIT,
        quality: Int = 86,
        watermarkText: String = ""
    ): Result<ByteArray> = runCatching {
        if (pages.isEmpty()) error("没有可导出的页面")
        val q = quality.coerceIn(35, 100)
        val inputs = mutableListOf<PdfPageInput>()
        for (bmp in pages.take(Pdf14Exporter.MAX_PDF_PAGES)) {
            val stamped = if (watermarkText.isNotBlank()) {
                bmp.copy(Bitmap.Config.ARGB_8888, true).also { copy ->
                    drawDocumentWatermark(Canvas(copy), copy.width, copy.height, watermarkText)
                }
            } else {
                bmp
            }
            try {
                val jpg = StudioBitmapEngine.encodeBitmapBytes(stamped, ExportImageFormat.JPEG, q)
                inputs.add(PdfPageInput(stamped.width, stamped.height, jpg))
            } finally {
                if (stamped !== bmp) stamped.recycle()
            }
        }
        val marginPt = if (mode == PdfPageSizeMode.A4_PORTRAIT) 20.0 else 0.0
        Pdf14Exporter.buildPdfFromJpegs(inputs, mode, marginPt).getOrThrow()
    }

    private fun renderSinglePdfPage(page: PdfRenderer.Page, maxEdge: Int): Bitmap {
        val longest = max(1, max(page.width, page.height)).toFloat()
        val scale = min(2.6f, maxEdge.coerceIn(320, 2400).toFloat() / longest)
        val tw = (page.width * scale).roundToInt().coerceIn(120, maxEdge.coerceIn(320, 2400))
        val th = (page.height * scale).roundToInt().coerceIn(120, maxEdge.coerceIn(320, 2400))
        val bmp = Bitmap.createBitmap(tw, th, Bitmap.Config.ARGB_8888)
        Canvas(bmp).drawColor(Color.WHITE)
        page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
        return bmp
    }

    fun renderPdfPagesToBitmaps(
        context: Context,
        pdfUri: Uri,
        maxPages: Int = 30,
        maxEdge: Int = 1600
    ): Result<List<Bitmap>> = runCatching {
        val out = mutableListOf<Bitmap>()
        try {
            val pfd = context.contentResolver.openFileDescriptor(pdfUri, "r")
                ?: error("无法读取所选 PDF 文件")
            pfd.use { fd ->
                PdfRenderer(fd).use { renderer ->
                    val count = min(renderer.pageCount, maxPages.coerceIn(1, Pdf14Exporter.MAX_PDF_PAGES))
                    if (count <= 0) error("PDF 文件不包含可渲染页面")
                    for (i in 0 until count) {
                        renderer.openPage(i).use { page ->
                            out.add(renderSinglePdfPage(page, maxEdge))
                        }
                    }
                }
            }
            out
        } catch (t: Throwable) {
            out.forEach { runCatching { it.recycle() } }
            throw t
        }
    }

    fun splitPdfByRange(
        context: Context,
        pdfUri: Uri,
        rangeSpec: String,
        quality: Int = 88
    ): Result<ByteArray> = runCatching {
        val q = quality.coerceIn(40, 100)
        val inputs = mutableListOf<PdfPageInput>()
        val pfd = context.contentResolver.openFileDescriptor(pdfUri, "r")
            ?: error("无法打开 PDF 文件")
        pfd.use { fd ->
            PdfRenderer(fd).use { renderer ->
                val total = renderer.pageCount
                if (total <= 0) error("PDF 文件没有有效页面")
                val indices = DocScannerAlgorithms.parsePdfPageRange(rangeSpec, total)
                if (indices.isEmpty()) error("页码范围无效，请输入如 1-3, 5（共 $total 页）")
                for (pageIdx in indices.take(Pdf14Exporter.MAX_PDF_PAGES)) {
                    renderer.openPage(pageIdx).use { page ->
                        val bmp = renderSinglePdfPage(page, 1600)
                        try {
                            val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, q)
                            inputs.add(PdfPageInput(bmp.width, bmp.height, jpg))
                        } finally {
                            bmp.recycle()
                        }
                    }
                }
            }
        }
        Pdf14Exporter.buildPdfFromJpegs(inputs, PdfPageSizeMode.FIT_IMAGE, marginPt = 0.0).getOrThrow()
    }

    fun mergePdfs(
        context: Context,
        pdfUris: List<Uri>,
        quality: Int = 86
    ): Result<ByteArray> = runCatching {
        if (pdfUris.isEmpty()) error("请至少选择 1 个 PDF 文件进行合并")
        val q = quality.coerceIn(40, 100)
        val inputs = mutableListOf<PdfPageInput>()
        for (uri in pdfUris) {
            if (inputs.size >= Pdf14Exporter.MAX_PDF_PAGES) break
            val pfd = context.contentResolver.openFileDescriptor(uri, "r") ?: continue
            pfd.use { fd ->
                PdfRenderer(fd).use { renderer ->
                    for (i in 0 until renderer.pageCount) {
                        if (inputs.size >= Pdf14Exporter.MAX_PDF_PAGES) break
                        renderer.openPage(i).use { page ->
                            val bmp = renderSinglePdfPage(page, 1500)
                            try {
                                val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, q)
                                inputs.add(PdfPageInput(bmp.width, bmp.height, jpg))
                            } finally {
                                bmp.recycle()
                            }
                        }
                    }
                }
            }
        }
        if (inputs.isEmpty()) error("未能读取到任何有效 PDF 页面")
        Pdf14Exporter.buildPdfFromJpegs(inputs, PdfPageSizeMode.FIT_IMAGE, marginPt = 0.0).getOrThrow()
    }

    fun compressOrWatermarkPdf(
        context: Context,
        pdfUri: Uri,
        quality: Int = 62,
        maxEdge: Int = 1280,
        watermarkText: String = ""
    ): Result<ByteArray> = runCatching {
        val q = quality.coerceIn(25, 95)
        val cap = maxEdge.coerceIn(480, 2000)
        val inputs = mutableListOf<PdfPageInput>()
        val pfd = context.contentResolver.openFileDescriptor(pdfUri, "r")
            ?: error("无法打开 PDF 文件")
        pfd.use { fd ->
            PdfRenderer(fd).use { renderer ->
                val count = min(renderer.pageCount, Pdf14Exporter.MAX_PDF_PAGES)
                if (count <= 0) error("PDF 文件不包含有效页面")
                for (i in 0 until count) {
                    renderer.openPage(i).use { page ->
                        val bmp = renderSinglePdfPage(page, cap)
                        try {
                            if (watermarkText.isNotBlank()) {
                                drawDocumentWatermark(Canvas(bmp), bmp.width, bmp.height, watermarkText)
                            }
                            val baos = ByteArrayOutputStream()
                            bmp.compress(Bitmap.CompressFormat.JPEG, q, baos)
                            inputs.add(PdfPageInput(bmp.width, bmp.height, baos.toByteArray()))
                        } finally {
                            bmp.recycle()
                        }
                    }
                }
            }
        }
        Pdf14Exporter.buildPdfFromJpegs(inputs, PdfPageSizeMode.FIT_IMAGE, marginPt = 0.0).getOrThrow()
    }

    suspend fun convertPdfToDocx(
        context: Context,
        pdfUri: Uri,
        title: String,
        embedOriginalImages: Boolean = false,
        extractTables: Boolean = true
    ): Result<Pair<ByteArray, OcrStructuredResult>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = 25, maxEdge = 1500).getOrThrow()
            try {
                val perPageOcr = pages.map { bmp -> recognizeStructuredOcr(bmp).getOrThrow() }
                val rawParts = mutableListOf<String>()
                val formattedParts = mutableListOf<String>()
                val allLines = mutableListOf<OcrLineBox>()
                val extractedTables = mutableListOf<RecognizedTable>()
                val mergedFields = mutableListOf<StructuredDocField>()
                val seenFields = mutableSetOf<String>()
                var yOffset = 0f

                perPageOcr.forEachIndexed { idx, pageRes ->
                    val header = if (pages.size > 1) "--- 第 ${idx + 1} 页 ---\n" else ""
                    if (pageRes.rawText.isNotBlank()) rawParts.add("$header${pageRes.rawText}")
                    if (pageRes.formattedText.isNotBlank()) formattedParts.add("$header${pageRes.formattedText}")
                    pageRes.lines.forEach { box ->
                        allLines.add(box.copy(top = box.top + yOffset, bottom = box.bottom + yOffset))
                    }
                    yOffset += pages[idx].height.toFloat() + 48f
                    pageRes.table?.let { extractedTables.add(it) }
                    pageRes.extractedFields.forEach { f ->
                        if (seenFields.add("${f.label}|${f.value}")) mergedFields.add(f)
                    }
                }

                val mergedFormulas = perPageOcr.flatMap { it.formulas }.distinctBy { it.latex }
                val twoColLayout = perPageOcr.any { it.columnLayoutCount >= 2 }
                val combinedRaw = rawParts.joinToString("\n\n")
                val combinedFormatted = formattedParts.joinToString("\n\n")
                val primaryTable = mergeRecognizedTables(extractedTables)
                val ocrResult = OcrStructuredResult(
                    rawText = combinedRaw,
                    formattedText = combinedFormatted,
                    lines = allLines,
                    table = primaryTable,
                    extractedFields = mergedFields,
                    charCount = combinedFormatted.count { !it.isWhitespace() },
                    formulas = mergedFormulas,
                    columnLayoutCount = if (twoColLayout) 2 else 1
                )

                val paragraphs = ocrResult.formattedText
                    .split('\n')
                    .map { it.trim() }
                    .filter { it.isNotEmpty() }
                    .ifEmpty {
                        if (embedOriginalImages) emptyList() else listOf("（未检测到可提取文字内容）")
                    }
                val embedded = if (embedOriginalImages) {
                    pages.map { bmp ->
                        Triple(
                            StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 82),
                            bmp.width,
                            bmp.height
                        )
                    }
                } else {
                    emptyList()
                }
                val docxTables = if (!extractTables) {
                    emptyList()
                } else if (extractedTables.size > 1 && extractedTables.map { it.columnCount }.distinct().size > 1) {
                    extractedTables
                } else {
                    listOfNotNull(primaryTable)
                }
                val docxBytes = OfficeOpenXmlExporter.buildDocx(
                    title = title.ifBlank { "文档转换结果" },
                    paragraphs = paragraphs,
                    tables = docxTables,
                    embeddedPageJpegs = embedded,
                    includeImages = embedOriginalImages,
                    formulas = mergedFormulas,
                    twoColumnLayout = twoColLayout
                )
                docxBytes to ocrResult
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }

    suspend fun convertPdfToXlsx(
        context: Context,
        pdfUri: Uri,
        sheetName: String = "识别表格"
    ): Result<Pair<ByteArray, RecognizedTable>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = 20, maxEdge = 1600).getOrThrow()
            try {
                val ocrResult = batchRecognizeOcr(pages, pageBreak = false).getOrThrow()
                val table = ocrResult.table ?: buildFallbackTableFromText(ocrResult.formattedText.ifBlank { ocrResult.rawText })
                val xlsxBytes = OfficeOpenXmlExporter.buildXlsx(sheetName, table)
                xlsxBytes to table
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }

    fun exportPagesToPptx(
        title: String,
        pages: List<Bitmap>,
        quality: Int = 88,
        pageOcrBoxes: List<List<OcrLineBox>> = emptyList(),
        layoutMode: PptxLayoutMode = PptxLayoutMode.IMAGE_ONLY
    ): Result<ByteArray> = runCatching {
        if (pages.isEmpty()) error("导出演示文稿需要至少 1 页画面")
        val q = quality.coerceIn(40, 98)
        val slides = mutableListOf<Triple<ByteArray, Int, Int>>()
        for (bmp in pages.take(Pdf14Exporter.MAX_PDF_PAGES)) {
            val jpg = if (layoutMode == PptxLayoutMode.EDITABLE_TEXT_ONLY) {
                ByteArray(0)
            } else {
                StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, q)
            }
            slides.add(Triple(jpg, bmp.width, bmp.height))
        }
        OfficeOpenXmlExporter.buildPptx(
            title = title.ifBlank { "演示文稿" },
            slideJpegs = slides,
            pageOcrBoxes = pageOcrBoxes,
            layoutMode = layoutMode
        )
    }

    suspend fun exportPagesToEditablePptx(
        title: String,
        pages: List<Bitmap>,
        layoutMode: PptxLayoutMode = PptxLayoutMode.EDITABLE_OVERLAY,
        quality: Int = 88
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            if (pages.isEmpty()) error("导出演示文稿需要至少 1 页画面")
            val limited = pages.take(Pdf14Exporter.MAX_PDF_PAGES)
            val perPageBoxes = if (layoutMode == PptxLayoutMode.IMAGE_ONLY) {
                emptyList()
            } else {
                limited.map { bmp ->
                    recognizeStructuredOcr(bmp).getOrNull()?.lines.orEmpty()
                }
            }
            exportPagesToPptx(
                title = title,
                pages = limited,
                quality = quality,
                pageOcrBoxes = perPageBoxes,
                layoutMode = layoutMode
            ).getOrThrow()
        }
    }

    suspend fun convertPdfToPptx(
        context: Context,
        pdfUri: Uri,
        title: String,
        quality: Int = 86,
        maxPages: Int = 30,
        layoutMode: PptxLayoutMode = PptxLayoutMode.EDITABLE_OVERLAY
    ): Result<Pair<ByteArray, Int>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = maxPages, maxEdge = 1600).getOrThrow()
            try {
                val pptxBytes = exportPagesToEditablePptx(
                    title = title,
                    pages = pages,
                    layoutMode = layoutMode,
                    quality = quality
                ).getOrThrow()
                pptxBytes to pages.size
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }

    fun exportEncryptedPagesToPdf(
        pages: List<Bitmap>,
        userPassword: String,
        mode: PdfPageSizeMode = PdfPageSizeMode.A4_PORTRAIT,
        quality: Int = 86,
        watermarkText: String = ""
    ): Result<ByteArray> = runCatching {
        if (pages.isEmpty()) error("没有可导出的页面")
        val q = quality.coerceIn(35, 100)
        val inputs = mutableListOf<PdfPageInput>()
        for (bmp in pages.take(Pdf14Exporter.MAX_PDF_PAGES)) {
            val stamped = if (watermarkText.isNotBlank()) {
                bmp.copy(Bitmap.Config.ARGB_8888, true).also { copy ->
                    drawDocumentWatermark(Canvas(copy), copy.width, copy.height, watermarkText)
                }
            } else {
                bmp
            }
            try {
                val jpg = StudioBitmapEngine.encodeBitmapBytes(stamped, ExportImageFormat.JPEG, q)
                inputs.add(PdfPageInput(stamped.width, stamped.height, jpg))
            } finally {
                if (stamped !== bmp) stamped.recycle()
            }
        }
        val marginPt = if (mode == PdfPageSizeMode.A4_PORTRAIT) 20.0 else 0.0
        PdfSecurityEngine.buildEncryptedPdfFromJpegs(
            pages = inputs,
            userPassword = userPassword,
            ownerPassword = userPassword,
            mode = mode,
            marginPt = marginPt
        ).getOrThrow()
    }

    fun encryptPdfWithPassword(
        context: Context,
        pdfUri: Uri,
        userPassword: String,
        quality: Int = 86
    ): Result<ByteArray> = runCatching {
        val pwd = userPassword.trim()
        if (pwd.isEmpty()) error("请先设置 PDF 打开密码")
        val pages = renderPdfPagesToBitmaps(
            context = context,
            pdfUri = pdfUri,
            maxPages = Pdf14Exporter.MAX_PDF_PAGES,
            maxEdge = 1600
        ).getOrThrow()
        try {
            exportEncryptedPagesToPdf(
                pages = pages,
                userPassword = pwd,
                mode = PdfPageSizeMode.FIT_IMAGE,
                quality = quality
            ).getOrThrow()
        } finally {
            pages.forEach { runCatching { it.recycle() } }
        }
    }

    fun unlockPdfWithPassword(
        context: Context,
        pdfUri: Uri,
        password: String
    ): Result<ByteArray> = runCatching {
        val raw = context.contentResolver.openInputStream(pdfUri)?.use { it.readBytes() }
            ?: error("无法读取所选 PDF 文件")
        if (raw.isEmpty()) error("所选 PDF 文件内容为空")
        PdfSecurityEngine.decryptStandardPdf14Streams(raw, password.trim()).getOrThrow()
    }

    private fun buildFallbackTableFromText(text: String): RecognizedTable {
        val nonEmpty = text.lines().map { it.trim() }.filter { it.isNotEmpty() }
        if (nonEmpty.isEmpty()) {
            return RecognizedTable(listOf(listOf("（未检测到表格或文字内容）")), 1)
        }
        val splitRows = nonEmpty.map { line ->
            val cols = line.split(Regex("""\t+| {2,}""")).map { it.trim() }.filter { it.isNotEmpty() }
            if (cols.isNotEmpty()) cols else listOf(line)
        }
        val maxCols = splitRows.maxOfOrNull { it.size }?.coerceAtLeast(1) ?: 1
        val normalized = splitRows.map { r -> r + List((maxCols - r.size).coerceAtLeast(0)) { "" } }
        return RecognizedTable(normalized, maxCols)
    }

    fun convertTextToPdf(title: String, text: String): Result<ByteArray> = runCatching {
        val pageW = 595
        val pageH = 842
        val marginX = 48f
        val marginTop = 56f
        val marginBottom = 56f
        val contentW = pageW - marginX * 2f

        val titlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#0F172A")
            textSize = 18f
            typeface = Typeface.DEFAULT_BOLD
        }
        val bodyPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#1E293B")
            textSize = 11.5f
            typeface = Typeface.DEFAULT
        }
        val footerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#64748B")
            textSize = 9f
            textAlign = Paint.Align.CENTER
        }
        val dividerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#CBD5E1")
            strokeWidth = 1f
        }

        fun wrapLine(line: String, paint: Paint): List<String> {
            if (line.isEmpty()) return listOf("")
            val out = mutableListOf<String>()
            var idx = 0
            while (idx < line.length) {
                val taken = paint.breakText(line, idx, line.length, true, contentW, null).coerceAtLeast(1)
                out.add(line.substring(idx, idx + taken))
                idx += taken
            }
            return out
        }

        val wrappedBody = mutableListOf<String>()
        val rawParagraphs = text.replace("\r\n", "\n").replace('\r', '\n').split('\n')
        for (p in rawParagraphs) {
            wrappedBody.addAll(wrapLine(p, bodyPaint))
        }
        if (wrappedBody.isEmpty()) wrappedBody.add("")

        val lineHeight = bodyPaint.fontSpacing * 1.38f
        val pdf = PdfDocument()
        try {
            var pageNum = 1
            var page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
            var canvas = page.canvas
            canvas.drawColor(Color.WHITE)
            var y = marginTop

            val cleanTitle = title.trim()
            if (cleanTitle.isNotEmpty()) {
                for (tl in wrapLine(cleanTitle, titlePaint)) {
                    canvas.drawText(tl, marginX, y, titlePaint)
                    y += titlePaint.fontSpacing * 1.25f
                }
                canvas.drawLine(marginX, y - 4f, pageW - marginX, y - 4f, dividerPaint)
                y += 18f
            }

            for (line in wrappedBody) {
                if (y > pageH - marginBottom) {
                    canvas.drawText("第 $pageNum 页", pageW * 0.5f, pageH - 24f, footerPaint)
                    pdf.finishPage(page)
                    pageNum++
                    page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                    canvas = page.canvas
                    canvas.drawColor(Color.WHITE)
                    y = marginTop
                }
                if (line.isNotEmpty()) {
                    canvas.drawText(line, marginX, y, bodyPaint)
                }
                y += lineHeight
            }

            canvas.drawText("第 $pageNum 页", pageW * 0.5f, pageH - 24f, footerPaint)
            pdf.finishPage(page)

            val baos = ByteArrayOutputStream(16_384)
            pdf.writeTo(baos)
            baos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    // =========================================================================
    // 4. Local Document Vault Persistence & Export File Storage
    // =========================================================================

    fun loadScannedDocs(context: Context): List<ScannedDocumentRecord> {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val raw = prefs.getString(KEY_SCANNED_DOCS, "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                val pagesArr = o.optJSONArray("pages") ?: JSONArray()
                val pages = (0 until pagesArr.length()).mapNotNull { pi ->
                    val po = pagesArr.optJSONObject(pi) ?: return@mapNotNull null
                    val qo = po.optJSONObject("quad")
                    val quad = if (qo != null) {
                        ScanQuad(
                            tl = NormPoint(qo.optDouble("tlx", 0.0).toFloat(), qo.optDouble("tly", 0.0).toFloat()),
                            tr = NormPoint(qo.optDouble("trx", 1.0).toFloat(), qo.optDouble("try", 0.0).toFloat()),
                            br = NormPoint(qo.optDouble("brx", 1.0).toFloat(), qo.optDouble("bry", 1.0).toFloat()),
                            bl = NormPoint(qo.optDouble("blx", 0.0).toFloat(), qo.optDouble("bly", 1.0).toFloat())
                        )
                    } else {
                        ScanQuad.FULL
                    }
                    val filterName = po.optString("filter", ScanEnhanceFilter.DOCUMENT_WHITEN.name)
                    val filter = ScanEnhanceFilter.entries.firstOrNull { it.name == filterName }
                        ?: ScanEnhanceFilter.DOCUMENT_WHITEN
                    ScannedPageItem(
                        id = po.optString("id", "pg_$pi"),
                        originalPath = po.optString("originalPath", ""),
                        processedPath = po.optString("processedPath", ""),
                        quad = quad,
                        filter = filter,
                        rotationDeg = po.optInt("rotationDeg", 0),
                        ocrText = po.optString("ocrText", "")
                    )
                }
                ScannedDocumentRecord(
                    id = o.optString("id", "doc_$i"),
                    title = o.optString("title", "扫描文档"),
                    folderName = o.optString("folderName", "默认文档"),
                    pages = pages,
                    createdAtMs = o.optLong("createdAtMs", System.currentTimeMillis()),
                    updatedAtMs = o.optLong("updatedAtMs", System.currentTimeMillis()),
                    watermarkText = o.optString("watermarkText", "")
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveScannedDocs(context: Context, docs: List<ScannedDocumentRecord>) {
        val dedup = docs.distinctBy { it.id }.take(MAX_STORED_RECORDS)
        val arr = JSONArray()
        dedup.forEach { d ->
            val pagesArr = JSONArray()
            d.pages.forEach { p ->
                val qo = JSONObject().apply {
                    put("tlx", p.quad.tl.x.toDouble()); put("tly", p.quad.tl.y.toDouble())
                    put("trx", p.quad.tr.x.toDouble()); put("try", p.quad.tr.y.toDouble())
                    put("brx", p.quad.br.x.toDouble()); put("bry", p.quad.br.y.toDouble())
                    put("blx", p.quad.bl.x.toDouble()); put("bly", p.quad.bl.y.toDouble())
                }
                pagesArr.put(
                    JSONObject().apply {
                        put("id", p.id)
                        put("originalPath", p.originalPath)
                        put("processedPath", p.processedPath)
                        put("quad", qo)
                        put("filter", p.filter.name)
                        put("rotationDeg", p.rotationDeg)
                        put("ocrText", p.ocrText)
                    }
                )
            }
            arr.put(
                JSONObject().apply {
                    put("id", d.id)
                    put("title", d.title)
                    put("folderName", d.folderName)
                    put("pages", pagesArr)
                    put("createdAtMs", d.createdAtMs)
                    put("updatedAtMs", d.updatedAtMs)
                    put("watermarkText", d.watermarkText)
                }
            )
        }
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_SCANNED_DOCS, arr.toString())
            .apply()
    }

    fun loadConvertedFiles(context: Context): List<ConvertedFileRecord> {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val raw = prefs.getString(KEY_CONVERTED_FILES, "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                val path = o.optString("filePath", "")
                if (path.isBlank()) return@mapNotNull null
                ConvertedFileRecord(
                    id = o.optString("id", "conv_$i"),
                    title = o.optString("title", "转换文档"),
                    format = o.optString("format", "PDF"),
                    filePath = path,
                    sizeBytes = o.optLong("sizeBytes", 0L),
                    createdAtMs = o.optLong("createdAtMs", System.currentTimeMillis()),
                    sourceTag = o.optString("sourceTag", "扫描转换")
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveConvertedFiles(context: Context, files: List<ConvertedFileRecord>) {
        val dedup = files.distinctBy { it.id }.take(MAX_STORED_RECORDS)
        val arr = JSONArray()
        dedup.forEach { f ->
            arr.put(
                JSONObject().apply {
                    put("id", f.id)
                    put("title", f.title)
                    put("format", f.format)
                    put("filePath", f.filePath)
                    put("sizeBytes", f.sizeBytes)
                    put("createdAtMs", f.createdAtMs)
                    put("sourceTag", f.sourceTag)
                }
            )
        }
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_CONVERTED_FILES, arr.toString())
            .apply()
    }

    private fun sanitizeFileName(raw: String, fallback: String): String {
        val cleaned = raw.trim()
            .replace(Regex("""[\\/:*?"<>|\u0000-\u001F]+"""), "_")
            .trim('.', ' ')
        return cleaned.ifEmpty { fallback }.take(120)
    }

    fun saveExportedFile(
        context: Context,
        bytes: ByteArray,
        fileName: String,
        format: String,
        sourceTag: String
    ): Result<ConvertedFileRecord> = runCatching {
        val exportsDir = File(context.filesDir, "pinshot_studio/exports").apply { mkdirs() }
        val safeName = sanitizeFileName(fileName, "PinShot_${System.currentTimeMillis()}.${format.lowercase(Locale.ROOT)}")
        val dst = File(exportsDir, safeName)
        FileOutputStream(dst).use { it.write(bytes) }

        val now = System.currentTimeMillis()
        val rec = ConvertedFileRecord(
            id = "conv_${now}_${UUID.randomUUID().toString().take(6)}",
            title = safeName,
            format = format.uppercase(Locale.ROOT),
            filePath = dst.absolutePath,
            sizeBytes = bytes.size.toLong(),
            createdAtMs = now,
            sourceTag = sourceTag.ifBlank { "扫描转换" }
        )
        val existing = loadConvertedFiles(context).filterNot { it.filePath == rec.filePath }
        saveConvertedFiles(context, listOf(rec) + existing)
        rec
    }

    fun saveBitmapToScannerDir(context: Context, bitmap: Bitmap, prefix: String): File {
        val dir = File(context.filesDir, "pinshot_studio/captures/scanner").apply { mkdirs() }
        val safePrefix = sanitizeFileName(prefix, "scan")
        val name = "${safePrefix}_${System.currentTimeMillis()}_${UUID.randomUUID().toString().take(6)}.jpg"
        val file = File(dir, name)
        val bytes = StudioBitmapEngine.encodeBitmapBytes(bitmap, ExportImageFormat.JPEG, 92)
        FileOutputStream(file).use { it.write(bytes) }
        return file
    }

    // =========================================================================
    // 5. Cloud Drive Document Operations (Aliyun OpenAPI, Baidu OpenAPI, WebDAV, SMB)
    // =========================================================================

    fun loadDocCloudSources(context: Context): List<MediaSourceConfig> {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val raw = prefs.getString(KEY_DOC_CLOUD_SOURCES, "") ?: ""
        if (raw.isBlank()) return emptyList()
        val secretStore = SecureSecretStore(context)
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                val id = o.optString("id", "").trim()
                if (id.isEmpty()) return@mapNotNull null
                MediaSourceConfig(
                    id = id,
                    name = o.optString("name", "云盘文档源").ifBlank { "云盘文档源" },
                    kind = MediaSourceKind.fromWireOrName(o.optString("kind", "web_dav")),
                    endpoint = o.optString("endpoint", ""),
                    rootPath = o.optString("rootPath", "/").ifBlank { "/" },
                    username = o.optString("username", ""),
                    secret = secretStore.getSecret("doc_cloud_sec_$id"),
                    itemCount = o.optInt("itemCount", 0)
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveDocCloudSource(context: Context, source: MediaSourceConfig): List<MediaSourceConfig> {
        val secretStore = SecureSecretStore(context)
        // Store access token / password exclusively in hardware-backed Android Keystore
        secretStore.putSecret("doc_cloud_sec_${source.id}", source.secret.trim())
        ALIYUN_DRIVE_ID_CACHE.remove(source.id)
        ALIYUN_FOLDER_ID_CACHE.keys.removeIf { it.startsWith("${source.id}|") }

        val updated = listOf(source) + loadDocCloudSources(context).filterNot { it.id == source.id }
        val arr = JSONArray()
        updated.take(30).forEach { s ->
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
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_DOC_CLOUD_SOURCES, arr.toString())
            .apply()
        return updated.take(30)
    }

    fun deleteDocCloudSource(context: Context, sourceId: String): List<MediaSourceConfig> {
        val store = SecureSecretStore(context)
        store.removeSecret("doc_cloud_sec_$sourceId")
        store.removeSecret("doc_cloud_oauth_$sourceId")
        ALIYUN_DRIVE_ID_CACHE.remove(sourceId)
        ALIYUN_FOLDER_ID_CACHE.keys.removeIf { it.startsWith("$sourceId|") }
        val remaining = loadDocCloudSources(context).filterNot { it.id == sourceId }
        val arr = JSONArray()
        remaining.forEach { s ->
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
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_DOC_CLOUD_SOURCES, arr.toString())
            .apply()
        return remaining
    }

    fun saveOAuthTokenBundle(context: Context, sourceId: String, bundle: CloudOAuthTokenBundle) {
        val store = SecureSecretStore(context)
        store.putSecret("doc_cloud_oauth_$sourceId", bundle.toJson().toString())
        store.putSecret("doc_cloud_sec_$sourceId", bundle.accessToken.trim())
    }

    fun loadOAuthTokenBundle(context: Context, sourceId: String): CloudOAuthTokenBundle? {
        val raw = SecureSecretStore(context).getSecret("doc_cloud_oauth_$sourceId")
        return CloudOAuthTokenBundle.fromJson(raw)
    }

    private fun resolveCloudAccessToken(context: Context?, source: MediaSourceConfig): String {
        if (context != null) {
            val bundle = loadOAuthTokenBundle(context, source.id)
            if (bundle != null) {
                val active = if (CloudOAuthPkceEngine.isTokenExpiringSoon(bundle) && bundle.refreshToken.isNotBlank()) {
                    refreshOAuthTokenBundleBlocking(context, source.id, bundle).getOrDefault(bundle)
                } else {
                    bundle
                }
                if (active.accessToken.isNotBlank()) {
                    return active.accessToken.trim()
                }
            }
        }
        val raw = source.secret.trim().ifEmpty {
            if (context != null) {
                val store = SecureSecretStore(context)
                store.getSecret("doc_cloud_sec_${source.id}")
                    .ifEmpty { store.getSecret("src_sec_${source.id}") }
            } else {
                ""
            }
        }
        val cleaned = raw.trim().removePrefix("Bearer ").removePrefix("bearer ").trim()
        if (cleaned.isEmpty()) error("未配置网盘授权访问令牌，请先完成网盘安全授权登录")
        if (cleaned.contains('\r') || cleaned.contains('\n')) error("网盘访问令牌包含非法换行字符")
        return cleaned
    }

    private fun requireTrustedAliyunBase(endpoint: String): String {
        val raw = endpoint.trim().ifEmpty { CloudDriveOpenApiParser.ALIYUN_OPENAPI_BASE }
        val parsed = raw.toHttpUrlOrNull() ?: error("阿里云盘服务地址格式无效")
        if (parsed.scheme != "https") error("阿里云盘直连仅允许 HTTPS 安全连接")
        val host = parsed.host.lowercase(Locale.ROOT)
        if (!host.endsWith("alipan.com") && !host.endsWith("aliyundrive.com")) {
            error("阿里云盘官方直连地址必须为 openapi.alipan.com")
        }
        return "${parsed.scheme}://${parsed.host}".trimEnd('/')
    }

    private fun postAliyunJson(base: String, path: String, token: String, payload: JSONObject): String {
        val body = payload.toString().toRequestBody("application/json; charset=utf-8".toMediaType())
        val req = Request.Builder()
            .url("$base$path")
            .header("Authorization", "Bearer $token")
            .header("Accept", "application/json")
            .post(body)
            .build()
        return executeSameOrigin(req).use { resp ->
            val text = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && text.isBlank()) {
                error("阿里云盘接口请求失败 (HTTP ${resp.code})")
            }
            text
        }
    }

    private fun resolveAliyunDriveId(base: String, source: MediaSourceConfig, token: String): String {
        val explicit = source.username.trim()
        if (explicit.matches(Regex("""^\d{4,20}$"""))) {
            return explicit
        }
        ALIYUN_DRIVE_ID_CACHE[source.id]?.let { return it }
        val json = postAliyunJson(base, "/adrive/v1.0/user/getDriveInfo", token, JSONObject())
        val info = CloudDriveOpenApiParser.parseAliyunDriveInfoJson(json).getOrThrow()
        ALIYUN_DRIVE_ID_CACHE[source.id] = info.preferredDriveId
        return info.preferredDriveId
    }

    private fun resolveAliyunPathToFileId(
        base: String,
        sourceId: String,
        driveId: String,
        fullPath: String,
        token: String
    ): String {
        val norm = DocScannerAlgorithms.normalizeRemoteDir(fullPath)
        if (norm == "/") return "root"
        val cacheKey = "$sourceId|$norm"
        ALIYUN_FOLDER_ID_CACHE[cacheKey]?.let { return it }
        val reqJson = JSONObject().apply {
            put("drive_id", driveId)
            put("file_path", norm)
        }
        val respJson = postAliyunJson(base, "/adrive/v1.0/openFile/get_by_path", token, reqJson)
        val obj = JSONObject(respJson.ifBlank { "{}" })
        val fileId = obj.optString("file_id", "").trim()
        if (fileId.isEmpty()) {
            val code = obj.optString("code", "")
            val msg = obj.optString("message", "")
            error(if (msg.isNotBlank()) "阿里云盘目录定位失败 ($code)：$msg" else "阿里云盘未找到目录：$norm")
        }
        ALIYUN_FOLDER_ID_CACHE[cacheKey] = fileId
        return fileId
    }

    private fun listAliyunOpenApiDirectory(
        source: MediaSourceConfig,
        normDir: String,
        token: String
    ): List<CloudDriveDocItem> {
        val base = requireTrustedAliyunBase(source.endpoint)
        val driveId = resolveAliyunDriveId(base, source, token)
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        val fullDir = combineLogicalPath(rootNorm, normDir)
        val parentFileId = resolveAliyunPathToFileId(base, source.id, driveId, fullDir, token)
        val reqJson = JSONObject().apply {
            put("drive_id", driveId)
            put("parent_file_id", parentFileId)
            put("limit", 100)
            put("order_by", "updated_at")
            put("order_direction", "DESC")
        }
        val respJson = postAliyunJson(base, "/adrive/v1.0/openFile/list", token, reqJson)
        val page = CloudDriveOpenApiParser.parseAliyunFileListJson(respJson, source.id, normDir).getOrThrow()
        page.items.filter { it.isDirectory && it.providerFileId.isNotEmpty() }.forEach { dirItem ->
            val fullChild = combineLogicalPath(rootNorm, dirItem.remotePath)
            ALIYUN_FOLDER_ID_CACHE["${source.id}|$fullChild"] = dirItem.providerFileId
        }
        return page.items
    }

    private fun uploadAliyunOpenApiFile(
        source: MediaSourceConfig,
        normDir: String,
        safeName: String,
        bytes: ByteArray,
        token: String
    ): String {
        val base = requireTrustedAliyunBase(source.endpoint)
        val driveId = resolveAliyunDriveId(base, source, token)
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        val fullDir = combineLogicalPath(rootNorm, normDir)
        val parentFileId = resolveAliyunPathToFileId(base, source.id, driveId, fullDir, token)

        val chunkSize = 10 * 1024 * 1024
        val partCount = max(1, (bytes.size + chunkSize - 1) / chunkSize)
        val partsReqArr = JSONArray().apply {
            for (p in 1..partCount) {
                put(JSONObject().apply { put("part_number", p) })
            }
        }
        val createPayload = JSONObject().apply {
            put("drive_id", driveId)
            put("parent_file_id", parentFileId)
            put("name", safeName)
            put("type", "file")
            put("check_name_mode", "auto_rename")
            put("size", bytes.size.toLong())
            put("content_hash_name", "sha1")
            put("content_hash", CloudDriveOpenApiParser.sha1HexUpper(bytes))
            put("part_info_list", partsReqArr)
        }
        val createResp = postAliyunJson(base, "/adrive/v1.0/openFile/create", token, createPayload)
        val session = CloudDriveOpenApiParser.parseAliyunCreateUploadJson(createResp).getOrThrow()

        if (!session.rapidUpload) {
            if (session.parts.size < partCount) {
                error("阿里云盘未返回完整分片上传地址")
            }
            for (i in 0 until partCount) {
                val partInfo = session.parts.firstOrNull { it.partNumber == i + 1 } ?: session.parts[i]
                val uUrl = partInfo.uploadUrl.toHttpUrlOrNull() ?: error("阿里云盘分片上传地址无效")
                if (uUrl.scheme != "https") error("阿里云盘分片上传必须使用 HTTPS")
                val offset = i * chunkSize
                val len = min(chunkSize, bytes.size - offset).coerceAtLeast(0)
                val slice = if (offset == 0 && len == bytes.size) bytes else bytes.copyOfRange(offset, offset + len)
                val putReq = Request.Builder()
                    .url(uUrl)
                    .put(slice.toRequestBody("application/octet-stream".toMediaType()))
                    .build()
                httpClient.newCall(putReq).execute().use { resp ->
                    if (!resp.isSuccessful) {
                        error("阿里云盘分片 ${i + 1}/$partCount 上传失败 (HTTP ${resp.code})")
                    }
                }
            }
            val completePayload = JSONObject().apply {
                put("drive_id", driveId)
                put("file_id", session.fileId)
                put("upload_id", session.uploadId)
            }
            val completeResp = postAliyunJson(base, "/adrive/v1.0/openFile/complete", token, completePayload)
            val completeObj = JSONObject(completeResp.ifBlank { "{}" })
            if (completeObj.optString("file_id", "").isBlank() && completeObj.has("code")) {
                error("阿里云盘合并上传失败：${completeObj.optString("message", completeObj.optString("code"))}")
            }
        }
        return if (normDir == "/") "/$safeName" else "$normDir/$safeName"
    }

    private fun downloadAliyunOpenApiFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dstFile: File,
        token: String
    ): File {
        val base = requireTrustedAliyunBase(source.endpoint)
        val driveId = resolveAliyunDriveId(base, source, token)
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        val fileId = item.providerFileId.trim().ifEmpty {
            resolveAliyunPathToFileId(base, source.id, driveId, combineLogicalPath(rootNorm, item.remotePath), token)
        }
        val reqJson = JSONObject().apply {
            put("drive_id", driveId)
            put("file_id", fileId)
            put("expire_sec", 900)
        }
        val respJson = postAliyunJson(base, "/adrive/v1.0/openFile/getDownloadUrl", token, reqJson)
        val downloadUrl = CloudDriveOpenApiParser.parseAliyunDownloadUrlJson(respJson).getOrThrow()
        streamSignedHttpsDownload(downloadUrl, dstFile, customUserAgent = null)
        return dstFile
    }

    private fun baiduFullPath(source: MediaSourceConfig, logicalPath: String): String {
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        return combineLogicalPath(rootNorm, logicalPath)
    }

    private fun listBaiduOpenApiDirectory(
        source: MediaSourceConfig,
        normDir: String,
        token: String
    ): List<CloudDriveDocItem> {
        val fullDir = baiduFullPath(source, normDir)
        val url = "${CloudDriveOpenApiParser.BAIDU_XPAN_BASE}/rest/2.0/xpan/file".toHttpUrlOrNull()!!
            .newBuilder()
            .addQueryParameter("method", "list")
            .addQueryParameter("access_token", token)
            .addQueryParameter("dir", fullDir)
            .addQueryParameter("order", "time")
            .addQueryParameter("desc", "1")
            .addQueryParameter("start", "0")
            .addQueryParameter("limit", "100")
            .addQueryParameter("web", "0")
            .build()
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", "pan.baidu.com")
            .get()
            .build()
        val json = executeSameOrigin(req).use { resp ->
            val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && body.isBlank()) error("百度网盘目录读取失败 (HTTP ${resp.code})")
            body
        }
        return CloudDriveOpenApiParser.parseBaiduFileListJson(
            json = json,
            sourceId = source.id,
            rootPrefix = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        ).getOrThrow()
    }

    private fun uploadBaiduOpenApiFile(
        source: MediaSourceConfig,
        normDir: String,
        safeName: String,
        bytes: ByteArray,
        token: String
    ): String {
        val logicalTarget = if (normDir == "/") "/$safeName" else "$normDir/$safeName"
        val fullTargetPath = baiduFullPath(source, logicalTarget)
        val chunkSize = 4 * 1024 * 1024
        val blockMd5s = CloudDriveOpenApiParser.computeBaiduBlockMd5List(bytes, chunkSize)
        val blockListJson = JSONArray().apply { blockMd5s.forEach { put(it) } }.toString()

        // Step 1: Precreate
        val preUrl = "${CloudDriveOpenApiParser.BAIDU_XPAN_BASE}/rest/2.0/xpan/file".toHttpUrlOrNull()!!
            .newBuilder()
            .addQueryParameter("method", "precreate")
            .addQueryParameter("access_token", token)
            .build()
        val preForm = FormBody.Builder()
            .add("path", fullTargetPath)
            .add("size", bytes.size.toString())
            .add("isdir", "0")
            .add("autoinit", "1")
            .add("rtype", "1")
            .add("block_list", blockListJson)
            .build()
        val preJson = executeSameOrigin(
            Request.Builder().url(preUrl).header("User-Agent", "pan.baidu.com").post(preForm).build()
        ).use { resp ->
            val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && body.isBlank()) error("百度网盘预上传失败 (HTTP ${resp.code})")
            body
        }
        val pre = CloudDriveOpenApiParser.parseBaiduPrecreateJson(preJson).getOrThrow()

        // Step 2: Upload chunks via superfile2 unless rapid-upload (return_type == 2)
        if (pre.returnType != 2) {
            if (pre.uploadId.isEmpty()) error("百度网盘未返回 uploadid，无法上传分片")
            for (partSeq in blockMd5s.indices) {
                val offset = partSeq * chunkSize
                val len = min(chunkSize, bytes.size - offset).coerceAtLeast(0)
                val slice = if (offset == 0 && len == bytes.size) bytes else bytes.copyOfRange(offset, offset + len)
                val uploadUrl = "${CloudDriveOpenApiParser.BAIDU_PCS_BASE}/rest/2.0/pcs/superfile2".toHttpUrlOrNull()!!
                    .newBuilder()
                    .addQueryParameter("method", "upload")
                    .addQueryParameter("access_token", token)
                    .addQueryParameter("type", "tmpfile")
                    .addQueryParameter("path", fullTargetPath)
                    .addQueryParameter("uploadid", pre.uploadId)
                    .addQueryParameter("partseq", partSeq.toString())
                    .build()
                val multipart = MultipartBody.Builder()
                    .setType(MultipartBody.FORM)
                    .addFormDataPart(
                        "file",
                        safeName,
                        slice.toRequestBody("application/octet-stream".toMediaType())
                    )
                    .build()
                executeSameOrigin(
                    Request.Builder().url(uploadUrl).header("User-Agent", "pan.baidu.com").post(multipart).build()
                ).use { resp ->
                    if (!resp.isSuccessful) {
                        error("百度网盘分片 ${partSeq + 1}/${blockMd5s.size} 上传失败 (HTTP ${resp.code})")
                    }
                }
            }

            // Step 3: Finalize create
            val createUrl = "${CloudDriveOpenApiParser.BAIDU_XPAN_BASE}/rest/2.0/xpan/file".toHttpUrlOrNull()!!
                .newBuilder()
                .addQueryParameter("method", "create")
                .addQueryParameter("access_token", token)
                .build()
            val createForm = FormBody.Builder()
                .add("path", fullTargetPath)
                .add("size", bytes.size.toString())
                .add("isdir", "0")
                .add("rtype", "1")
                .add("uploadid", pre.uploadId)
                .add("block_list", blockListJson)
                .build()
            val createJson = executeSameOrigin(
                Request.Builder().url(createUrl).header("User-Agent", "pan.baidu.com").post(createForm).build()
            ).use { resp ->
                val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
                if (!resp.isSuccessful && body.isBlank()) error("百度网盘创建文件失败 (HTTP ${resp.code})")
                body
            }
            CloudDriveOpenApiParser.parseBaiduCreateResultJson(createJson).getOrThrow()
        }
        return logicalTarget
    }

    private fun downloadBaiduOpenApiFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dstFile: File,
        token: String
    ): File {
        val downloadUrl = if (item.providerFileId.trim().matches(Regex("""^\d+$"""))) {
            val metaUrl = "${CloudDriveOpenApiParser.BAIDU_XPAN_BASE}/rest/2.0/xpan/multimedia".toHttpUrlOrNull()!!
                .newBuilder()
                .addQueryParameter("method", "filemetas")
                .addQueryParameter("access_token", token)
                .addQueryParameter("fsids", "[${item.providerFileId.trim()}]")
                .addQueryParameter("dlink", "1")
                .build()
            val metaJson = executeSameOrigin(
                Request.Builder().url(metaUrl).header("User-Agent", "pan.baidu.com").get().build()
            ).use { resp ->
                val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
                if (!resp.isSuccessful && body.isBlank()) error("获取百度网盘下载地址失败 (HTTP ${resp.code})")
                body
            }
            val dlink = CloudDriveOpenApiParser.parseBaiduFileMetasDownloadUrlJson(metaJson).getOrThrow()
            val parsed = dlink.toHttpUrlOrNull() ?: error("百度网盘返回的下载链接格式无效")
            parsed.newBuilder().addQueryParameter("access_token", token).build().toString()
        } else {
            val fullPath = baiduFullPath(source, item.remotePath)
            "${CloudDriveOpenApiParser.BAIDU_PCS_BASE}/rest/2.0/pcs/file".toHttpUrlOrNull()!!
                .newBuilder()
                .addQueryParameter("method", "download")
                .addQueryParameter("access_token", token)
                .addQueryParameter("path", fullPath)
                .build()
                .toString()
        }
        streamSignedHttpsDownload(downloadUrl, dstFile, customUserAgent = "pan.baidu.com")
        return dstFile
    }

    private fun streamSignedHttpsDownload(
        initialUrl: String,
        dstFile: File,
        customUserAgent: String?
    ) {
        var currentUrl = initialUrl.toHttpUrlOrNull() ?: error("云盘下载地址无效")
        val requireHttps = currentUrl.scheme == "https"
        var finalResp: Response? = null
        try {
            for (hop in 0..5) {
                val reqBuilder = Request.Builder().url(currentUrl).get()
                if (!customUserAgent.isNullOrBlank()) {
                    reqBuilder.header("User-Agent", customUserAgent)
                }
                val resp = httpClient.newCall(reqBuilder.build()).execute()
                if (resp.code in setOf(301, 302, 303, 307, 308)) {
                    val loc = resp.header("Location")
                    resp.close()
                    if (loc.isNullOrBlank() || hop == 5) error("云盘下载重定向无效或次数过多")
                    val next = currentUrl.resolve(loc) ?: error("云盘下载重定向地址无效")
                    if (requireHttps && next.scheme != "https") {
                        error("已拦截不安全的下载协议降级")
                    }
                    if (next.scheme !in setOf("http", "https")) {
                        error("云盘下载协议不受支持")
                    }
                    currentUrl = next
                } else {
                    finalResp = resp
                    break
                }
            }
            val resp = finalResp ?: error("未能获取云盘文件流")
            resp.use { r ->
                if (!r.isSuccessful) error("下载云盘文件失败 (HTTP ${r.code})")
                val body = r.body ?: error("云盘返回空文件内容")
                val declared = body.contentLength()
                if (declared > MAX_CLOUD_DOWNLOAD_BYTES) {
                    error("文件体积超过 80 MB 单次下载安全上限")
                }
                body.byteStream().use { ins ->
                    FileOutputStream(dstFile).use { fos ->
                        val buf = ByteArray(16_384)
                        var total = 0L
                        while (true) {
                            val n = ins.read(buf)
                            if (n <= 0) break
                            total += n
                            if (total > MAX_CLOUD_DOWNLOAD_BYTES) {
                                error("文件体积超过 80 MB 单次下载安全上限")
                            }
                            fos.write(buf, 0, n)
                        }
                    }
                }
            }
        } catch (t: Throwable) {
            runCatching { finalResp?.close() }
            runCatching { dstFile.delete() }
            throw t
        }
    }

    private fun containsUnsafeTraversal(raw: String): Boolean {
        if (raw.contains('\u0000') || raw.contains('\r') || raw.contains('\n')) return true
        val low = raw.lowercase(Locale.ROOT)
        if ("%2e" in low || "%2f" in low || "%5c" in low) return true
        return raw.replace('\\', '/').split('/').any { it == ".." }
    }

    private fun requireHttpUrl(raw: String): HttpUrl {
        val u = raw.trim().toHttpUrlOrNull() ?: error("网盘/WebDAV 服务地址无效，请输入合法的 http:// 或 https:// 地址")
        if (u.scheme !in setOf("http", "https")) error("仅支持 http:// 或 https:// 地址")
        return u
    }

    private fun buildAuthHeader(source: MediaSourceConfig): String {
        if (source.username.isBlank() && source.secret.isBlank()) return ""
        if (source.username.contains('\r') || source.username.contains('\n') ||
            source.secret.contains('\r') || source.secret.contains('\n')
        ) {
            error("网盘账号或密码包含非法换行符")
        }
        return Credentials.basic(source.username, source.secret)
    }

    private fun executeSameOrigin(req: Request, maxHops: Int = 3): Response {
        var cur = req
        val origin = "${cur.url.scheme}://${cur.url.host}:${cur.url.port}"
        for (hop in 0..maxHops) {
            val resp = httpClient.newCall(cur).execute()
            if (resp.code !in setOf(301, 302, 303, 307, 308)) return resp
            val loc = resp.header("Location")
            resp.close()
            if (loc.isNullOrBlank() || hop == maxHops) error("服务端重定向无效或次数过多")
            val next = cur.url.resolve(loc) ?: error("重定向目标地址无效")
            val nextOrigin = "${next.scheme}://${next.host}:${next.port}"
            if (!nextOrigin.equals(origin, ignoreCase = true)) {
                error("已拦截跨源重定向以保护凭据安全")
            }
            cur = cur.newBuilder().url(next).build()
        }
        error("网络请求重定向超限")
    }

    private fun resolveWebDavRootPrefix(baseUrl: HttpUrl, rootPath: String): String {
        val decodedBaseSegs = baseUrl.pathSegments.filter { it.isNotEmpty() }
        val basePath = if (decodedBaseSegs.isEmpty()) "/" else "/" + decodedBaseSegs.joinToString("/")
        val normRoot = DocScannerAlgorithms.normalizeRemoteDir(rootPath)
        return when {
            normRoot == "/" -> basePath
            basePath == "/" -> normRoot
            normRoot.equals(basePath, ignoreCase = true) || normRoot.startsWith("$basePath/", ignoreCase = true) -> normRoot
            else -> DocScannerAlgorithms.normalizeRemoteDir("$basePath$normRoot")
        }
    }

    private fun buildWebDavFullUrl(baseUrl: HttpUrl, fullServerPath: String, trailingSlash: Boolean): String {
        val segs = DocScannerAlgorithms.normalizeRemoteDir(fullServerPath)
            .split('/')
            .filter { it.isNotEmpty() }
        val b = HttpUrl.Builder()
            .scheme(baseUrl.scheme)
            .host(baseUrl.host)
            .port(baseUrl.port)
        segs.forEach { b.addPathSegment(it) }
        if (trailingSlash) b.addPathSegment("")
        return b.build().toString()
    }

    private fun combineLogicalPath(rootPrefix: String, logicalPath: String): String {
        val normLogical = DocScannerAlgorithms.normalizeRemoteDir(logicalPath)
        if (rootPrefix == "/") return normLogical
        if (normLogical == "/") return rootPrefix
        if (normLogical.equals(rootPrefix, ignoreCase = true) || normLogical.startsWith("$rootPrefix/", ignoreCase = true)) {
            return normLogical
        }
        return DocScannerAlgorithms.normalizeRemoteDir("$rootPrefix$normLogical")
    }

    private fun stripRootPrefix(serverPath: String, rootPrefix: String): String {
        val norm = DocScannerAlgorithms.normalizeRemoteDir(serverPath)
        if (rootPrefix == "/") return norm
        return when {
            norm.equals(rootPrefix, ignoreCase = true) -> "/"
            norm.startsWith("$rootPrefix/", ignoreCase = true) ->
                DocScannerAlgorithms.normalizeRemoteDir(norm.substring(rootPrefix.length))
            else -> norm
        }
    }

    private fun guessMimeType(ext: String, isDirectory: Boolean): String {
        if (isDirectory) return "inode/directory"
        return when (ext.lowercase(Locale.ROOT)) {
            "pdf" -> "application/pdf"
            "docx" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            "doc" -> "application/msword"
            "xlsx" -> "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            "xls" -> "application/vnd.ms-excel"
            "pptx" -> "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            "csv" -> "text/csv"
            "txt" -> "text/plain"
            "md" -> "text/markdown"
            "jpg", "jpeg" -> "image/jpeg"
            "png" -> "image/png"
            "webp" -> "image/webp"
            "gif" -> "image/gif"
            else -> "application/octet-stream"
        }
    }

    private fun parseHttpDateMs(raw: String?): Long {
        if (raw.isNullOrBlank()) return 0L
        val patterns = listOf(
            "EEE, dd MMM yyyy HH:mm:ss zzz",
            "yyyy-MM-dd'T'HH:mm:ss'Z'",
            "yyyy-MM-dd'T'HH:mm:ssXXX"
        )
        for (pat in patterns) {
            val parsed = runCatching {
                SimpleDateFormat(pat, Locale.US).apply {
                    timeZone = TimeZone.getTimeZone("GMT")
                }.parse(raw.trim())?.time
            }.getOrNull()
            if (parsed != null) return parsed
        }
        return 0L
    }

    private fun readBoundedText(resp: Response, maxBytes: Int): String {
        val body = resp.body ?: return ""
        val declared = body.contentLength()
        if (declared > maxBytes.toLong()) error("服务端返回内容超出安全上限")
        val out = ByteArrayOutputStream()
        body.byteStream().use { ins ->
            val buf = ByteArray(16_384)
            var total = 0
            while (true) {
                val n = ins.read(buf)
                if (n <= 0) break
                total += n
                if (total > maxBytes) error("服务端返回内容超出安全上限")
                out.write(buf, 0, n)
            }
        }
        return out.toString(Charsets.UTF_8.name())
    }

    private fun parseWebDavDocItems(
        xml: String,
        sourceId: String,
        rootPrefix: String,
        currentServerDir: String
    ): List<CloudDriveDocItem> {
        if (xml.isBlank() || xml.length > MAX_PROPFIND_XML_BYTES) return emptyList()
        if (xml.contains("<!DOCTYPE", ignoreCase = true) || xml.contains("<!ENTITY", ignoreCase = true)) {
            return emptyList()
        }
        val factory = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
            isExpandEntityReferences = false
            runCatching { isXIncludeAware = false }
            runCatching { setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
            runCatching { setFeature("http://xml.org/sax/features/external-general-entities", false) }
            runCatching { setFeature("http://xml.org/sax/features/external-parameter-entities", false) }
        }
        val doc = runCatching {
            val builder = factory.newDocumentBuilder()
            builder.setEntityResolver { _, _ -> InputSource(StringReader("")) }
            builder.parse(InputSource(StringReader(xml)))
        }.getOrNull() ?: return emptyList()

        val normCurDir = DocScannerAlgorithms.normalizeRemoteDir(currentServerDir)
        val responses = doc.getElementsByTagNameNS("*", "response")
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until responses.length) {
            val respEl = responses.item(i) as? Element ?: continue
            val rawHref = respEl.getElementsByTagNameNS("*", "href").item(0)?.textContent?.trim() ?: continue
            if (rawHref.isEmpty()) continue
            val decoded = runCatching { URLDecoder.decode(rawHref, "UTF-8") }.getOrDefault(rawHref)
            if (containsUnsafeTraversal(decoded)) continue
            val pathOnly = decoded.replace(HTTP_SCHEME_PREFIX_RE, "")
            val normServerPath = DocScannerAlgorithms.normalizeRemoteDir(pathOnly)
            if (normServerPath.equals(normCurDir, ignoreCase = true) || normServerPath == "/") continue

            val hasCollection = respEl.getElementsByTagNameNS("*", "collection").length > 0
            val isDir = hasCollection || rawHref.endsWith("/")
            val name = normServerPath.substringAfterLast('/')
            if (name.isEmpty()) continue
            val logicalPath = stripRootPrefix(normServerPath, rootPrefix)
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val size = respEl.getElementsByTagNameNS("*", "getcontentlength").item(0)?.textContent?.trim()?.toLongOrNull() ?: 0L
            val modMs = parseHttpDateMs(respEl.getElementsByTagNameNS("*", "getlastmodified").item(0)?.textContent)
            val mime = respEl.getElementsByTagNameNS("*", "getcontenttype").item(0)?.textContent?.trim()
                ?.takeIf { it.isNotEmpty() } ?: guessMimeType(ext, isDir)

            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_dav_${logicalPath.hashCode()}_$i",
                    sourceId = sourceId,
                    name = name,
                    remotePath = logicalPath,
                    isDirectory = isDir,
                    sizeBytes = size.coerceAtLeast(0L),
                    modifiedMs = modMs,
                    mimeType = mime,
                    extension = ext
                )
            )
        }
        return out.sortedWith(
            compareByDescending<CloudDriveDocItem> { it.isDirectory }
                .thenBy { it.name.lowercase(Locale.ROOT) }
        )
    }

    private fun resolveSmbTargetUrl(source: MediaSourceConfig, logicalPath: String, isDir: Boolean): String {
        val base = MediaSourceClient.normalizeSmbUrl(source.endpoint)
        if (base.isEmpty()) error("SMB 共享地址格式无效，请使用 smb://主机/共享名/")
        if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(logicalPath)) {
            error("SMB 路径包含非法字符")
        }
        val normRoot = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath).trim('/')
        val normPath = DocScannerAlgorithms.normalizeRemoteDir(logicalPath).trim('/')
        val combined = listOf(normRoot, normPath).filter { it.isNotEmpty() }.joinToString("/")
        val raw = if (combined.isEmpty()) base else "$base$combined"
        return if (isDir) raw.trimEnd('/') + "/" else raw.trimEnd('/')
    }

    private fun listWebDavDirectoryInternal(source: MediaSourceConfig, normDir: String): List<CloudDriveDocItem> {
        val baseUrl = requireHttpUrl(source.endpoint)
        if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(normDir)) {
            error("路径包含非法遍历片段")
        }
        val rootPrefix = resolveWebDavRootPrefix(baseUrl, source.rootPath)
        val fullDirPath = combineLogicalPath(rootPrefix, normDir)
        val targetUrl = buildWebDavFullUrl(baseUrl, fullDirPath, trailingSlash = true)
        val auth = buildAuthHeader(source)
        val propfindBody = """<?xml version="1.0" encoding="utf-8"?><D:propfind xmlns:D="DAV:"><D:allprop/></D:propfind>"""
            .toRequestBody("application/xml; charset=utf-8".toMediaType())
        val req = Request.Builder()
            .url(targetUrl)
            .method("PROPFIND", propfindBody)
            .header("Depth", "1")
            .apply { if (auth.isNotEmpty()) header("Authorization", auth) }
            .build()
        val xml = executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful && resp.code != 207) {
                error("网盘目录读取失败 (HTTP ${resp.code})")
            }
            readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
        }
        return parseWebDavDocItems(xml, source.id, rootPrefix, fullDirPath)
    }

    private fun uploadWebDavFileInternal(
        source: MediaSourceConfig,
        normDir: String,
        logicalTarget: String,
        bytes: ByteArray,
        mimeType: String
    ): String {
        val baseUrl = requireHttpUrl(source.endpoint)
        if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(normDir)) {
            error("上传目录路径包含非法片段")
        }
        val rootPrefix = resolveWebDavRootPrefix(baseUrl, source.rootPath)
        val fullTargetPath = combineLogicalPath(rootPrefix, logicalTarget)
        val targetUrl = buildWebDavFullUrl(baseUrl, fullTargetPath, trailingSlash = false)
        val auth = buildAuthHeader(source)
        val mediaType = runCatching { mimeType.toMediaType() }
            .getOrDefault("application/octet-stream".toMediaType())
        val req = Request.Builder()
            .url(targetUrl)
            .put(bytes.toRequestBody(mediaType))
            .apply { if (auth.isNotEmpty()) header("Authorization", auth) }
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful && resp.code !in setOf(200, 201, 204)) {
                error("上传到网盘失败 (HTTP ${resp.code})")
            }
        }
        return logicalTarget
    }

    private fun downloadWebDavFileInternal(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dstFile: File
    ): File {
        val baseUrl = requireHttpUrl(source.endpoint)
        if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(item.remotePath)) {
            error("下载路径包含非法片段")
        }
        val rootPrefix = resolveWebDavRootPrefix(baseUrl, source.rootPath)
        val fullTargetPath = combineLogicalPath(rootPrefix, item.remotePath)
        val targetUrl = buildWebDavFullUrl(baseUrl, fullTargetPath, trailingSlash = false)
        val auth = buildAuthHeader(source)
        val req = Request.Builder()
            .url(targetUrl)
            .get()
            .apply { if (auth.isNotEmpty()) header("Authorization", auth) }
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) error("下载网盘文件失败 (HTTP ${resp.code})")
            val body = resp.body ?: error("网盘返回空文件内容")
            val declared = body.contentLength()
            if (declared > MAX_CLOUD_DOWNLOAD_BYTES) {
                error("文件体积超过 80 MB 单次下载安全上限")
            }
            body.byteStream().use { ins ->
                FileOutputStream(dstFile).use { fos ->
                    val buf = ByteArray(16_384)
                    var total = 0L
                    while (true) {
                        val n = ins.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_CLOUD_DOWNLOAD_BYTES) {
                            error("文件体积超过 80 MB 单次下载安全上限")
                        }
                        fos.write(buf, 0, n)
                    }
                }
            }
        }
        return dstFile
    }

    suspend fun listCloudDriveDirectory(
        source: MediaSourceConfig,
        remoteDir: String = "/",
        context: Context? = null
    ): Result<List<CloudDriveDocItem>> = withContext(Dispatchers.IO) {
        runCatching {
            val normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
            when (source.kind) {
                MediaSourceKind.ALIYUN_DRIVE -> {
                    if (CloudDriveOpenApiParser.isAliyunOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        listAliyunOpenApiDirectory(source, normDir, token)
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.BAIDU_NETDISK -> {
                    if (CloudDriveOpenApiParser.isBaiduOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        listBaiduOpenApiDirectory(source, normDir, token)
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.ONE_DRIVE -> {
                    if (CloudOAuthPkceEngine.isOneDriveGraphEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        listOneDriveGraphDirectory(source, normDir, token)
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST -> {
                    listWebDavDirectoryInternal(source, normDir)
                }

                MediaSourceKind.QUARK_DRIVE -> {
                    if (CloudOAuthPkceEngine.isQuarkOpenApiEndpoint(source.endpoint) && source.secret.isNotBlank()) {
                        listQuarkDriveDirectory(source, normDir, resolveCloudAccessToken(context, source))
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.TIANYI_CLOUD -> {
                    if (CloudOAuthPkceEngine.isTianyiOpenApiEndpoint(source.endpoint)) {
                        listTianyiCloudDirectory(source, normDir, resolveCloudAccessToken(context, source))
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.DRIVE_115 -> {
                    if (CloudOAuthPkceEngine.isDrive115ApiEndpoint(source.endpoint)) {
                        listDrive115Directory(source, normDir, resolveCloudAccessToken(context, source))
                    } else {
                        listWebDavDirectoryInternal(source, normDir)
                    }
                }

                MediaSourceKind.GOOGLE_DRIVE -> {
                    listGoogleDriveDirectory(source, normDir, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.DROPBOX -> {
                    listDropboxDirectory(source, normDir, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.SMB -> {
                    val dirUrl = resolveSmbTargetUrl(source, normDir, isDir = true)
                    val ctx = MediaSourceClient.createSmbContext(source.username, source.secret)
                    var dir: SmbFile? = null
                    try {
                        dir = SmbFile(dirUrl, ctx)
                        val children = dir.listFiles() ?: emptyArray()
                        try {
                            children.mapIndexedNotNull { idx, f ->
                                val isDir = f.isDirectory
                                val cleanName = f.name.trimEnd('/')
                                if (cleanName.isEmpty() || cleanName == "." || cleanName == "..") {
                                    null
                                } else {
                                    val childLogical = if (normDir == "/") "/$cleanName" else "$normDir/$cleanName"
                                    val ext = if (isDir) "" else cleanName.substringAfterLast('.', "").lowercase(Locale.ROOT)
                                    CloudDriveDocItem(
                                        id = "${source.id}_smb_${childLogical.hashCode()}_$idx",
                                        sourceId = source.id,
                                        name = cleanName,
                                        remotePath = childLogical,
                                        isDirectory = isDir,
                                        sizeBytes = if (isDir) 0L else runCatching { f.length() }.getOrDefault(0L),
                                        modifiedMs = runCatching { f.lastModified() }.getOrDefault(0L),
                                        mimeType = guessMimeType(ext, isDir),
                                        extension = ext
                                    )
                                }
                            }.sortedWith(
                                compareByDescending<CloudDriveDocItem> { it.isDirectory }
                                    .thenBy { it.name.lowercase(Locale.ROOT) }
                            )
                        } finally {
                            children.forEach { runCatching { it.close() } }
                        }
                    } finally {
                        runCatching { dir?.close() }
                        runCatching { ctx.close() }
                    }
                }

                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN -> {
                    listEmbyJellyfinDocuments(source)
                }

                MediaSourceKind.LOCAL_DEVICE ->
                    error("请在网盘来源中选择阿里云盘、百度网盘、OneDrive、夸克、天翼、115、Google Drive、Dropbox、WebDAV 或 SMB/Emby/Jellyfin 共享以浏览云端目录")
            }
        }
    }

    suspend fun uploadFileToCloudDrive(
        source: MediaSourceConfig,
        remoteDir: String,
        fileName: String,
        bytes: ByteArray,
        mimeType: String,
        context: Context? = null
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val safeName = sanitizeFileName(fileName, "PinShot_${System.currentTimeMillis()}.bin")
            val normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
            val logicalTarget = if (normDir == "/") "/$safeName" else "$normDir/$safeName"

            when (source.kind) {
                MediaSourceKind.ALIYUN_DRIVE -> {
                    if (CloudDriveOpenApiParser.isAliyunOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        uploadAliyunOpenApiFile(source, normDir, safeName, bytes, token)
                    } else {
                        uploadWebDavFileInternal(source, normDir, logicalTarget, bytes, mimeType)
                    }
                }

                MediaSourceKind.BAIDU_NETDISK -> {
                    if (CloudDriveOpenApiParser.isBaiduOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        uploadBaiduOpenApiFile(source, normDir, safeName, bytes, token)
                    } else {
                        uploadWebDavFileInternal(source, normDir, logicalTarget, bytes, mimeType)
                    }
                }

                MediaSourceKind.ONE_DRIVE -> {
                    if (CloudOAuthPkceEngine.isOneDriveGraphEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        uploadOneDriveGraphFile(source, normDir, safeName, bytes, mimeType, token)
                    } else {
                        uploadWebDavFileInternal(source, normDir, logicalTarget, bytes, mimeType)
                    }
                }

                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST -> {
                    uploadWebDavFileInternal(source, normDir, logicalTarget, bytes, mimeType)
                }

                MediaSourceKind.QUARK_DRIVE,
                MediaSourceKind.TIANYI_CLOUD,
                MediaSourceKind.DRIVE_115 -> {
                    if (source.endpoint.contains("/dav", ignoreCase = true) || source.username.isNotBlank()) {
                        uploadWebDavFileInternal(source, normDir, logicalTarget, bytes, mimeType)
                    } else {
                        uploadGenericBearerFile(source, logicalTarget, safeName, bytes, mimeType, resolveCloudAccessToken(context, source))
                    }
                }

                MediaSourceKind.GOOGLE_DRIVE -> {
                    uploadGoogleDriveFile(safeName, bytes, mimeType, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.DROPBOX -> {
                    uploadDropboxFile(source, logicalTarget, bytes, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.SMB -> {
                    val fileUrl = resolveSmbTargetUrl(source, logicalTarget, isDir = false)
                    val ctx = MediaSourceClient.createSmbContext(source.username, source.secret)
                    var smbFile: SmbFile? = null
                    try {
                        smbFile = SmbFile(fileUrl, ctx)
                        smbFile.outputStream.use { os -> os.write(bytes) }
                        logicalTarget
                    } finally {
                        runCatching { smbFile?.close() }
                        runCatching { ctx.close() }
                    }
                }

                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN, MediaSourceKind.LOCAL_DEVICE ->
                    error("当前来源不支持文档上传，请选择阿里云盘、百度网盘、OneDrive、WebDAV、网盘聚合或 SMB 共享")
            }
        }
    }

    suspend fun downloadCloudDriveFile(
        context: Context,
        source: MediaSourceConfig,
        item: CloudDriveDocItem
    ): Result<File> = withContext(Dispatchers.IO) {
        runCatching {
            if (item.isDirectory) error("无法直接下载文件夹，请进入目录选择文件")
            val dlDir = File(context.filesDir, "pinshot_studio/exports/cloud_downloads").apply { mkdirs() }
            val safeName = sanitizeFileName(item.name, "cloud_${System.currentTimeMillis()}.${item.extension.ifEmpty { "bin" }}")
            val dstFile = File(dlDir, safeName)

            when (source.kind) {
                MediaSourceKind.ALIYUN_DRIVE -> {
                    if (CloudDriveOpenApiParser.isAliyunOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        downloadAliyunOpenApiFile(source, item, dstFile, token)
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.BAIDU_NETDISK -> {
                    if (CloudDriveOpenApiParser.isBaiduOpenApiEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        downloadBaiduOpenApiFile(source, item, dstFile, token)
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.ONE_DRIVE -> {
                    if (CloudOAuthPkceEngine.isOneDriveGraphEndpoint(source.endpoint)) {
                        val token = resolveCloudAccessToken(context, source)
                        downloadOneDriveGraphFile(source, item, dstFile, token)
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST -> {
                    downloadWebDavFileInternal(source, item, dstFile)
                }

                MediaSourceKind.QUARK_DRIVE -> {
                    if (CloudOAuthPkceEngine.isQuarkOpenApiEndpoint(source.endpoint) && source.secret.isNotBlank()) {
                        downloadQuarkDriveFile(item, dstFile, resolveCloudAccessToken(context, source))
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.TIANYI_CLOUD -> {
                    if (CloudOAuthPkceEngine.isTianyiOpenApiEndpoint(source.endpoint)) {
                        downloadTianyiOr115File(source, item, dstFile, resolveCloudAccessToken(context, source))
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.DRIVE_115 -> {
                    if (CloudOAuthPkceEngine.isDrive115ApiEndpoint(source.endpoint)) {
                        downloadTianyiOr115File(source, item, dstFile, resolveCloudAccessToken(context, source))
                    } else {
                        downloadWebDavFileInternal(source, item, dstFile)
                    }
                }

                MediaSourceKind.GOOGLE_DRIVE -> {
                    downloadGoogleDriveFile(item, dstFile, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.DROPBOX -> {
                    downloadDropboxFile(source, item, dstFile, resolveCloudAccessToken(context, source))
                }

                MediaSourceKind.SMB -> {
                    val fileUrl = resolveSmbTargetUrl(source, item.remotePath, isDir = false)
                    val ctx = MediaSourceClient.createSmbContext(source.username, source.secret)
                    var smbFile: SmbFile? = null
                    try {
                        smbFile = SmbFile(fileUrl, ctx)
                        smbFile.inputStream.use { ins ->
                            FileOutputStream(dstFile).use { fos ->
                                val buf = ByteArray(16_384)
                                var total = 0L
                                while (true) {
                                    val n = ins.read(buf)
                                    if (n <= 0) break
                                    total += n
                                    if (total > MAX_CLOUD_DOWNLOAD_BYTES) {
                                        error("文件体积超过 80 MB 单次下载安全上限")
                                    }
                                    fos.write(buf, 0, n)
                                }
                            }
                        }
                        dstFile
                    } finally {
                        runCatching { smbFile?.close() }
                        runCatching { ctx.close() }
                    }
                }

                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN -> {
                    downloadEmbyJellyfinDocument(source, item, dstFile)
                }

                MediaSourceKind.LOCAL_DEVICE ->
                    error("当前来源不支持文档下载，请选择网盘、WebDAV、SMB 或 Emby/Jellyfin 共享")
            }
        }
    }

    // =========================================================================
    // 6. OneDrive Microsoft Graph, OAuth 2.0 PKCE + Auto Refresh & DocVault Sync
    // =========================================================================

    private fun buildOneDriveGraphChildrenUrl(fullDir: String): HttpUrl {
        val norm = DocScannerAlgorithms.normalizeRemoteDir(fullDir)
        val base = "https://graph.microsoft.com/v1.0/me/drive/root".toHttpUrlOrNull()!!
        return if (norm == "/") {
            base.newBuilder().addPathSegment("children").addQueryParameter("\$top", "200").build()
        } else {
            val b = HttpUrl.Builder().scheme("https").host("graph.microsoft.com")
                .addPathSegment("v1.0").addPathSegment("me").addPathSegment("drive")
            val encodedPath = norm.split('/').filter { it.isNotEmpty() }.joinToString("/")
            b.addPathSegment("root:$encodedPath:").addPathSegment("children")
                .addQueryParameter("\$top", "200")
                .build()
        }
    }

    private fun listOneDriveGraphDirectory(
        source: MediaSourceConfig,
        normDir: String,
        token: String
    ): List<CloudDriveDocItem> {
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        val fullDir = combineLogicalPath(rootNorm, normDir)
        val url = buildOneDriveGraphChildrenUrl(fullDir)
        val req = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .header("Accept", "application/json")
            .get()
            .build()
        val json = executeSameOrigin(req).use { resp ->
            val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && body.isBlank()) error("OneDrive 目录读取失败 (HTTP ${resp.code})")
            body
        }
        return CloudOAuthPkceEngine.parseOneDriveFileListJson(json, source.id, normDir).getOrThrow()
    }

    private fun uploadOneDriveGraphFile(
        source: MediaSourceConfig,
        normDir: String,
        safeName: String,
        bytes: ByteArray,
        mimeType: String,
        token: String
    ): String {
        val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
        val logicalTarget = if (normDir == "/") "/$safeName" else "$normDir/$safeName"
        val fullTarget = combineLogicalPath(rootNorm, logicalTarget).trimStart('/')
        val url = HttpUrl.Builder()
            .scheme("https")
            .host("graph.microsoft.com")
            .addPathSegment("v1.0")
            .addPathSegment("me")
            .addPathSegment("drive")
            .addPathSegment("root:/$fullTarget:")
            .addPathSegment("content")
            .build()
        val mt = runCatching { mimeType.toMediaType() }.getOrDefault("application/octet-stream".toMediaType())
        val req = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .put(bytes.toRequestBody(mt))
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) {
                val errBody = readBoundedText(resp, 32_768)
                error("OneDrive 上传失败 (HTTP ${resp.code})：${errBody.take(160)}")
            }
        }
        return logicalTarget
    }

    private fun downloadOneDriveGraphFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dstFile: File,
        token: String
    ): File {
        val url = if (item.providerFileId.isNotBlank()) {
            "https://graph.microsoft.com/v1.0/me/drive/items/${item.providerFileId}/content".toHttpUrlOrNull()!!
        } else {
            val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
            val full = combineLogicalPath(rootNorm, item.remotePath).trimStart('/')
            HttpUrl.Builder().scheme("https").host("graph.microsoft.com")
                .addPathSegment("v1.0").addPathSegment("me").addPathSegment("drive")
                .addPathSegment("root:/$full:").addPathSegment("content").build()
        }
        val req = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .get()
            .build()
        val resp = httpClient.newCall(req).execute()
        if (resp.code in setOf(301, 302, 303, 307, 308)) {
            val loc = resp.header("Location")
            resp.close()
            if (loc.isNullOrBlank()) error("OneDrive 未返回有效下载地址")
            streamSignedHttpsDownload(loc, dstFile, customUserAgent = null)
        } else {
            resp.use { r ->
                if (!r.isSuccessful) error("OneDrive 下载失败 (HTTP ${r.code})")
                val body = r.body ?: error("OneDrive 返回空文件内容")
                body.byteStream().use { ins ->
                    FileOutputStream(dstFile).use { fos ->
                        val buf = ByteArray(16_384)
                        var total = 0L
                        while (true) {
                            val n = ins.read(buf)
                            if (n <= 0) break
                            total += n
                            if (total > MAX_CLOUD_DOWNLOAD_BYTES) error("文件超过 80 MB 单次下载上限")
                            fos.write(buf, 0, n)
                        }
                    }
                }
            }
        }
        return dstFile
    }

    /**
     * Binds an ephemeral local loopback listener `http://127.0.0.1:<port>/oauth/callback`
     * (when `customRedirectUri` is blank) and generates a PKCE S256 session.
     */
    fun createOAuthPkceLoopbackSession(
        provider: CloudOAuthProvider,
        clientId: String,
        customRedirectUri: String = ""
    ): Pair<CloudOAuthPkceSession, ServerSocket?> {
        val useLoopback = customRedirectUri.isBlank() ||
            customRedirectUri.startsWith("http://127.0.0.1", ignoreCase = true) ||
            customRedirectUri.startsWith("http://localhost", ignoreCase = true)
        val server = if (useLoopback && customRedirectUri.isBlank()) {
            runCatching { ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")) }.getOrNull()
        } else null
        val redirect = when {
            customRedirectUri.isNotBlank() -> customRedirectUri.trim()
            server != null -> "http://127.0.0.1:${server.localPort}/oauth/callback"
            else -> "http://127.0.0.1:53682/oauth/callback"
        }
        val session = CloudOAuthPkceEngine.createPkceSession(
            provider = provider,
            clientId = clientId,
            redirectUri = redirect
        )
        return session to server
    }

    fun launchOAuthAuthorizeInBrowser(context: Context, authorizeUrl: String): Result<Unit> = runCatching {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(authorizeUrl)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }

    suspend fun awaitLoopbackOAuthCode(
        serverSocket: ServerSocket,
        session: CloudOAuthPkceSession,
        timeoutMs: Int = 90_000
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            serverSocket.use { srv ->
                srv.soTimeout = timeoutMs.coerceIn(5_000, 180_000)
                srv.accept().use { sock ->
                    sock.soTimeout = 10_000
                    val reader = BufferedReader(InputStreamReader(sock.getInputStream(), StandardCharsets.UTF_8))
                    val reqLine = reader.readLine().orEmpty()
                    val rawTarget = reqLine.split(' ').getOrNull(1).orEmpty()
                    val html = "<!DOCTYPE html><html><head><meta charset=\"UTF-8\"/></head>" +
                        "<body style=\"font-family:sans-serif;text-align:center;padding:36px\">" +
                        "<h2>网盘授权已完成</h2><p>请直接切回瞬贴应用继续同步文档。</p></body></html>"
                    val htmlBytes = html.toByteArray(StandardCharsets.UTF_8)
                    val httpResp = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=UTF-8\r\n" +
                        "Content-Length: ${htmlBytes.size}\r\nConnection: close\r\n\r\n"
                    sock.getOutputStream().apply {
                        write(httpResp.toByteArray(StandardCharsets.US_ASCII))
                        write(htmlBytes)
                        flush()
                    }
                    CloudOAuthPkceEngine.parseRedirectCallbackOrCode(
                        callbackUrlOrCode = "http://127.0.0.1$rawTarget",
                        expectedState = session.state
                    ).getOrThrow()
                }
            }
        }
    }

    suspend fun exchangeOAuthCodeForTokens(
        context: Context,
        sourceId: String,
        session: CloudOAuthPkceSession,
        callbackUrlOrCode: String,
        clientSecret: String = ""
    ): Result<CloudOAuthTokenBundle> = withContext(Dispatchers.IO) {
        runCatching {
            val code = CloudOAuthPkceEngine.parseRedirectCallbackOrCode(callbackUrlOrCode, session.state).getOrThrow()
            val req = when (session.provider) {
                CloudOAuthProvider.ALIYUN_DRIVE -> {
                    val payload = JSONObject().apply {
                        put("client_id", session.clientId)
                        if (clientSecret.isNotBlank()) put("client_secret", clientSecret.trim())
                        put("grant_type", "authorization_code")
                        put("code", code)
                        put("code_verifier", session.codeVerifier)
                    }
                    Request.Builder()
                        .url(session.provider.tokenEndpoint)
                        .post(payload.toString().toRequestBody("application/json; charset=utf-8".toMediaType()))
                        .build()
                }
                CloudOAuthProvider.BAIDU_NETDISK -> {
                    val url = session.provider.tokenEndpoint.toHttpUrlOrNull()!!.newBuilder()
                        .addQueryParameter("grant_type", "authorization_code")
                        .addQueryParameter("code", code)
                        .addQueryParameter("client_id", session.clientId)
                        .addQueryParameter("client_secret", clientSecret.trim())
                        .addQueryParameter("redirect_uri", session.redirectUri)
                        .addQueryParameter("code_verifier", session.codeVerifier)
                        .build()
                    Request.Builder().url(url).get().build()
                }
                CloudOAuthProvider.ONE_DRIVE,
                CloudOAuthProvider.QUARK_DRIVE,
                CloudOAuthProvider.TIANYI_CLOUD,
                CloudOAuthProvider.DRIVE_115,
                CloudOAuthProvider.GOOGLE_DRIVE,
                CloudOAuthProvider.DROPBOX -> {
                    val form = FormBody.Builder()
                        .add("client_id", session.clientId)
                        .add("grant_type", "authorization_code")
                        .add("code", code)
                        .add("redirect_uri", session.redirectUri)
                        .add("code_verifier", session.codeVerifier)
                        .apply { if (clientSecret.isNotBlank()) add("client_secret", clientSecret.trim()) }
                        .build()
                    Request.Builder().url(session.provider.tokenEndpoint).post(form).build()
                }
            }
            val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, 256 * 1024) }
            val bundle = CloudOAuthPkceEngine.parseOAuthTokenResponseJson(
                provider = session.provider,
                json = json,
                clientId = session.clientId,
                clientSecret = clientSecret.trim(),
                redirectUri = session.redirectUri
            ).getOrThrow()
            saveOAuthTokenBundle(context, sourceId, bundle)
            bundle
        }
    }

    private fun refreshOAuthTokenBundleBlocking(
        context: Context,
        sourceId: String,
        bundle: CloudOAuthTokenBundle
    ): Result<CloudOAuthTokenBundle> = runCatching {
        if (bundle.refreshToken.isBlank()) error("缺少 refresh_token，无法自动续期")
        if (bundle.clientId.isBlank()) error("缺少 client_id，无法自动续期")
        val req = when (bundle.provider) {
            CloudOAuthProvider.ALIYUN_DRIVE -> {
                val payload = JSONObject().apply {
                    put("client_id", bundle.clientId)
                    if (bundle.clientSecret.isNotBlank()) put("client_secret", bundle.clientSecret)
                    put("grant_type", "refresh_token")
                    put("refresh_token", bundle.refreshToken)
                }
                Request.Builder()
                    .url(bundle.provider.tokenEndpoint)
                    .post(payload.toString().toRequestBody("application/json; charset=utf-8".toMediaType()))
                    .build()
            }
            CloudOAuthProvider.BAIDU_NETDISK -> {
                val url = bundle.provider.tokenEndpoint.toHttpUrlOrNull()!!.newBuilder()
                    .addQueryParameter("grant_type", "refresh_token")
                    .addQueryParameter("refresh_token", bundle.refreshToken)
                    .addQueryParameter("client_id", bundle.clientId)
                    .addQueryParameter("client_secret", bundle.clientSecret)
                    .build()
                Request.Builder().url(url).get().build()
            }
            CloudOAuthProvider.ONE_DRIVE,
            CloudOAuthProvider.QUARK_DRIVE,
            CloudOAuthProvider.TIANYI_CLOUD,
            CloudOAuthProvider.DRIVE_115,
            CloudOAuthProvider.GOOGLE_DRIVE,
            CloudOAuthProvider.DROPBOX -> {
                val form = FormBody.Builder()
                    .add("client_id", bundle.clientId)
                    .add("grant_type", "refresh_token")
                    .add("refresh_token", bundle.refreshToken)
                    .apply { if (bundle.clientSecret.isNotBlank()) add("client_secret", bundle.clientSecret) }
                    .build()
                Request.Builder().url(bundle.provider.tokenEndpoint).post(form).build()
            }
        }
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, 256 * 1024) }
        val refreshed = CloudOAuthPkceEngine.parseOAuthTokenResponseJson(
            provider = bundle.provider,
            json = json,
            fallbackRefreshToken = bundle.refreshToken,
            clientId = bundle.clientId,
            clientSecret = bundle.clientSecret,
            redirectUri = bundle.redirectUri
        ).getOrThrow()
        saveOAuthTokenBundle(context, sourceId, refreshed)
        refreshed
    }

    suspend fun refreshOAuthTokenNow(
        context: Context,
        sourceId: String
    ): Result<CloudOAuthTokenBundle> = withContext(Dispatchers.IO) {
        val existing = loadOAuthTokenBundle(context, sourceId)
            ?: return@withContext Result.failure(IllegalStateException("当前网盘源尚未绑定 OAuth 自动续期令牌"))
        refreshOAuthTokenBundleBlocking(context, sourceId, existing)
    }

    private fun ensureCloudVaultFolderExists(
        context: Context,
        source: MediaSourceConfig,
        vaultDir: String
    ) {
        val normVault = DocScannerAlgorithms.normalizeRemoteDir(vaultDir)
        if (normVault == "/") return
        val folderName = normVault.substringAfterLast('/')
        when (source.kind) {
            MediaSourceKind.ALIYUN_DRIVE -> {
                if (CloudDriveOpenApiParser.isAliyunOpenApiEndpoint(source.endpoint)) {
                    val token = resolveCloudAccessToken(context, source)
                    val base = requireTrustedAliyunBase(source.endpoint)
                    val driveId = resolveAliyunDriveId(base, source, token)
                    val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
                    val parentFull = computeLogicalParent(combineLogicalPath(rootNorm, normVault))
                    val parentId = runCatching { resolveAliyunPathToFileId(base, source.id, driveId, parentFull, token) }.getOrDefault("root")
                    val payload = JSONObject().apply {
                        put("drive_id", driveId)
                        put("parent_file_id", parentId)
                        put("name", folderName)
                        put("type", "folder")
                        put("check_name_mode", "refuse")
                    }
                    runCatching { postAliyunJson(base, "/adrive/v1.0/openFile/create", token, payload) }
                } else {
                    ensureWebDavFolderInternal(source, normVault)
                }
            }
            MediaSourceKind.ONE_DRIVE -> {
                if (CloudOAuthPkceEngine.isOneDriveGraphEndpoint(source.endpoint)) {
                    val token = resolveCloudAccessToken(context, source)
                    val rootNorm = DocScannerAlgorithms.normalizeRemoteDir(source.rootPath)
                    val parentFull = computeLogicalParent(combineLogicalPath(rootNorm, normVault))
                    val childrenUrl = buildOneDriveGraphChildrenUrl(parentFull)
                    val payload = JSONObject().apply {
                        put("name", folderName)
                        put("folder", JSONObject())
                        put("@microsoft.graph.conflictBehavior", "replace")
                    }
                    val req = Request.Builder()
                        .url(childrenUrl)
                        .header("Authorization", "Bearer $token")
                        .post(payload.toString().toRequestBody("application/json; charset=utf-8".toMediaType()))
                        .build()
                    runCatching { executeSameOrigin(req).close() }
                } else {
                    ensureWebDavFolderInternal(source, normVault)
                }
            }
            MediaSourceKind.BAIDU_NETDISK -> {
                if (!CloudDriveOpenApiParser.isBaiduOpenApiEndpoint(source.endpoint)) {
                    ensureWebDavFolderInternal(source, normVault)
                } else {
                    val token = resolveCloudAccessToken(context, source)
                    val fullDir = baiduFullPath(source, normVault)
                    val url = "${CloudDriveOpenApiParser.BAIDU_XPAN_BASE}/rest/2.0/xpan/file".toHttpUrlOrNull()!!
                        .newBuilder().addQueryParameter("method", "create").addQueryParameter("access_token", token).build()
                    val form = FormBody.Builder()
                        .add("path", fullDir)
                        .add("isdir", "1")
                        .add("rtype", "0")
                        .build()
                    runCatching {
                        executeSameOrigin(Request.Builder().url(url).header("User-Agent", "pan.baidu.com").post(form).build()).close()
                    }
                }
            }
            MediaSourceKind.WEB_DAV, MediaSourceKind.CLOUD_ALIST, MediaSourceKind.QUARK_DRIVE -> {
                ensureWebDavFolderInternal(source, normVault)
            }
            MediaSourceKind.SMB -> {
                runCatching {
                    val dirUrl = resolveSmbTargetUrl(source, normVault, isDir = true)
                    val ctx = MediaSourceClient.createSmbContext(source.username, source.secret)
                    var smbDir: SmbFile? = null
                    try {
                        smbDir = SmbFile(dirUrl, ctx)
                        if (!smbDir.exists()) smbDir.mkdirs()
                    } finally {
                        runCatching { smbDir?.close() }
                        runCatching { ctx.close() }
                    }
                }
            }
            else -> Unit
        }
    }

    private fun computeLogicalParent(path: String): String {
        val norm = DocScannerAlgorithms.normalizeRemoteDir(path).trimEnd('/')
        if (norm.isEmpty() || norm == "/") return "/"
        val idx = norm.lastIndexOf('/')
        return if (idx <= 0) "/" else norm.substring(0, idx)
    }

    private fun ensureWebDavFolderInternal(source: MediaSourceConfig, normDir: String) {
        runCatching {
            val baseUrl = requireHttpUrl(source.endpoint)
            val rootPrefix = resolveWebDavRootPrefix(baseUrl, source.rootPath)
            val fullDir = combineLogicalPath(rootPrefix, normDir)
            val targetUrl = buildWebDavFullUrl(baseUrl, fullDir, trailingSlash = true)
            val auth = buildAuthHeader(source)
            val req = Request.Builder()
                .url(targetUrl)
                .method("MKCOL", null)
                .apply { if (auth.isNotEmpty()) header("Authorization", auth) }
                .build()
            executeSameOrigin(req).close()
        }
    }

    // -------------------------------------------------------------------------
    // 6B. Quark, Tianyi Cloud, 115 Drive, Google Drive, Dropbox & Emby/Jellyfin Doc Connectors
    // -------------------------------------------------------------------------

    private fun listGoogleDriveDirectory(source: MediaSourceConfig, normDir: String, token: String): List<CloudDriveDocItem> {
        val url = "https://www.googleapis.com/drive/v3/files".toHttpUrlOrNull()!!.newBuilder()
            .addQueryParameter("pageSize", "100")
            .addQueryParameter("fields", "files(id,name,mimeType,size,modifiedTime)")
            .addQueryParameter("q", "trashed = false")
            .build()
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").get().build()
        val json = executeSameOrigin(req).use { resp ->
            val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && body.isBlank()) error("Google Drive 目录读取失败 (HTTP ${resp.code})")
            body
        }
        return CloudOAuthPkceEngine.parseGoogleDriveFileListJson(json, source.id, normDir).getOrThrow()
    }

    private fun uploadGoogleDriveFile(safeName: String, bytes: ByteArray, mimeType: String, token: String): String {
        val url = "https://www.googleapis.com/upload/drive/v3/files?uploadType=media".toHttpUrlOrNull()!!
        val mt = runCatching { mimeType.toMediaType() }.getOrDefault("application/octet-stream".toMediaType())
        val req = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .header("X-Upload-Content-Name", safeName)
            .post(bytes.toRequestBody(mt))
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) error("Google Drive 上传失败 (HTTP ${resp.code})")
        }
        return "/$safeName"
    }

    private fun downloadGoogleDriveFile(item: CloudDriveDocItem, dstFile: File, token: String): File {
        require(item.providerFileId.isNotBlank()) { "缺少 Google Drive 文件 ID" }
        val url = "https://www.googleapis.com/drive/v3/files/${item.providerFileId}?alt=media"
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").get().build()
        streamAuthorizedDownload(req, dstFile, "Google Drive 下载")
        return dstFile
    }

    private fun listDropboxDirectory(source: MediaSourceConfig, normDir: String, token: String): List<CloudDriveDocItem> {
        val full = combineLogicalPath(DocScannerAlgorithms.normalizeRemoteDir(source.rootPath), normDir)
        val dbxPath = if (full == "/") "" else full
        val payload = JSONObject().apply {
            put("path", dbxPath)
            put("recursive", false)
            put("limit", 200)
        }.toString()
        val req = Request.Builder()
            .url("https://api.dropboxapi.com/2/files/list_folder")
            .header("Authorization", "Bearer $token")
            .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
            .build()
        val json = executeSameOrigin(req).use { resp ->
            val body = readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
            if (!resp.isSuccessful && body.isBlank()) error("Dropbox 目录读取失败 (HTTP ${resp.code})")
            body
        }
        return CloudOAuthPkceEngine.parseDropboxFileListJson(json, source.id, normDir).getOrThrow()
    }

    private fun uploadDropboxFile(source: MediaSourceConfig, logicalTarget: String, bytes: ByteArray, token: String): String {
        val full = combineLogicalPath(DocScannerAlgorithms.normalizeRemoteDir(source.rootPath), logicalTarget)
        val apiArg = JSONObject().apply {
            put("path", full)
            put("mode", "overwrite")
            put("autorename", true)
        }.toString()
        val req = Request.Builder()
            .url("https://content.dropboxapi.com/2/files/upload")
            .header("Authorization", "Bearer $token")
            .header("Dropbox-API-Arg", apiArg)
            .post(bytes.toRequestBody("application/octet-stream".toMediaType()))
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) error("Dropbox 上传失败 (HTTP ${resp.code})")
        }
        return logicalTarget
    }

    private fun downloadDropboxFile(source: MediaSourceConfig, item: CloudDriveDocItem, dstFile: File, token: String): File {
        val dbxPath = item.providerFileId.ifBlank { combineLogicalPath(DocScannerAlgorithms.normalizeRemoteDir(source.rootPath), item.remotePath) }
        val apiArg = JSONObject().apply { put("path", dbxPath) }.toString()
        val req = Request.Builder()
            .url("https://content.dropboxapi.com/2/files/download")
            .header("Authorization", "Bearer $token")
            .header("Dropbox-API-Arg", apiArg)
            .post(ByteArray(0).toRequestBody("application/octet-stream".toMediaType()))
            .build()
        streamAuthorizedDownload(req, dstFile, "Dropbox 下载")
        return dstFile
    }

    private fun listQuarkDriveDirectory(source: MediaSourceConfig, normDir: String, token: String): List<CloudDriveDocItem> {
        val base = source.endpoint.trim().trimEnd('/').ifBlank { "https://drive-pc.quark.cn" }
        val url = "$base/1/clouddrive/file/sort".toHttpUrlOrNull()!!.newBuilder()
            .addQueryParameter("pdir_fid", "0")
            .addQueryParameter("_size", "100")
            .build()
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").get().build()
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, MAX_PROPFIND_XML_BYTES) }
        return CloudOAuthPkceEngine.parseQuarkOrDomesticCloudListJson(json, source.id, normDir, "qk").getOrThrow()
    }

    private fun downloadQuarkDriveFile(item: CloudDriveDocItem, dstFile: File, token: String): File {
        require(item.providerFileId.isNotBlank()) { "缺少夸克网盘文件 ID" }
        val body = JSONObject().apply { put("fids", JSONArray(listOf(item.providerFileId))) }.toString()
        val req = Request.Builder()
            .url("https://drive-pc.quark.cn/1/clouddrive/file/download")
            .header("Authorization", "Bearer $token")
            .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
            .build()
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, 128 * 1024) }
        val arr = JSONObject(json.ifBlank { "{}" }).optJSONArray("data")
        val dlUrl = arr?.optJSONObject(0)?.optString("download_url", "").orEmpty()
        require(dlUrl.startsWith("http")) { "夸克网盘未返回有效下载地址" }
        streamSignedHttpsDownload(dlUrl, dstFile, customUserAgent = null)
        return dstFile
    }

    private fun listTianyiCloudDirectory(source: MediaSourceConfig, normDir: String, token: String): List<CloudDriveDocItem> {
        val base = source.endpoint.trim().trimEnd('/').ifBlank { "https://cloud.189.cn" }
        val url = "$base/api/open/file/listFiles.action".toHttpUrlOrNull()!!.newBuilder()
            .addQueryParameter("folderId", "-11")
            .addQueryParameter("pageSize", "100")
            .build()
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").header("Accept", "application/json;charset=UTF-8").get().build()
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, MAX_PROPFIND_XML_BYTES) }
        return CloudOAuthPkceEngine.parseQuarkOrDomesticCloudListJson(json, source.id, normDir, "ty").getOrThrow()
    }

    private fun listDrive115Directory(source: MediaSourceConfig, normDir: String, token: String): List<CloudDriveDocItem> {
        val base = source.endpoint.trim().trimEnd('/').ifBlank { "https://proapi.115.com" }
        val url = "$base/open/ufile/files".toHttpUrlOrNull()!!.newBuilder()
            .addQueryParameter("cid", "0")
            .addQueryParameter("limit", "100")
            .build()
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").get().build()
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, MAX_PROPFIND_XML_BYTES) }
        return CloudOAuthPkceEngine.parseQuarkOrDomesticCloudListJson(json, source.id, normDir, "115").getOrThrow()
    }

    private fun downloadTianyiOr115File(source: MediaSourceConfig, item: CloudDriveDocItem, dstFile: File, token: String): File {
        require(item.providerFileId.isNotBlank()) { "缺少云盘文件 ID" }
        val base = source.endpoint.trim().trimEnd('/')
        val url = if (source.kind == MediaSourceKind.TIANYI_CLOUD) {
            "$base/api/open/file/getFileDownloadUrl.action?fileId=${item.providerFileId}"
        } else {
            "$base/open/ufile/downurl?pick_code=${item.providerFileId}"
        }
        val req = Request.Builder().url(url).header("Authorization", "Bearer $token").get().build()
        val json = executeSameOrigin(req).use { resp -> readBoundedText(resp, 128 * 1024) }
        val obj = JSONObject(json.ifBlank { "{}" })
        val dlUrl = obj.optString("fileDownloadUrl", obj.optJSONObject("data")?.optString("url", "").orEmpty()).trim()
        require(dlUrl.startsWith("http")) { "${source.kind.label}未返回有效下载地址" }
        streamSignedHttpsDownload(dlUrl, dstFile, customUserAgent = null)
        return dstFile
    }

    private fun uploadGenericBearerFile(source: MediaSourceConfig, logicalTarget: String, safeName: String, bytes: ByteArray, mimeType: String, token: String): String {
        val base = source.endpoint.trim().trimEnd('/')
        val mt = runCatching { mimeType.toMediaType() }.getOrDefault("application/octet-stream".toMediaType())
        val req = Request.Builder()
            .url("$base/upload/${safeName}")
            .header("Authorization", "Bearer $token")
            .put(bytes.toRequestBody(mt))
            .build()
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) error("${source.kind.label}上传失败 (HTTP ${resp.code})")
        }
        return logicalTarget
    }

    private fun listEmbyJellyfinDocuments(source: MediaSourceConfig): List<CloudDriveDocItem> {
        val base = requireHttpUrl(source.endpoint).toString().trimEnd('/')
        val token = source.secret.trim()
        val userReq = Request.Builder().url("$base/Users").header("X-Emby-Token", token).get().build()
        val userId = executeSameOrigin(userReq).use { resp ->
            if (!resp.isSuccessful) error("Emby/Jellyfin 认证失败 (HTTP ${resp.code})")
            val arr = JSONArray(readBoundedText(resp, 256 * 1024).ifBlank { "[]" })
            if (arr.length() == 0) error("未找到 Emby/Jellyfin 用户")
            arr.getJSONObject(0).getString("Id")
        }
        val itemsReq = Request.Builder()
            .url("$base/Users/$userId/Items?Recursive=true&IncludeItemTypes=Book,Photo,Video,Audio&Fields=Path,DateCreated&Limit=200")
            .header("X-Emby-Token", token)
            .get()
            .build()
        val json = executeSameOrigin(itemsReq).use { resp ->
            if (!resp.isSuccessful) error("读取媒体库文件失败 (HTTP ${resp.code})")
            readBoundedText(resp, MAX_PROPFIND_XML_BYTES)
        }
        val arr = JSONObject(json.ifBlank { "{}" }).optJSONArray("Items") ?: JSONArray()
        return buildList {
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val id = o.optString("Id", "").trim()
                if (id.isEmpty()) continue
                val path = o.optString("Path", o.optString("Name", "file"))
                val fname = path.replace('\\', '/').substringAfterLast('/').ifBlank { o.optString("Name", "item_$id") }
                val ext = fname.substringAfterLast('.', "").lowercase(Locale.ROOT)
                add(
                    CloudDriveDocItem(
                        id = "${source.id}_emby_$id",
                        sourceId = source.id,
                        name = fname,
                        remotePath = "/$fname",
                        isDirectory = false,
                        sizeBytes = o.optLong("Size", 0L),
                        modifiedMs = 0L,
                        mimeType = guessMimeType(ext, false),
                        extension = ext,
                        providerFileId = id
                    )
                )
            }
        }
    }

    private fun downloadEmbyJellyfinDocument(source: MediaSourceConfig, item: CloudDriveDocItem, dstFile: File): File {
        require(item.providerFileId.isNotBlank()) { "缺少 Emby/Jellyfin 文件 ID" }
        val base = requireHttpUrl(source.endpoint).toString().trimEnd('/')
        val req = Request.Builder()
            .url("$base/Items/${item.providerFileId}/Download")
            .header("X-Emby-Token", source.secret.trim())
            .get()
            .build()
        streamAuthorizedDownload(req, dstFile, "Emby/Jellyfin 文档下载")
        return dstFile
    }

    private fun streamAuthorizedDownload(req: Request, dstFile: File, actionLabel: String) {
        executeSameOrigin(req).use { resp ->
            if (!resp.isSuccessful) error("${actionLabel}失败 (HTTP ${resp.code})")
            val body = resp.body ?: error("${actionLabel}返回空数据")
            body.byteStream().use { ins ->
                FileOutputStream(dstFile).use { fos ->
                    val buf = ByteArray(16_384)
                    var total = 0L
                    while (true) {
                        val n = ins.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_CLOUD_DOWNLOAD_BYTES) error("文件体积超过 80 MB 安全上限")
                        fos.write(buf, 0, n)
                    }
                }
            }
        }
    }

    /**
     * 1-Tap Bidirectional `/PinShot-DocVault/` document synchronization between
     * local exported documents and the connected Cloud Drive / NAS source.
     */
    suspend fun syncDocVaultBidirectional(
        context: Context,
        source: MediaSourceConfig,
        vaultDir: String = CloudOAuthPkceEngine.DOC_VAULT_REMOTE_DIR
    ): Result<DocVaultSyncReport> = withContext(Dispatchers.IO) {
        runCatching {
            val normVault = if (source.rootPath.endsWith("PinShot-DocVault", ignoreCase = true)) {
                "/"
            } else {
                DocScannerAlgorithms.normalizeRemoteDir(vaultDir)
            }
            ensureCloudVaultFolderExists(context, source, normVault)

            val remoteItems = listCloudDriveDirectory(source, normVault, context).getOrDefault(emptyList())
            val localConverted = loadConvertedFiles(context)
            val localFiles = localConverted.mapNotNull { rec ->
                val f = File(rec.filePath)
                if (!f.isFile) null else LocalVaultSyncFile(
                    fileName = f.name,
                    localPath = f.absolutePath,
                    sizeBytes = f.length(),
                    modifiedMs = f.lastModified(),
                    mimeType = CloudDriveOpenApiParser.guessDocMimeType(f.extension, isDirectory = false)
                )
            }.distinctBy { it.fileName }

            val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            val syncSnapKey = "vault_sync_snap_${source.id}"
            val lastSnapJson = runCatching { JSONObject(prefs.getString(syncSnapKey, "{}") ?: "{}") }.getOrDefault(JSONObject())
            val lastSizes = HashMap<String, Long>()
            for (k in lastSnapJson.keys()) {
                lastSizes[k] = lastSnapJson.optLong(k, -1L)
            }

            val plan = CloudOAuthPkceEngine.planBidirectionalVaultSync(localFiles, remoteItems, lastSizes)
            var uploaded = 0
            var downloaded = 0
            var skipped = 0
            var conflicts = 0
            val nextSnap = JSONObject()

            for (step in plan) {
                when (step.action) {
                    VaultSyncActionKind.SKIP_UP_TO_DATE -> {
                        skipped++
                        step.localFile?.let { nextSnap.put(step.fileName, it.sizeBytes) }
                    }
                    VaultSyncActionKind.UPLOAD_TO_CLOUD -> {
                        val loc = step.localFile ?: continue
                        val bytes = File(loc.localPath).readBytes()
                        uploadFileToCloudDrive(source, normVault, step.targetFileName, bytes, loc.mimeType, context).getOrThrow()
                        uploaded++
                        nextSnap.put(step.targetFileName, bytes.size.toLong())
                    }
                    VaultSyncActionKind.UPLOAD_CONFLICT_COPY -> {
                        val loc = step.localFile ?: continue
                        val bytes = File(loc.localPath).readBytes()
                        uploadFileToCloudDrive(source, normVault, step.targetFileName, bytes, loc.mimeType, context).getOrThrow()
                        conflicts++
                        uploaded++
                        nextSnap.put(step.targetFileName, bytes.size.toLong())
                    }
                    VaultSyncActionKind.DOWNLOAD_TO_LOCAL -> {
                        val rem = step.remoteItem ?: continue
                        val dlFile = downloadCloudDriveFile(context, source, rem).getOrThrow()
                        val bytes = dlFile.readBytes()
                        val ext = rem.extension.ifBlank { rem.name.substringAfterLast('.', "pdf") }
                        saveExportedFile(context, bytes, rem.name, ext, "文档库同步")
                        downloaded++
                        nextSnap.put(rem.name, bytes.size.toLong())
                    }
                }
            }

            prefs.edit().putString(syncSnapKey, nextSnap.toString()).apply()
            val displayVault = if (normVault == "/") source.rootPath else normVault
            val summary = "双向同步完成（$displayVault）：上传 $uploaded 份 · 下载 $downloaded 份 · 已最新 $skipped 份" +
                if (conflicts > 0) " · 保留冲突副本 $conflicts 份" else ""
            DocVaultSyncReport(
                vaultDir = displayVault,
                uploadedCount = uploaded,
                downloadedCount = downloaded,
                skippedCount = skipped,
                conflictCount = conflicts,
                summary = summary
            )
        }
    }

    // =========================================================================
    // 7. Offline Office -> PDF Reverse Converter (High-DPI PdfDocument Canvas)
    // =========================================================================

    suspend fun convertOfficeUriToPdf(
        context: Context,
        officeUri: Uri,
        fileNameHint: String = ""
    ): Result<Pair<ByteArray, ParsedOfficeDocument>> = withContext(Dispatchers.IO) {
        runCatching {
            val rawName = fileNameHint.ifBlank { queryUriFileName(context, officeUri).ifBlank { "办公文档.docx" } }
            val rawBytes = context.contentResolver.openInputStream(officeUri)?.use { it.readBytes() }
                ?: error("无法读取所选办公文档")
            val parsed = OfficeReverseDocumentParser.parseOfficeArchive(rawBytes, rawName).getOrThrow()
            val pdfBytes = renderParsedOfficeToPdfBytes(parsed).getOrThrow()
            pdfBytes to parsed
        }
    }

    fun renderParsedOfficeToPdfBytes(parsed: ParsedOfficeDocument): Result<ByteArray> = runCatching {
        when (parsed.format) {
            OfficeFormatKind.DOCX -> renderDocxAstToPdfBytes(parsed)
            OfficeFormatKind.XLSX -> renderXlsxAstToPdfBytes(parsed)
            OfficeFormatKind.PPTX -> renderPptxAstToPdfBytes(parsed)
        }
    }

    private fun wrapTextLines(text: String, paint: Paint, maxWidth: Float): List<String> {
        if (text.isEmpty()) return listOf("")
        val widthCap = maxWidth.coerceAtLeast(24f)
        val out = mutableListOf<String>()
        for (rawLine in text.replace("\r\n", "\n").split('\n')) {
            if (rawLine.isEmpty()) {
                out.add("")
                continue
            }
            var idx = 0
            while (idx < rawLine.length) {
                val taken = paint.breakText(rawLine, idx, rawLine.length, true, widthCap, null).coerceAtLeast(1)
                out.add(rawLine.substring(idx, idx + taken))
                idx += taken
            }
        }
        return out.ifEmpty { listOf("") }
    }

    private fun parseColorSafe(hex: String, fallback: Int = Color.parseColor("#0F172A")): Int =
        runCatching { Color.parseColor(if (hex.startsWith("#")) hex else "#$hex") }.getOrDefault(fallback)

    private fun renderDocxAstToPdfBytes(parsed: ParsedOfficeDocument): ByteArray {
        val pageW = 595
        val pageH = 842
        val marginX = 44f
        val marginTop = 52f
        val marginBot = 50f
        val fullW = pageW - marginX * 2f
        val colGap = 22f
        val twoCol = parsed.twoColumnLayout
        val colW = if (twoCol) (fullW - colGap) * 0.5f else fullW

        val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#94A3B8")
            style = Paint.Style.STROKE
            strokeWidth = 0.9f
        }
        val headerFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#EFF6FF")
            style = Paint.Style.FILL
        }
        val altFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#F8FAFC")
            style = Paint.Style.FILL
        }
        val formulaBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#F1F5F9")
            style = Paint.Style.FILL
        }
        val footerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#64748B")
            textSize = 9f
            textAlign = Paint.Align.CENTER
        }

        val pdf = PdfDocument()
        try {
            var pageNum = 1
            var page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
            var canvas = page.canvas
            canvas.drawColor(Color.WHITE)
            var activeCol = 0
            var y = marginTop

            fun startNextPage() {
                canvas.drawText("${parsed.title} · 第 $pageNum 页", pageW * 0.5f, pageH - 22f, footerPaint)
                pdf.finishPage(page)
                pageNum++
                page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                canvas = page.canvas
                canvas.drawColor(Color.WHITE)
                activeCol = 0
                y = marginTop
            }

            fun advanceColumnOrPage(neededH: Float) {
                if (y + neededH <= pageH - marginBot) return
                if (twoCol && activeCol == 0) {
                    activeCol = 1
                    y = marginTop
                } else {
                    startNextPage()
                }
            }

            for (para in parsed.paragraphs) {
                if (para.pageBreakBefore && y > marginTop + 4f) {
                    startNextPage()
                }
                if (para.text.isBlank()) continue
                val spanFull = !twoCol || para.headingLevel == 1
                if (spanFull && activeCol == 1) {
                    startNextPage()
                }
                val availW = if (spanFull) fullW else colW
                val xLeft = if (spanFull || activeCol == 0) marginX else marginX + colW + colGap

                val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = parseColorSafe(para.colorHex)
                    textSize = para.fontSizePt.coerceIn(8.5f, 26f)
                    typeface = when {
                        para.isFormula -> Typeface.create(Typeface.SERIF, Typeface.ITALIC)
                        para.bold -> Typeface.DEFAULT_BOLD
                        else -> Typeface.DEFAULT
                    }
                }
                val lines = wrapTextLines(para.text, paint, if (para.isFormula) availW - 16f else availW)
                val lineH = paint.fontSpacing * 1.32f
                if (para.isFormula) {
                    val boxH = lines.size * lineH + 12f
                    advanceColumnOrPage(boxH)
                    val curX = if (spanFull || activeCol == 0) marginX else marginX + colW + colGap
                    val rect = RectF(curX, y - paint.fontSpacing * 0.78f, curX + availW, y - paint.fontSpacing * 0.78f + boxH)
                    canvas.drawRoundRect(rect, 6f, 6f, formulaBgPaint)
                    for (ln in lines) {
                        canvas.drawText(ln, curX + 8f, y + 3f, paint)
                        y += lineH
                    }
                    y += 10f
                } else {
                    for (ln in lines) {
                        advanceColumnOrPage(lineH)
                        val curX = if (spanFull || activeCol == 0) marginX else marginX + colW + colGap
                        val drawX = if (para.alignCenter) curX + (availW - paint.measureText(ln)) * 0.5f else curX
                        canvas.drawText(ln, drawX.coerceAtLeast(curX), y, paint)
                        y += lineH
                    }
                    y += if (para.headingLevel > 0) 8f else 5f
                }
            }

            // Render Tables across full width
            if (parsed.tables.isNotEmpty()) {
                if (activeCol == 1) startNextPage()
                for (tbl in parsed.tables) {
                    y = drawRecognizedTableOnPdfPages(
                        pdf = pdf,
                        currentPageHolder = arrayOf(page),
                        pageNumHolder = intArrayOf(pageNum),
                        pageW = pageW,
                        pageH = pageH,
                        marginX = marginX,
                        marginTop = marginTop,
                        marginBot = marginBot,
                        startY = y + 8f,
                        table = tbl,
                        headerFillPaint = headerFillPaint,
                        altFillPaint = altFillPaint,
                        borderPaint = borderPaint,
                        footerPaint = footerPaint,
                        docTitle = parsed.title
                    ).also { (newPage, newNum, _) ->
                        page = newPage
                        canvas = page.canvas
                        pageNum = newNum
                    }.third + 14f
                }
            }

            // Render Embedded Images
            for (img in parsed.images) {
                val bmp = BitmapFactory.decodeByteArray(img.bytes, 0, img.bytes.size) ?: continue
                try {
                    if (activeCol == 1) startNextPage()
                    val maxImgW = fullW
                    val maxImgH = pageH - marginTop - marginBot - 24f
                    val rawW = if (img.widthPt > 10f) img.widthPt else bmp.width * 0.5f
                    val rawH = if (img.heightPt > 10f) img.heightPt else bmp.height * 0.5f
                    val sc = min(1f, min(maxImgW / max(1f, rawW), maxImgH / max(1f, rawH)))
                    val dw = rawW * sc
                    val dh = rawH * sc
                    if (y + dh > pageH - marginBot) startNextPage()
                    val left = marginX + (fullW - dw) * 0.5f
                    canvas.drawBitmap(bmp, null, RectF(left, y, left + dw, y + dh), Paint(Paint.FILTER_BITMAP_FLAG))
                    y += dh + 12f
                } finally {
                    bmp.recycle()
                }
            }

            canvas.drawText("${parsed.title} · 第 $pageNum 页", pageW * 0.5f, pageH - 22f, footerPaint)
            pdf.finishPage(page)
            val baos = ByteArrayOutputStream(32_768)
            pdf.writeTo(baos)
            return baos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    private fun drawRecognizedTableOnPdfPages(
        pdf: PdfDocument,
        currentPageHolder: Array<PdfDocument.Page>,
        pageNumHolder: IntArray,
        pageW: Int,
        pageH: Int,
        marginX: Float,
        marginTop: Float,
        marginBot: Float,
        startY: Float,
        table: RecognizedTable,
        headerFillPaint: Paint,
        altFillPaint: Paint,
        borderPaint: Paint,
        footerPaint: Paint,
        docTitle: String
    ): Triple<PdfDocument.Page, Int, Float> {
        var page = currentPageHolder[0]
        var canvas = page.canvas
        var pageNum = pageNumHolder[0]
        var y = startY
        val cols = max(1, max(table.columnCount, table.rows.maxOfOrNull { it.size } ?: 1))
        val tableW = pageW - marginX * 2f

        // Compute proportional column widths based on text lengths
        val weights = FloatArray(cols) { 6f }
        for (row in table.rows.take(50)) {
            for (c in 0 until cols) {
                val len = row.getOrNull(c).orEmpty().sumOf { ch -> if (ch.code > 127) 2.0 else 1.0 }.toFloat()
                if (len > weights[c]) weights[c] = min(36f, len)
            }
        }
        val weightSum = weights.sum().coerceAtLeast(1f)
        val colWidths = FloatArray(cols) { c -> (weights[c] / weightSum) * tableW }
        val colOffsets = FloatArray(cols + 1)
        for (c in 0 until cols) colOffsets[c + 1] = colOffsets[c] + colWidths[c]

        val cellPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#1E293B")
            textSize = 9.5f
        }
        val headTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#0F172A")
            textSize = 10f
            typeface = Typeface.DEFAULT_BOLD
        }

        val rowHeights = FloatArray(table.rows.size) { rIdx ->
            val p = if (rIdx == 0) headTextPaint else cellPaint
            var maxLines = 1
            for (c in 0 until cols) {
                val merge = table.mergedRegions.firstOrNull { it.startRow == rIdx && it.startCol == c }
                val spanW = if (merge != null) {
                    colOffsets[(c + merge.colSpan).coerceAtMost(cols)] - colOffsets[c]
                } else colWidths[c]
                val txt = table.rows[rIdx].getOrNull(c).orEmpty()
                if (txt.isNotEmpty()) {
                    val lns = wrapTextLines(txt, p, spanW - 10f)
                    if (lns.size > maxLines && (merge == null || merge.rowSpan == 1)) maxLines = lns.size
                }
            }
            max(20f, maxLines * p.fontSpacing * 1.25f + 8f)
        }

        for (rIdx in table.rows.indices) {
            val rh = rowHeights[rIdx]
            if (y + rh > pageH - marginBot) {
                canvas.drawText("$docTitle · 第 $pageNum 页", pageW * 0.5f, pageH - 22f, footerPaint)
                pdf.finishPage(page)
                pageNum++
                page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                canvas = page.canvas
                canvas.drawColor(Color.WHITE)
                y = marginTop
            }
            val p = if (rIdx == 0) headTextPaint else cellPaint
            for (c in 0 until cols) {
                val covering = table.mergedRegions.firstOrNull { m ->
                    rIdx in m.startRow until m.endRowExclusive && c in m.startCol until m.endColExclusive
                }
                if (covering != null && (rIdx != covering.startRow || c != covering.startCol)) {
                    continue
                }
                val cEnd = (c + (covering?.colSpan ?: 1)).coerceAtMost(cols)
                val rEnd = (rIdx + (covering?.rowSpan ?: 1)).coerceAtMost(table.rows.size)
                val cellW = colOffsets[cEnd] - colOffsets[c]
                var cellH = 0f
                for (rr in rIdx until rEnd) {
                    if (y + cellH + rowHeights[rr] <= pageH - marginBot + 1f || rr == rIdx) {
                        cellH += rowHeights[rr]
                    }
                }
                val rect = RectF(marginX + colOffsets[c], y, marginX + colOffsets[c] + cellW, y + cellH)
                when {
                    rIdx == 0 -> canvas.drawRect(rect, headerFillPaint)
                    rIdx % 2 == 0 -> canvas.drawRect(rect, altFillPaint)
                }
                canvas.drawRect(rect, borderPaint)
                val txt = table.rows[rIdx].getOrNull(c).orEmpty()
                if (txt.isNotEmpty()) {
                    val lines = wrapTextLines(txt, p, cellW - 8f)
                    var ty = rect.top + p.fontSpacing * 0.95f + 2f
                    for (ln in lines) {
                        if (ty > rect.bottom - 3f) break
                        canvas.drawText(ln, rect.left + 4f, ty, p)
                        ty += p.fontSpacing * 1.22f
                    }
                }
            }
            y += rh
        }
        return Triple(page, pageNum, y)
    }

    private fun renderXlsxAstToPdfBytes(parsed: ParsedOfficeDocument): ByteArray {
        val pageW = 842
        val pageH = 595
        val marginX = 32f
        val marginTop = 46f
        val marginBot = 36f
        val headerFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#EFF6FF"); style = Paint.Style.FILL }
        val altFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#F8FAFC"); style = Paint.Style.FILL }
        val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#94A3B8"); style = Paint.Style.STROKE; strokeWidth = 0.85f }
        val titlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#0F172A"); textSize = 14f; typeface = Typeface.DEFAULT_BOLD }
        val footerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#64748B"); textSize = 9f; textAlign = Paint.Align.CENTER }

        val pdf = PdfDocument()
        try {
            var pageNum = 1
            val sheets = parsed.sheets.ifEmpty { listOf(ParsedOfficeSheet(parsed.title, RecognizedTable(listOf(listOf("（空白工作表）")), 1))) }
            for (sheet in sheets) {
                var page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                page.canvas.drawColor(Color.WHITE)
                page.canvas.drawText("${parsed.title} · ${sheet.name}", marginX, 30f, titlePaint)
                val (endPage, endNum, _) = drawRecognizedTableOnPdfPages(
                    pdf = pdf,
                    currentPageHolder = arrayOf(page),
                    pageNumHolder = intArrayOf(pageNum),
                    pageW = pageW,
                    pageH = pageH,
                    marginX = marginX,
                    marginTop = marginTop,
                    marginBot = marginBot,
                    startY = marginTop,
                    table = sheet.table,
                    headerFillPaint = headerFillPaint,
                    altFillPaint = altFillPaint,
                    borderPaint = borderPaint,
                    footerPaint = footerPaint,
                    docTitle = "${parsed.title} - ${sheet.name}"
                )
                endPage.canvas.drawText("${sheet.name} · 第 $endNum 页", pageW * 0.5f, pageH - 16f, footerPaint)
                pdf.finishPage(endPage)
                pageNum = endNum + 1
            }
            val baos = ByteArrayOutputStream(32_768)
            pdf.writeTo(baos)
            return baos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    private fun renderPptxAstToPdfBytes(parsed: ParsedOfficeDocument): ByteArray {
        val pdf = PdfDocument()
        try {
            val slides = parsed.slides
            if (slides.isEmpty()) {
                val p = pdf.startPage(PdfDocument.PageInfo.Builder(960, 540, 1).create())
                p.canvas.drawColor(Color.WHITE)
                pdf.finishPage(p)
            } else {
                slides.forEachIndexed { idx, slide ->
                    val pw = slide.widthPt.roundToInt().coerceIn(320, 1600)
                    val ph = slide.heightPt.roundToInt().coerceIn(240, 1200)
                    val page = pdf.startPage(PdfDocument.PageInfo.Builder(pw, ph, idx + 1).create())
                    val canvas = page.canvas
                    canvas.drawColor(Color.WHITE)

                    for (img in slide.images) {
                        val bmp = BitmapFactory.decodeByteArray(img.bytes, 0, img.bytes.size) ?: continue
                        try {
                            val dst = RectF(img.xPt, img.yPt, img.xPt + img.widthPt, img.yPt + img.heightPt)
                            canvas.drawBitmap(bmp, null, dst, Paint(Paint.FILTER_BITMAP_FLAG))
                        } finally {
                            bmp.recycle()
                        }
                    }

                    val backdropPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = Color.argb(226, 255, 255, 255)
                        style = Paint.Style.FILL
                    }
                    for (sp in slide.shapes) {
                        val box = RectF(sp.xPt, sp.yPt, sp.xPt + sp.widthPt, sp.yPt + sp.heightPt)
                        if (sp.hasWhiteBackdrop) {
                            canvas.drawRoundRect(box, 4f, 4f, backdropPaint)
                        }
                        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                            color = parseColorSafe(sp.colorHex)
                            textSize = sp.fontSizePt.coerceIn(9f, 64f)
                            typeface = if (sp.bold) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
                        }
                        val wrapped = wrapTextLines(sp.text, tp, box.width() - 6f)
                        var ty = box.top + tp.fontSpacing * 0.92f
                        for (ln in wrapped) {
                            if (ty > ph - 4f) break
                            canvas.drawText(ln, box.left + 3f, ty, tp)
                            ty += tp.fontSpacing * 1.18f
                        }
                    }
                    pdf.finishPage(page)
                }
            }
            val baos = ByteArrayOutputStream(32_768)
            pdf.writeTo(baos)
            return baos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    // =========================================================================
    // 8. Interactive Visual PDF Page Editor Renderer & Vector Red Official Seal
    // =========================================================================

    fun drawOfficialSealOnCanvas(
        canvas: Canvas,
        dstRect: RectF,
        config: OfficialSealConfig
    ) {
        val sealColor = parseColorSafe(config.colorHex, Color.parseColor("#D92D20"))
        val alphaColor = Color.argb(224, Color.red(sealColor), Color.green(sealColor), Color.blue(sealColor))
        val minSide = min(dstRect.width(), dstRect.height()).coerceAtLeast(24f)
        val cx = dstRect.centerX()
        val cy = dstRect.centerY()
        val rx = dstRect.width() * 0.46f
        val ry = if (config.shape == OfficialSealShape.OVAL) dstRect.height() * 0.36f else rx

        val outerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = alphaColor
            style = Paint.Style.STROKE
            strokeWidth = max(2.2f, minSide * 0.036f)
        }
        val innerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = alphaColor
            style = Paint.Style.STROKE
            strokeWidth = max(1f, minSide * 0.012f)
        }
        canvas.drawOval(RectF(cx - rx, cy - ry, cx + rx, cy + ry), outerPaint)
        canvas.drawOval(RectF(cx - rx * 0.91f, cy - ry * 0.91f, cx + rx * 0.91f, cy + ry * 0.91f), innerPaint)

        // Center 5-pointed star
        if (config.showCenterStar) {
            val starR = min(rx, ry) * 0.27f
            val innerR = starR * 0.382f
            val starPath = Path()
            for (i in 0 until 10) {
                val r = if (i % 2 == 0) starR else innerR
                val ang = -PI / 2.0 + i * (PI / 5.0)
                val px = cx + (cos(ang) * r).toFloat()
                val py = cy - ry * 0.04f + (sin(ang) * r).toFloat()
                if (i == 0) starPath.moveTo(px, py) else starPath.lineTo(px, py)
            }
            starPath.close()
            canvas.drawPath(
                starPath,
                Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = alphaColor
                    style = Paint.Style.FILL
                }
            )
        }

        // Top radial curved unit characters
        val unitChars = config.topUnitText.trim()
        if (unitChars.isNotEmpty()) {
            val charPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = alphaColor
                typeface = Typeface.DEFAULT_BOLD
                textAlign = Paint.Align.CENTER
                textSize = (min(rx, ry) * 0.22f).coerceIn(8f, 44f)
            }
            val n = unitChars.length
            val sweepDeg = (n * 17f).coerceIn(60f, 210f)
            val startDeg = -90f - sweepDeg * 0.5f
            val stepDeg = if (n > 1) sweepDeg / (n - 1) else 0f
            val textRx = rx * 0.71f
            val textRy = ry * 0.71f
            for (i in 0 until n) {
                val deg = if (n == 1) -90f else startDeg + i * stepDeg
                val rad = deg * (PI / 180.0)
                val px = cx + (cos(rad) * textRx).toFloat()
                val py = cy + (sin(rad) * textRy).toFloat()
                canvas.save()
                canvas.translate(px, py)
                canvas.rotate(deg + 90f)
                canvas.drawText(unitChars[i].toString(), 0f, charPaint.textSize * 0.34f, charPaint)
                canvas.restore()
            }
        }

        // Bottom horizontal seal title & optional code
        val botLabel = config.bottomLabelText.trim()
        if (botLabel.isNotEmpty()) {
            val botPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = alphaColor
                typeface = Typeface.DEFAULT_BOLD
                textAlign = Paint.Align.CENTER
                textSize = (min(rx, ry) * 0.19f).coerceIn(7.5f, 36f)
            }
            canvas.drawText(botLabel, cx, cy + ry * 0.56f, botPaint)
        }
        val codeText = config.centerCodeText.trim()
        if (codeText.isNotEmpty()) {
            val codePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = alphaColor
                typeface = Typeface.MONOSPACE
                textAlign = Paint.Align.CENTER
                textSize = (min(rx, ry) * 0.13f).coerceIn(6.5f, 24f)
            }
            canvas.drawText(codeText, cx, cy + ry * 0.76f, codePaint)
        }
    }

    fun applyVisualAnnotationsToPageBitmap(
        basePage: Bitmap,
        rotationDeg: Int,
        annotations: List<PdfPageMarkupAnnotation>
    ): Bitmap {
        val normRot = ((rotationDeg % 360) + 360) % 360
        val rotated = if (normRot != 0) {
            val m = Matrix().apply { postRotate(normRot.toFloat()) }
            Bitmap.createBitmap(basePage, 0, 0, basePage.width, basePage.height, m, true)
        } else {
            basePage.copy(Bitmap.Config.ARGB_8888, true)
        }
        val mutable = if (rotated.isMutable) rotated else {
            rotated.copy(Bitmap.Config.ARGB_8888, true).also { if (rotated !== basePage) rotated.recycle() }
        }
        if (annotations.isEmpty()) return mutable

        val canvas = Canvas(mutable)
        val w = mutable.width.toFloat()
        val h = mutable.height.toFloat()
        val scaleFactor = max(1f, min(w, h) / 595f)

        for (ann in annotations) {
            val l = (min(ann.leftNorm, ann.rightNorm).coerceIn(0f, 1f) * w)
            val t = (min(ann.topNorm, ann.bottomNorm).coerceIn(0f, 1f) * h)
            val r = (max(ann.leftNorm, ann.rightNorm).coerceIn(0f, 1f) * w).coerceAtLeast(l + 4f)
            val b = (max(ann.topNorm, ann.bottomNorm).coerceIn(0f, 1f) * h).coerceAtLeast(t + 4f)
            val rect = RectF(l, t, r, b)

            when (ann.kind) {
                PdfMarkupKind.WHITEOUT_REPLACE -> {
                    val whitePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = Color.WHITE
                        style = Paint.Style.FILL
                    }
                    canvas.drawRoundRect(rect, 3f, 3f, whitePaint)
                    if (ann.replacementText.isNotBlank()) {
                        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                            color = parseColorSafe(ann.colorHex)
                            textSize = (ann.textSizeSp * scaleFactor).coerceIn(9f, 96f)
                            typeface = Typeface.DEFAULT
                        }
                        val lines = wrapTextLines(ann.replacementText, tp, rect.width() - 6f)
                        var ty = rect.top + tp.fontSpacing * 0.88f + 2f
                        for (ln in lines) {
                            canvas.drawText(ln, rect.left + 3f, ty, tp)
                            ty += tp.fontSpacing * 1.15f
                        }
                    }
                }
                PdfMarkupKind.HIGHLIGHT -> {
                    val hlPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = Color.argb(106, 250, 204, 21)
                        style = Paint.Style.FILL
                    }
                    canvas.drawRoundRect(rect, 4f, 4f, hlPaint)
                }
                PdfMarkupKind.UNDERLINE -> {
                    val ulPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = parseColorSafe(ann.colorHex, Color.parseColor("#DC2626"))
                        style = Paint.Style.STROKE
                        strokeWidth = max(2.2f, 2.5f * scaleFactor)
                        strokeCap = Paint.Cap.ROUND
                    }
                    canvas.drawLine(rect.left, rect.bottom, rect.right, rect.bottom, ulPaint)
                }
                PdfMarkupKind.OFFICIAL_SEAL -> {
                    drawOfficialSealOnCanvas(canvas, rect, ann.sealConfig ?: OfficialSealConfig())
                }
            }
        }
        return mutable
    }

    suspend fun exportVisuallyEditedPdf(
        context: Context,
        pdfUri: Uri,
        pageStates: List<PdfVisualPageState>,
        quality: Int = 90
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val activeStates = pageStates.filter { !it.deleted }
            if (activeStates.isEmpty()) error("请至少保留 1 页有效 PDF 页面")
            val q = quality.coerceIn(50, 98)
            val inputs = mutableListOf<PdfPageInput>()
            val pfd = context.contentResolver.openFileDescriptor(pdfUri, "r")
                ?: error("无法读取源 PDF 文档")
            pfd.use { fd ->
                PdfRenderer(fd).use { renderer ->
                    for (st in activeStates.take(Pdf14Exporter.MAX_PDF_PAGES)) {
                        if (st.originalPageIndex !in 0 until renderer.pageCount) continue
                        renderer.openPage(st.originalPageIndex).use { page ->
                            val rawBmp = renderSinglePdfPage(page, 1800)
                            val editedBmp = applyVisualAnnotationsToPageBitmap(rawBmp, st.rotationDeg, st.annotations)
                            try {
                                val jpg = StudioBitmapEngine.encodeBitmapBytes(editedBmp, ExportImageFormat.JPEG, q)
                                inputs.add(PdfPageInput(editedBmp.width, editedBmp.height, jpg))
                            } finally {
                                if (editedBmp !== rawBmp) editedBmp.recycle()
                                rawBmp.recycle()
                            }
                        }
                    }
                }
            }
            if (inputs.isEmpty()) error("未能生成编辑后的 PDF 页面")
            Pdf14Exporter.buildPdfFromJpegs(inputs, PdfPageSizeMode.FIT_IMAGE, marginPt = 0.0).getOrThrow()
        }
    }

    // =========================================================================
    // 9. Four Vertical Pro Tools Native Bridge
    //    (Batch Invoice Audit, Contract Anti-Tamper Diff, Object Counter, vCard Contacts)
    // =========================================================================

    private fun queryUriFileName(context: Context, uri: Uri): String {
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0).orEmpty() else ""
            }.orEmpty()
        }.getOrDefault("").ifBlank { uri.lastPathSegment?.substringAfterLast('/').orEmpty() }
    }

    suspend fun extractTextFromImageOrPdfUri(
        context: Context,
        uri: Uri,
        maxPdfPages: Int = 8
    ): Result<Pair<String, List<OcrLineBox>>> = withContext(Dispatchers.IO) {
        runCatching {
            val mime = context.contentResolver.getType(uri).orEmpty().lowercase(Locale.ROOT)
            val name = queryUriFileName(context, uri)
            val isPdf = mime.contains("pdf") || name.endsWith(".pdf", ignoreCase = true)
            if (isPdf) {
                val pages = renderPdfPagesToBitmaps(context, uri, maxPages = maxPdfPages, maxEdge = 1600).getOrThrow()
                try {
                    val res = batchRecognizeOcr(pages, pageBreak = false).getOrThrow()
                    res.formattedText.ifBlank { res.rawText } to res.lines
                } finally {
                    pages.forEach { it.recycle() }
                }
            } else {
                val bmp = StudioBitmapEngine.loadBitmapFromUri(context, uri, 2200)
                    ?: error("无法读取图片：$name")
                try {
                    val res = recognizeStructuredOcr(bmp).getOrThrow()
                    res.formattedText.ifBlank { res.rawText } to res.lines
                } finally {
                    bmp.recycle()
                }
            }
        }
    }

    suspend fun batchAuditInvoicesFromUris(
        context: Context,
        uris: List<Uri>
    ): Result<InvoiceAuditSummary> = withContext(Dispatchers.IO) {
        runCatching {
            if (uris.isEmpty()) error("请至少选择 1 张电子发票图片或 PDF")
            val parsedList = uris.take(40).mapIndexed { idx, uri ->
                val name = queryUriFileName(context, uri).ifBlank { "电子发票_${idx + 1}" }
                val (text, _) = extractTextFromImageOrPdfUri(context, uri, maxPdfPages = 2).getOrThrow()
                DocScannerAlgorithms.parseElectronicInvoice(text, name)
            }
            DocScannerAlgorithms.auditInvoiceBatch(parsedList)
        }
    }

    suspend fun compareContractsFromUris(
        context: Context,
        originalUri: Uri,
        revisedUri: Uri
    ): Result<ContractDiffReport> = withContext(Dispatchers.IO) {
        runCatching {
            val origName = queryUriFileName(context, originalUri).substringBeforeLast('.').ifBlank { "原版合同" }
            val revName = queryUriFileName(context, revisedUri).substringBeforeLast('.').ifBlank { "比对版合同" }
            val (origText, _) = extractTextFromImageOrPdfUri(context, originalUri, maxPdfPages = 15).getOrThrow()
            val (revText, _) = extractTextFromImageOrPdfUri(context, revisedUri, maxPdfPages = 15).getOrThrow()
            DocScannerAlgorithms.computeContractAntiTamperDiff(origText, revText, origName, revName)
        }
    }

    fun exportContractDiffPdf(report: ContractDiffReport): Result<ByteArray> = runCatching {
        val pageW = 842
        val pageH = 595
        val marginX = 32f
        val marginTop = 48f
        val marginBot = 36f
        val colIdxW = 46f
        val sideW = (pageW - marginX * 2f - colIdxW) * 0.5f

        val titlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#0F172A"); textSize = 15f; typeface = Typeface.DEFAULT_BOLD }
        val metaPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#334155"); textSize = 9.5f }
        val alertPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#B45309"); textSize = 9.5f; typeface = Typeface.DEFAULT_BOLD }
        val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#CBD5E1"); style = Paint.Style.STROKE; strokeWidth = 0.8f }
        val normalTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#1E293B"); textSize = 9.5f }
        val delTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#B91C1C"); textSize = 9.5f; typeface = Typeface.DEFAULT_BOLD }
        val addTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#15803D"); textSize = 9.5f; typeface = Typeface.DEFAULT_BOLD }
        val modTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.parseColor("#B45309"); textSize = 9.5f; typeface = Typeface.DEFAULT_BOLD }

        val pdf = PdfDocument()
        try {
            var pageNum = 1
            var page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
            var canvas = page.canvas
            canvas.drawColor(Color.WHITE)
            var y = 34f
            canvas.drawText("合同防篡改逐字比对报告", marginX, y, titlePaint)
            y += 16f
            canvas.drawText(
                "基准版：${report.originalTitle}  |  比对版：${report.revisedTitle}  |  一致性：${report.similarityPct}%  |  修改段：${report.modifiedClauseCount}  |  删 -${report.removedCharCount} 字 / 增 +${report.addedCharCount} 字",
                marginX, y, metaPaint
            )
            y += 14f
            for (alert in report.highRiskAlerts.take(5)) {
                canvas.drawText("【高风险预警】$alert", marginX, y, alertPaint)
                y += 13f
            }
            y += 6f

            for (row in report.rows) {
                val leftLines = wrapTextLines(row.originalText.ifBlank { "（无）" }, normalTextPaint, sideW - 10f)
                val rightLines = wrapTextLines(row.revisedText.ifBlank { "（无）" }, normalTextPaint, sideW - 10f)
                val rowH = max(leftLines.size, rightLines.size) * 13f + 10f
                if (y + rowH > pageH - marginBot) {
                    pdf.finishPage(page)
                    pageNum++
                    page = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                    canvas = page.canvas
                    canvas.drawColor(Color.WHITE)
                    y = marginTop
                }
                val bgColor = when (row.kind) {
                    ContractDiffKind.REMOVED -> Color.parseColor("#FEF2F2")
                    ContractDiffKind.ADDED -> Color.parseColor("#F0FDF4")
                    ContractDiffKind.MODIFIED -> Color.parseColor("#FFFBEB")
                    ContractDiffKind.UNCHANGED -> Color.WHITE
                }
                val bgPaint = Paint().apply { color = bgColor; style = Paint.Style.FILL }
                val rIdxRect = RectF(marginX, y, marginX + colIdxW, y + rowH)
                val rLeftRect = RectF(marginX + colIdxW, y, marginX + colIdxW + sideW, y + rowH)
                val rRightRect = RectF(marginX + colIdxW + sideW, y, marginX + colIdxW + sideW * 2f, y + rowH)
                canvas.drawRect(rIdxRect, bgPaint); canvas.drawRect(rLeftRect, bgPaint); canvas.drawRect(rRightRect, bgPaint)
                canvas.drawRect(rIdxRect, borderPaint); canvas.drawRect(rLeftRect, borderPaint); canvas.drawRect(rRightRect, borderPaint)

                canvas.drawText("#${row.clauseIndex}", rIdxRect.left + 8f, y + 15f, metaPaint)
                val lp = when (row.kind) {
                    ContractDiffKind.REMOVED -> delTextPaint
                    ContractDiffKind.MODIFIED -> modTextPaint
                    else -> normalTextPaint
                }
                val rp = when (row.kind) {
                    ContractDiffKind.ADDED -> addTextPaint
                    ContractDiffKind.MODIFIED -> modTextPaint
                    else -> normalTextPaint
                }
                leftLines.forEachIndexed { i, ln -> canvas.drawText(ln, rLeftRect.left + 5f, y + 14f + i * 13f, lp) }
                rightLines.forEachIndexed { i, ln -> canvas.drawText(ln, rRightRect.left + 5f, y + 14f + i * 13f, rp) }
                y += rowH
            }

            pdf.finishPage(page)
            val baos = ByteArrayOutputStream(32_768)
            pdf.writeTo(baos)
            baos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    fun detectObjectsInBitmap(
        bitmap: Bitmap,
        preset: ObjectCountPreset,
        sensitivity: Float
    ): List<DetectedObjectMarker> {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bitmap)
        return DocScannerAlgorithms.detectObjectsForCountingRgba(rgba, bitmap.width, bitmap.height, preset, sensitivity)
    }

    fun renderObjectCountProofBitmap(
        source: Bitmap,
        markers: List<DetectedObjectMarker>,
        preset: ObjectCountPreset
    ): Bitmap {
        val footerH = max(56, (source.height * 0.075f).roundToInt())
        val out = Bitmap.createBitmap(source.width, source.height + footerH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawBitmap(source, 0f, 0f, null)

        val minDim = min(source.width, source.height).toFloat().coerceAtLeast(100f)
        val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(216, 22, 163, 74)
            style = Paint.Style.FILL
        }
        val manualFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(224, 37, 99, 235)
            style = Paint.Style.FILL
        }
        val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            style = Paint.Style.STROKE
            strokeWidth = max(2f, minDim * 0.0045f)
        }
        val numPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            typeface = Typeface.DEFAULT_BOLD
            textAlign = Paint.Align.CENTER
        }

        for (m in markers) {
            val cx = m.xNorm * source.width
            val cy = m.yNorm * source.height
            val r = (m.radiusNorm * minDim).coerceIn(minDim * 0.016f, minDim * 0.075f)
            canvas.drawCircle(cx, cy, r, if (m.manual) manualFillPaint else fillPaint)
            canvas.drawCircle(cx, cy, r, ringPaint)
            numPaint.textSize = (r * 0.96f).coerceIn(10f, 44f)
            canvas.drawText(m.index.toString(), cx, cy + numPaint.textSize * 0.35f, numPaint)
        }

        val bannerPaint = Paint().apply { color = Color.parseColor("#0F172A"); style = Paint.Style.FILL }
        canvas.drawRect(0f, source.height.toFloat(), source.width.toFloat(), out.height.toFloat(), bannerPaint)
        val bannerTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            typeface = Typeface.DEFAULT_BOLD
            textSize = (footerH * 0.36f).coerceIn(13f, 34f)
        }
        val stampStr = SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.getDefault()).format(Date())
        canvas.drawText(
            "${preset.label}核验凭证 · 共计 ${markers.size} ${preset.unitName} · $stampStr",
            18f,
            source.height + footerH * 0.63f,
            bannerTextPaint
        )
        return out
    }

    suspend fun recognizeBusinessCardBitmap(bitmap: Bitmap): Result<BusinessCardProfile> =
        withContext(Dispatchers.Default) {
            runCatching {
                val ocr = recognizeStructuredOcr(bitmap).getOrThrow()
                DocScannerAlgorithms.extractBusinessCardProfile(
                    text = ocr.formattedText.ifBlank { ocr.rawText },
                    lines = ocr.lines
                )
            }
        }

    fun importVCardToSystemContacts(
        context: Context,
        vcfFile: File,
        profile: BusinessCardProfile
    ): Result<Unit> = runCatching {
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", vcfFile)
        val viewIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "text/x-vcard")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        val startedVcf = runCatching {
            context.startActivity(viewIntent)
            true
        }.getOrDefault(false)
        if (!startedVcf) {
            val insertIntent = Intent(ContactsContract.Intents.Insert.ACTION).apply {
                type = ContactsContract.RawContacts.CONTENT_TYPE
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                putExtra(ContactsContract.Intents.Insert.NAME, profile.fullName)
                if (profile.organization.isNotBlank()) putExtra(ContactsContract.Intents.Insert.COMPANY, profile.organization)
                if (profile.title.isNotBlank()) putExtra(ContactsContract.Intents.Insert.JOB_TITLE, profile.title)
                profile.mobilePhones.firstOrNull()?.let { putExtra(ContactsContract.Intents.Insert.PHONE, it) }
                profile.workPhones.firstOrNull()?.let { putExtra(ContactsContract.Intents.Insert.SECONDARY_PHONE, it) }
                profile.emails.firstOrNull()?.let { putExtra(ContactsContract.Intents.Insert.EMAIL, it) }
                if (profile.address.isNotBlank()) putExtra(ContactsContract.Intents.Insert.POSTAL, profile.address)
            }
            context.startActivity(insertIntent)
        }
    }

    // =========================================================================
    // 10. v1.18 Lossless Incremental AcroForm (XRef-Stream & Encrypted PDF #12),
    //     ECDSA P-256/P-384 + Guomi SM2+SM3 + RSA-SHA256 Digital Seal & Legacy
    //     .p12 PBES1 Unlock (#14), and Cloud Vault Upload Pre-Check (#17)
    // =========================================================================

    data class UnlockedPkcs12Bundle(
        val aliasOrCommonName: String,
        val keyAlgorithm: String,
        val usedLegacyPbes1: Boolean,
        val pbes1Oid: String = "",
        val decryptedBagBytes: ByteArray = ByteArray(0),
        val signerIdentity: PdfDigitalSignerIdentity? = null
    )

    fun validateCloudVaultUploadFileName(fileName: String): Result<String> =
        CloudVaultAndKaraokeV17Engine.validateVaultUploadFileName(fileName)

    fun buildIncrementalAcroSpecsV18(
        fields: List<PdfAcroFormField>,
        values: Map<String, String>
    ): List<IncrementalAcroFieldSpec> {
        val specs = ArrayList<IncrementalAcroFieldSpec>()
        for (field in fields) {
            val rawVal = values[field.name]?.trim() ?: field.value.trim()
            val isCheckbox = field.kind == PdfFormFieldKind.CHECKBOX
            val checked = rawVal.equals("true", ignoreCase = true) ||
                rawVal == "1" ||
                rawVal.equals("yes", ignoreCase = true) ||
                rawVal.equals("/Yes", ignoreCase = true)
            if (!isCheckbox && rawVal.isEmpty()) continue
            val r = field.rectPt
            val xPt = if (r.size >= 4) min(r[0], r[2]).coerceAtLeast(12f) else 72f
            val yPt = if (r.size >= 4) min(r[1], r[3]).coerceAtLeast(12f) else 680f
            val wPt = if (r.size >= 4) abs(r[2] - r[0]).coerceIn(16f, 520f) else 180f
            val hPt = if (r.size >= 4) abs(r[3] - r[1]).coerceIn(14f, 120f) else 24f
            specs.add(
                IncrementalAcroFieldSpec(
                    fieldName = field.name,
                    value = if (isCheckbox) (if (checked) "Yes" else "Off") else rawVal,
                    pageIndex = field.pageIndex.coerceAtLeast(0),
                    xPt = xPt,
                    yPt = yPt,
                    widthPt = wPt,
                    heightPt = hPt,
                    isCheckbox = isCheckbox,
                    checked = checked,
                    fontSizePt = (hPt * 0.55f).coerceIn(9f, 14f)
                )
            )
        }
        if (specs.isEmpty()) {
            var idx = 0
            for ((k, v) in values) {
                val trimmed = v.trim()
                if (k.isNotBlank() && trimmed.isNotEmpty()) {
                    specs.add(
                        IncrementalAcroFieldSpec(
                            fieldName = k.trim(),
                            value = trimmed,
                            pageIndex = 0,
                            xPt = 72f,
                            yPt = (700f - idx * 32f).coerceAtLeast(48f),
                            widthPt = 200f,
                            heightPt = 22f
                        )
                    )
                    idx++
                }
            }
        }
        return specs
    }

    /**
     * Pure-JVM lossless incremental AcroForm filler supporting PDF 1.5+ `/Type /XRef` streams,
     * password-unlocked encrypted PDFs (V1..V5 / PDF 2.0 R6), and classic PDF 1.4 xref tables (#12).
     */
    fun fillPdfAcroFormLosslessV18(
        rawPdfBytes: ByteArray,
        fields: List<PdfAcroFormField>,
        values: Map<String, String>,
        password: String? = null
    ): Result<Pair<ByteArray, String>> = runCatching {
        val specs = buildIncrementalAcroSpecsV18(fields, values)
        require(specs.isNotEmpty()) { "请至少填写一个表单字段内容" }
        val updated = DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
            originalPdf = rawPdfBytes,
            fields = specs,
            password = password?.takeIf { it.isNotEmpty() }
        ).getOrThrow()
        updated to DocScannerUltimateEngine.sha256Hex(updated)
    }

    /**
     * Android AcroForm filler wired primarily through `DocUltimateV18Engine.appendLosslessAcroFormUpdateV18`
     * so XRef-stream (`PDF 1.5+ /Type /XRef`) and password-unlocked encrypted PDFs retain 100% vector quality.
     */
    suspend fun fillPdfAcroFormAndroid(
        context: Context,
        pdfUri: Uri?,
        rawPdfBytes: ByteArray,
        fields: List<PdfAcroFormField>,
        values: Map<String, String>,
        password: String? = null,
        stampTamperDigestFooter: Boolean = false
    ): Result<Pair<ByteArray, String>> = withContext(Dispatchers.IO) {
        val sourceBytes = if (rawPdfBytes.isNotEmpty()) {
            rawPdfBytes
        } else {
            pdfUri?.let { u -> context.contentResolver.openInputStream(u)?.use { it.readBytes() } } ?: ByteArray(0)
        }
        val specs = buildIncrementalAcroSpecsV18(fields, values)
        val finalSpecs = if (stampTamperDigestFooter && specs.isNotEmpty()) {
            val previewDigest = DocScannerUltimateEngine.sha256Hex(sourceBytes).take(16)
            specs + IncrementalAcroFieldSpec(
                fieldName = "pinshot_tamper_digest",
                value = "SHA256:$previewDigest",
                pageIndex = specs.maxOf { it.pageIndex },
                xPt = 36f,
                yPt = 18f,
                widthPt = 220f,
                heightPt = 16f,
                fontSizePt = 8.5f
            )
        } else {
            specs
        }
        DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
            originalPdf = sourceBytes,
            fields = finalSpecs,
            password = password?.takeIf { it.isNotEmpty() }
        ).mapCatching { updated ->
            updated to DocScannerUltimateEngine.sha256Hex(updated)
        }
    }

    /**
     * Builds a compact ASN.1 DER legacy PKCS#12 PBES1 encrypted key bag envelope
     * (`1.2.840.113549.1.12.1.3` 3DES-CBC / `.6` 40-bit RC2 / `.5` 128-bit RC2)
     * for round-trip testing and legacy `.p12` interoperability.
     */
    fun buildLegacyPbes1Pkcs12Envelope(
        oid: String,
        password: String,
        salt: ByteArray,
        iterations: Int,
        plainKeyMaterial: ByteArray
    ): Result<ByteArray> = runCatching {
        val cipherBytes = DocUltimateV18Engine.encryptPkcs12Pbes1(oid, password, salt, iterations, plainKeyMaterial).getOrThrow()
        fun derLen(n: Int): ByteArray = when {
            n < 0x80 -> byteArrayOf(n.toByte())
            n < 0x100 -> byteArrayOf(0x81.toByte(), n.toByte())
            else -> byteArrayOf(0x82.toByte(), ((n ushr 8) and 0xFF).toByte(), (n and 0xFF).toByte())
        }
        fun wrap(tag: Int, b: ByteArray): ByteArray = byteArrayOf(tag.toByte()) + derLen(b.size) + b
        val arcs = oid.split('.').map { it.toInt() }
        val oidBody = ByteArrayOutputStream().apply {
            write(arcs[0] * 40 + arcs[1])
            for (i in 2 until arcs.size) {
                var v = arcs[i]
                val st = IntArray(8); var sp = 0
                st[sp++] = v and 0x7F; v = v ushr 7
                while (v > 0) { st[sp++] = (v and 0x7F) or 0x80; v = v ushr 7 }
                for (k in sp - 1 downTo 0) write(st[k])
            }
        }.toByteArray()
        val iterBytes = java.math.BigInteger.valueOf(iterations.toLong()).toByteArray()
        val paramsSeq = wrap(0x30, wrap(0x04, salt) + wrap(0x02, iterBytes))
        val algIdSeq = wrap(0x30, wrap(0x06, oidBody) + paramsSeq)
        wrap(0x30, algIdSeq + wrap(0x04, cipherBytes))
    }

    /**
     * Unlocks legacy PKCS#12 PBES1 (`3DES-CBC`, `40-bit RC2-CBC`, `128-bit RC2-CBC` via
     * `DocUltimateV18Engine.decryptPkcs12Pbes1`) as well as modern standard `.p12`/`.pfx` keystores (#14).
     */
    fun unlockLegacyOrStandardPkcs12(
        p12Bytes: ByteArray,
        password: String
    ): Result<UnlockedPkcs12Bundle> = runCatching {
        require(p12Bytes.size >= 16) { "证书文件内容过短或已损坏" }

        // 1) Scan ASN.1 DER for legacy PKCS#12 PBES1 AlgorithmIdentifier (1.2.840.113549.1.12.1.{3,5,6})
        // DER OID prefix for 1.2.840.113549.1.12.1.x is: 06 0A 2A 86 48 86 F7 0D 01 0C 01 <03|05|06>
        val oidPrefix = byteArrayOf(
            0x06, 0x0A, 0x2A, 0x86.toByte(), 0x48, 0x86.toByte(),
            0xF7.toByte(), 0x0D, 0x01, 0x0C, 0x01
        )
        fun readDerLenAt(src: ByteArray, pos: Int): Pair<Int, Int>? {
            if (pos >= src.size) return null
            val b0 = src[pos].toInt() and 0xFF
            if ((b0 and 0x80) == 0) return b0 to (pos + 1)
            val cnt = b0 and 0x7F
            if (cnt !in 1..4 || pos + 1 + cnt > src.size) return null
            var v = 0
            for (i in 0 until cnt) v = (v shl 8) or (src[pos + 1 + i].toInt() and 0xFF)
            return v to (pos + 1 + cnt)
        }

        var legacyResult: UnlockedPkcs12Bundle? = null
        var legacyError: Throwable? = null
        for (i in 0..(p12Bytes.size - oidPrefix.size - 8)) {
            if (!oidPrefix.indices.all { k -> p12Bytes[i + k] == oidPrefix[k] }) continue
            val subArc = p12Bytes[i + oidPrefix.size].toInt() and 0xFF
            val oidStr = when (subArc) {
                3 -> "1.2.840.113549.1.12.1.3"
                5 -> "1.2.840.113549.1.12.1.5"
                6 -> "1.2.840.113549.1.12.1.6"
                else -> continue
            }
            var p = i + oidPrefix.size + 1
            if (p < p12Bytes.size && p12Bytes[p] == 0x30.toByte()) {
                val seqLen = readDerLenAt(p12Bytes, p + 1) ?: continue
                var sp = seqLen.second
                val seqEnd = sp + seqLen.first
                if (seqEnd <= p12Bytes.size && sp < seqEnd && p12Bytes[sp] == 0x04.toByte()) {
                    val saltLen = readDerLenAt(p12Bytes, sp + 1) ?: continue
                    val saltStart = saltLen.second
                    val saltEnd = saltStart + saltLen.first
                    if (saltEnd < seqEnd && p12Bytes[saltEnd] == 0x02.toByte()) {
                        val itLen = readDerLenAt(p12Bytes, saltEnd + 1) ?: continue
                        val itStart = itLen.second
                        val itEnd = itStart + itLen.first
                        if (itEnd <= seqEnd) {
                            val salt = p12Bytes.copyOfRange(saltStart, saltEnd)
                            val iterations = java.math.BigInteger(1, p12Bytes.copyOfRange(itStart, itEnd)).toInt().coerceAtLeast(1)
                            var cp = seqEnd
                            // Locate immediately following OCTET STRING or [0] EXPLICIT OCTET STRING ciphertext
                            if (cp < p12Bytes.size && (p12Bytes[cp].toInt() and 0xFF) == 0xA0) {
                                val exp = readDerLenAt(p12Bytes, cp + 1)
                                if (exp != null) cp = exp.second
                            }
                            if (cp < p12Bytes.size && p12Bytes[cp] == 0x04.toByte()) {
                                val ctLen = readDerLenAt(p12Bytes, cp + 1)
                                if (ctLen != null && ctLen.second + ctLen.first <= p12Bytes.size) {
                                    val cipherText = p12Bytes.copyOfRange(ctLen.second, ctLen.second + ctLen.first)
                                    val dec = DocUltimateV18Engine.decryptPkcs12Pbes1(oidStr, password, salt, iterations, cipherText)
                                    if (dec.isSuccess) {
                                        val plain = dec.getOrThrow()
                                        legacyResult = UnlockedPkcs12Bundle(
                                            aliasOrCommonName = "传统 PBES1 证书密钥",
                                            keyAlgorithm = when (subArc) {
                                                3 -> "PBES1-3DES"
                                                6 -> "PBES1-RC2-40"
                                                else -> "PBES1-RC2-128"
                                            },
                                            usedLegacyPbes1 = true,
                                            pbes1Oid = oidStr,
                                            decryptedBagBytes = plain
                                        )
                                        break
                                    } else {
                                        legacyError = dec.exceptionOrNull()
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2) Also try standard Java PKCS12 KeyStore for full X509Certificate + KeyPair extraction
        val ksAttempt = runCatching {
            val ks = java.security.KeyStore.getInstance("PKCS12")
            ks.load(java.io.ByteArrayInputStream(p12Bytes), password.toCharArray())
            val aliases = ks.aliases()
            var chosenAlias = ""
            while (aliases.hasMoreElements()) {
                val a = aliases.nextElement()
                if (ks.isKeyEntry(a)) { chosenAlias = a; break }
                if (chosenAlias.isEmpty()) chosenAlias = a
            }
            require(chosenAlias.isNotEmpty()) { "证书文件中未找到有效密钥条目" }
            val key = ks.getKey(chosenAlias, password.toCharArray()) as? java.security.PrivateKey
            val cert = ks.getCertificate(chosenAlias) as? java.security.cert.X509Certificate
            val cn = cert?.subjectX500Principal?.name?.let { dn ->
                Regex("""CN=([^,]+)""").find(dn)?.groupValues?.get(1)?.trim()
            }?.takeIf { it.isNotEmpty() } ?: chosenAlias
            val identity = if (key != null && cert != null) {
                PdfDigitalSignerIdentity(
                    commonName = cn,
                    organization = "PinShot Trust",
                    reason = "数字证书签章核验",
                    location = "CN",
                    keyPair = java.security.KeyPair(cert.publicKey, key),
                    x509Der = cert.encoded
                )
            } else null
            UnlockedPkcs12Bundle(
                aliasOrCommonName = cn,
                keyAlgorithm = key?.algorithm ?: cert?.publicKey?.algorithm ?: "PKCS12",
                usedLegacyPbes1 = legacyResult?.usedLegacyPbes1 ?: false,
                pbes1Oid = legacyResult?.pbes1Oid.orEmpty(),
                decryptedBagBytes = legacyResult?.decryptedBagBytes ?: (cert?.encoded ?: ByteArray(0)),
                signerIdentity = identity
            )
        }

        when {
            ksAttempt.isSuccess -> ksAttempt.getOrThrow()
            legacyResult != null -> legacyResult!!
            legacyError != null -> throw IllegalArgumentException("传统 .p12 证书密码不正确或密钥包损坏：${legacyError?.message}")
            else -> throw IllegalArgumentException(ksAttempt.exceptionOrNull()?.message ?: "无法解锁 .p12 证书，请核对证书密码")
        }
    }

    /**
     * Signs a PDF document using the selected v1.18 seal algorithm (`RSA-SHA256`, `ECDSA P-256`,
     * `ECDSA P-384`, `国密 SM2+SM3`) and optional unlocked `.p12` identity, returning `(signedPdfBytes, verifyResult)`.
     */
    fun signPdfWithSealV18(
        originalPdf: ByteArray,
        signerName: String,
        algorithm: SealSignatureAlgorithm,
        p12Bytes: ByteArray? = null,
        p12Password: String = ""
    ): Result<Pair<ByteArray, SealVerifyV18Result>> = runCatching {
        val unlockedP12 = if (p12Bytes != null && p12Bytes.isNotEmpty()) {
            unlockLegacyOrStandardPkcs12(p12Bytes, p12Password).getOrThrow()
        } else null
        val effectiveSigner = signerName.trim().ifBlank {
            unlockedP12?.aliasOrCommonName?.ifBlank { "瞬贴电子签章" } ?: "瞬贴电子签章"
        }

        val signedBytes = when (algorithm) {
            SealSignatureAlgorithm.RSA_SHA256 -> {
                val rsaId = unlockedP12?.signerIdentity?.takeIf {
                    it.keyPair.private.algorithm.equals("RSA", ignoreCase = true)
                } ?: DocUltimateV18Engine.createRsaSignerIdentity(effectiveSigner)
                DocUltimateV18Engine.signPdfWithAlgorithmV18(
                    originalPdf = originalPdf,
                    signerName = effectiveSigner,
                    algorithm = SealSignatureAlgorithm.RSA_SHA256,
                    rsaIdentity = rsaId
                ).getOrThrow()
            }
            SealSignatureAlgorithm.ECDSA_P256 -> {
                val ec256 = unlockedP12?.signerIdentity?.takeIf {
                    it.keyPair.private.algorithm.equals("EC", ignoreCase = true)
                } ?: DocUltimateV18Engine.createEcdsaSignerIdentity(effectiveSigner, useP384 = false)
                DocUltimateV18Engine.signPdfWithAlgorithmV18(
                    originalPdf = originalPdf,
                    signerName = effectiveSigner,
                    algorithm = SealSignatureAlgorithm.ECDSA_P256,
                    ecdsaIdentity = ec256
                ).getOrThrow()
            }
            SealSignatureAlgorithm.ECDSA_P384 -> {
                val ec384 = DocUltimateV18Engine.createEcdsaSignerIdentity(effectiveSigner, useP384 = true)
                DocUltimateV18Engine.signPdfWithAlgorithmV18(
                    originalPdf = originalPdf,
                    signerName = effectiveSigner,
                    algorithm = SealSignatureAlgorithm.ECDSA_P384,
                    ecdsaIdentity = ec384
                ).getOrThrow()
            }
            SealSignatureAlgorithm.SM2_SM3 -> {
                val sm2Kp = DocUltimateV18Engine.generateSm2KeyPair()
                val probe = DocUltimateV18Engine.sm2Sign(sm2Kp, effectiveSigner.toByteArray(StandardCharsets.UTF_8))
                check(DocUltimateV18Engine.sm2Verify(sm2Kp.publicKeyX, sm2Kp.publicKeyY, effectiveSigner.toByteArray(StandardCharsets.UTF_8), probe)) {
                    "国密 SM2 密钥自检未通过"
                }
                DocUltimateV18Engine.signPdfWithAlgorithmV18(
                    originalPdf = originalPdf,
                    signerName = effectiveSigner,
                    algorithm = SealSignatureAlgorithm.SM2_SM3,
                    sm2KeyPair = sm2Kp
                ).getOrThrow()
            }
        }
        val verify = DocUltimateV18Engine.verifyPdfSealV18(signedBytes)
        signedBytes to verify
    }

    fun verifyPdfSealV18(pdfBytes: ByteArray): SealVerifyV18Result =
        DocUltimateV18Engine.verifyPdfSealV18(pdfBytes)
}
