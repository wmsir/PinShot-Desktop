package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.graphics.Bitmap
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
import jcifs.smb.SmbFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Credentials
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import org.w3c.dom.Element
import org.xml.sax.InputSource
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.StringReader
import java.net.URLDecoder
import java.text.SimpleDateFormat
import java.util.Locale
import java.util.TimeZone
import java.util.UUID
import java.util.concurrent.TimeUnit
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Android native bridge for PinShot Document Scanner, High-Precision OCR/Table,
 * PDF/Office Format Converter, and Cloud Drive Document Library.
 */
object AndroidDocHubBridge {

    private const val PREFS_NAME = "pinshot_doc_scanner_hub"
    private const val KEY_SCANNED_DOCS = "scanned_docs_v1"
    private const val KEY_CONVERTED_FILES = "converted_files_v1"
    private const val MAX_STORED_RECORDS = 120
    private const val MAX_PROPFIND_XML_BYTES = 8 * 1024 * 1024
    private const val MAX_CLOUD_DOWNLOAD_BYTES = 80L * 1024L * 1024L

    private val HTTP_SCHEME_PREFIX_RE = Regex("""^https?://[^/]+""", RegexOption.IGNORE_CASE)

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

    // =========================================================================
    // 2. High-Precision Offline Structured OCR, Table & Batch Recognition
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
            val reconstructed = DocScannerAlgorithms.reconstructParagraphs(boxes)
            val formattedText = DocScannerAlgorithms.cleanAndFormatOcrText(
                reconstructed.ifBlank { rawText }
            )
            val table = DocScannerAlgorithms.reconstructTableFromBoxes(boxes)
            val fields = DocScannerAlgorithms.extractStructuredFields(formattedText.ifBlank { rawText })
            val charCount = formattedText.count { !it.isWhitespace() }
            OcrStructuredResult(
                rawText = rawText,
                formattedText = formattedText,
                lines = boxes,
                table = table,
                extractedFields = fields,
                charCount = charCount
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
            val seenFields = mutableSetOf<String>()
            var yOffset = 0f

            bitmaps.forEachIndexed { idx, bmp ->
                val pageRes = recognizeStructuredOcr(bmp).getOrThrow()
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
                charCount = combinedFormatted.count { !it.isWhitespace() }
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
        embedOriginalImages: Boolean = false
    ): Result<Pair<ByteArray, OcrStructuredResult>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = 25, maxEdge = 1500).getOrThrow()
            try {
                val ocrResult = batchRecognizeOcr(pages, pageBreak = true).getOrThrow()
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
                val docxBytes = OfficeOpenXmlExporter.buildDocx(
                    title = title.ifBlank { "文档转换结果" },
                    paragraphs = paragraphs,
                    tables = listOfNotNull(ocrResult.table),
                    embeddedPageJpegs = embedded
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
        quality: Int = 88
    ): Result<ByteArray> = runCatching {
        if (pages.isEmpty()) error("导出演示文稿需要至少 1 页画面")
        val q = quality.coerceIn(40, 98)
        val slides = mutableListOf<Triple<ByteArray, Int, Int>>()
        for (bmp in pages.take(Pdf14Exporter.MAX_PDF_PAGES)) {
            val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, q)
            slides.add(Triple(jpg, bmp.width, bmp.height))
        }
        OfficeOpenXmlExporter.buildPptx(
            title = title.ifBlank { "演示文稿" },
            slideJpegs = slides
        )
    }

    suspend fun convertPdfToPptx(
        context: Context,
        pdfUri: Uri,
        title: String,
        quality: Int = 86,
        maxPages: Int = 30
    ): Result<Pair<ByteArray, Int>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = renderPdfPagesToBitmaps(context, pdfUri, maxPages = maxPages, maxEdge = 1600).getOrThrow()
            try {
                val pptxBytes = exportPagesToPptx(title, pages, quality).getOrThrow()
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
    // 5. Cloud Drive Document Operations (WebDAV PROPFIND/PUT/GET + SMB)
    // =========================================================================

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

    suspend fun listCloudDriveDirectory(
        source: MediaSourceConfig,
        remoteDir: String = "/"
    ): Result<List<CloudDriveDocItem>> = withContext(Dispatchers.IO) {
        runCatching {
            val normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
            when (source.kind) {
                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST,
                MediaSourceKind.ALIYUN_DRIVE,
                MediaSourceKind.ONE_DRIVE -> {
                    val baseUrl = requireHttpUrl(source.endpoint)
                    if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(remoteDir)) {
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
                    parseWebDavDocItems(xml, source.id, rootPrefix, fullDirPath)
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

                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN ->
                    error("当前来源为影音媒体库，请选择 WebDAV、网盘聚合或 SMB 共享来管理文档")

                MediaSourceKind.LOCAL_DEVICE ->
                    error("请在网盘来源中选择 WebDAV、网盘聚合或 SMB 共享以浏览云端目录")
            }
        }
    }

    suspend fun uploadFileToCloudDrive(
        source: MediaSourceConfig,
        remoteDir: String,
        fileName: String,
        bytes: ByteArray,
        mimeType: String
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val safeName = sanitizeFileName(fileName, "PinShot_${System.currentTimeMillis()}.bin")
            val normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
            val logicalTarget = if (normDir == "/") "/$safeName" else "$normDir/$safeName"

            when (source.kind) {
                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST,
                MediaSourceKind.ALIYUN_DRIVE,
                MediaSourceKind.ONE_DRIVE -> {
                    val baseUrl = requireHttpUrl(source.endpoint)
                    if (containsUnsafeTraversal(source.rootPath) || containsUnsafeTraversal(remoteDir)) {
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
                    logicalTarget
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
                    error("当前来源不支持文档上传，请选择 WebDAV、网盘聚合或 SMB 共享")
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
                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST,
                MediaSourceKind.ALIYUN_DRIVE,
                MediaSourceKind.ONE_DRIVE -> {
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
                    dstFile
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

                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN, MediaSourceKind.LOCAL_DEVICE ->
                    error("当前来源不支持文档下载，请选择 WebDAV、网盘聚合或 SMB 共享")
            }
        }
    }
}
