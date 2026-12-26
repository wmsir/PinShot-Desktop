package cn.fwpt.pinshot.mobile.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import cn.fwpt.pinshot.mobile.core.AndroidDocHubBridge
import cn.fwpt.pinshot.mobile.core.AnswerSpacePreset
import cn.fwpt.pinshot.mobile.core.ConvertedFileRecord
import cn.fwpt.pinshot.mobile.core.DocScannerUltimateEngine
import cn.fwpt.pinshot.mobile.core.ExamSubjectTag
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.MistakeBankItem
import cn.fwpt.pinshot.mobile.core.MistakeMasteryStatus
import cn.fwpt.pinshot.mobile.core.OfficialSealConfig
import cn.fwpt.pinshot.mobile.core.OfficialSealShape
import cn.fwpt.pinshot.mobile.core.OneIdCloudVaultClient
import cn.fwpt.pinshot.mobile.core.OneIdVaultSession
import cn.fwpt.pinshot.mobile.core.PdfAcroFormField
import cn.fwpt.pinshot.mobile.core.PdfBilingualExportMode
import cn.fwpt.pinshot.mobile.core.PdfFormFieldKind
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.ProofreadSentenceSpan
import cn.fwpt.pinshot.mobile.core.SecureSecretStore
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.TranslatedPdfPageBlock
import cn.fwpt.pinshot.mobile.core.VaultCloudItem
import cn.fwpt.pinshot.mobile.core.VaultQuotaInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// ============================================================================
// Android Runtime Bridge for DocScanner Ultimate Features
// ============================================================================

internal object DocScannerUltimateBridge {

    private fun mistakeDir(context: Context): File =
        File(context.filesDir, "mistake_bank").apply { mkdirs() }

    private fun mistakeCropsDir(context: Context): File =
        File(mistakeDir(context), "crops").apply { mkdirs() }

    private fun mistakeIndexFile(context: Context): File =
        File(mistakeDir(context), "index.json")

    fun loadMistakeBank(context: Context): List<MistakeBankItem> {
        val f = mistakeIndexFile(context)
        if (!f.isFile) return emptyList()
        return runCatching {
            DocScannerUltimateEngine.deserializeMistakeBankJson(f.readText(Charsets.UTF_8))
        }.getOrDefault(emptyList())
    }

    fun saveMistakeBank(context: Context, items: List<MistakeBankItem>) {
        runCatching {
            val json = DocScannerUltimateEngine.serializeMistakeBankJson(items)
            mistakeIndexFile(context).writeText(json, Charsets.UTF_8)
        }
    }

    suspend fun extractExamQuestionsFromBitmap(
        context: Context,
        examBitmap: Bitmap,
        examTitle: String
    ): Result<List<MistakeBankItem>> = withContext(Dispatchers.Default) {
        runCatching {
            val ocr = AndroidDocHubBridge.recognizeStructuredOcr(examBitmap).getOrThrow()
            val segmented = DocScannerUltimateEngine.segmentExamQuestions(
                lines = ocr.lines,
                pageWidth = examBitmap.width.toFloat(),
                pageHeight = examBitmap.height.toFloat()
            )
            if (segmented.isEmpty()) error("未在该试卷页面中检测到题目文字")
            val pageRgba = StudioBitmapEngine.bitmapToRgbaBytes(examBitmap)
            val cropsDir = mistakeCropsDir(context)
            val now = System.currentTimeMillis()

            segmented.map { q ->
                val cleaned = DocScannerUltimateEngine.cropAndEraseQuestionHandwritingRgba(
                    pageRgba = pageRgba,
                    pageWidth = examBitmap.width,
                    pageHeight = examBitmap.height,
                    question = q
                )
                val cropBmp = StudioBitmapEngine.rgbaBytesToBitmap(cleaned.rgba, cleaned.width, cleaned.height)
                val cropId = "mk_${UUID.randomUUID().toString().take(8)}"
                val cropFile = File(cropsDir, "$cropId.png")
                FileOutputStream(cropFile).use { fos ->
                    cropBmp.compress(Bitmap.CompressFormat.PNG, 100, fos)
                }
                cropBmp.recycle()
                MistakeBankItem(
                    id = cropId,
                    title = "${examTitle.ifBlank { "试卷" }} · ${q.questionNumberLabel}",
                    questionText = q.promptText,
                    subject = q.subjectGuess,
                    mastery = MistakeMasteryStatus.UNMASTERED,
                    croppedImagePath = cropFile.absolutePath,
                    answerNote = "",
                    sourceExamTitle = examTitle,
                    createdAtMs = now
                )
            }
        }
    }

    private fun drawWrappedTextLines(
        canvas: Canvas,
        text: String,
        x: Float,
        startY: Float,
        maxWidth: Float,
        paint: Paint,
        maxLines: Int = 24
    ): Float {
        var curY = startY
        val lineH = paint.fontSpacing.coerceAtLeast(13f)
        var drawn = 0
        for (para in text.split('\n')) {
            val trimmed = para.trim()
            if (trimmed.isEmpty()) {
                curY += lineH * 0.5f
                continue
            }
            var idx = 0
            while (idx < trimmed.length && drawn < maxLines) {
                val count = paint.breakText(trimmed, idx, trimmed.length, true, maxWidth, null)
                if (count <= 0) break
                canvas.drawText(trimmed, idx, idx + count, x, curY, paint)
                curY += lineH
                idx += count
                drawn++
            }
        }
        return curY
    }

    fun buildPracticeExamPdfWithAndroidCanvas(
        paperTitle: String,
        items: List<MistakeBankItem>,
        spacing: AnswerSpacePreset,
        includeAnswerKey: Boolean
    ): ByteArray {
        val pdf = PdfDocument()
        val pageW = 595
        val pageH = 842
        val marginX = 38f
        val contentW = pageW - marginX * 2f
        val bottomLimit = pageH - 46f

        val headerTitlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(15, 23, 42)
            textSize = 16.5f
            typeface = Typeface.DEFAULT_BOLD
        }
        val metaPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(100, 116, 139)
            textSize = 9.5f
        }
        val badgeBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(239, 246, 255)
        }
        val badgeTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(29, 78, 216)
            textSize = 10.5f
            typeface = Typeface.DEFAULT_BOLD
        }
        val bodyPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(30, 41, 59)
            textSize = 10.5f
        }
        val dashPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(203, 213, 225)
            strokeWidth = 0.8f
            style = Paint.Style.STROKE
            pathEffect = DashPathEffect(floatArrayOf(5f, 4f), 0f)
        }
        val rulePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(37, 99, 235)
            strokeWidth = 1.2f
        }

        try {
            var pageNum = 1
            var currentPage = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
            if (currentPage == null) {
                return DocScannerUltimateEngine.composeMistakePracticeExamPdfBytes(
                    paperTitle = paperTitle,
                    items = items,
                    spacing = spacing,
                    includeAnswerKeyPage = includeAnswerKey
                )
            }
            var canvas = currentPage.canvas
            canvas.drawColor(android.graphics.Color.WHITE)

            fun drawPageHeader(isFirst: Boolean) {
                if (isFirst) {
                    canvas.drawText(paperTitle.ifBlank { "错题巩固练习卷" }, marginX, 46f, headerTitlePaint)
                    val dateStr = SimpleDateFormat("yyyy-MM-dd", Locale.getDefault()).format(Date())
                    canvas.drawText(
                        "共 ${items.size} 题 · 作答间距：${spacing.label} · 生成日期：$dateStr   姓名：__________   得分：______",
                        marginX,
                        64f,
                        metaPaint
                    )
                    canvas.drawLine(marginX, 74f, pageW - marginX, 74f, rulePaint)
                } else {
                    canvas.drawText("${paperTitle.ifBlank { "错题巩固练习卷" }}（第 $pageNum 页）", marginX, 38f, metaPaint)
                    canvas.drawLine(marginX, 46f, pageW - marginX, 46f, dashPaint)
                }
            }

            drawPageHeader(isFirst = true)
            var curY = 92f

            for ((idx, item) in items.withIndex()) {
                val cropBmp = if (item.croppedImagePath.isNotBlank() && File(item.croppedImagePath).isFile) {
                    StudioBitmapEngine.loadBitmapFromFile(item.croppedImagePath, 1400)
                } else null

                val imgDrawH = if (cropBmp != null) {
                    val scale = min(1f, (contentW - 8f) / max(1, cropBmp.width).toFloat())
                    (cropBmp.height * scale).coerceIn(40f, 270f)
                } else {
                    val estLines = max(1, (item.questionText.length / 36) + item.questionText.count { it == '\n' } + 1)
                    (estLines * 15f).coerceAtMost(160f)
                }

                val totalBlockH = 24f + imgDrawH + spacing.blankHeightPt + 14f
                if (curY + totalBlockH > bottomLimit && curY > 110f) {
                    pdf.finishPage(currentPage)
                    pageNum++
                    currentPage = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                    canvas = currentPage.canvas
                    canvas.drawColor(android.graphics.Color.WHITE)
                    drawPageHeader(isFirst = false)
                    curY = 64f
                }

                val qLabel = "第 ${idx + 1} 题 · [${item.subject.label}]"
                val pillW = badgeTextPaint.measureText(qLabel) + 16f
                canvas.drawRoundRect(RectF(marginX, curY - 12f, marginX + pillW, curY + 6f), 5f, 5f, badgeBgPaint)
                canvas.drawText(qLabel, marginX + 8f, curY + 1f, badgeTextPaint)
                curY += 14f

                if (cropBmp != null) {
                    val scale = min((contentW - 8f) / max(1, cropBmp.width).toFloat(), imgDrawH / max(1, cropBmp.height).toFloat())
                    val dw = (cropBmp.width * scale).roundToInt().coerceAtLeast(16)
                    val dh = (cropBmp.height * scale).roundToInt().coerceAtLeast(16)
                    val dst = RectF(marginX + 4f, curY, marginX + 4f + dw, curY + dh)
                    canvas.drawBitmap(cropBmp, null, dst, Paint(Paint.FILTER_BITMAP_FLAG))
                    cropBmp.recycle()
                    curY += dh + 10f
                } else {
                    curY = drawWrappedTextLines(
                        canvas = canvas,
                        text = item.questionText.ifBlank { item.title },
                        x = marginX + 4f,
                        startY = curY + 10f,
                        maxWidth = contentW - 8f,
                        paint = bodyPaint,
                        maxLines = 12
                    ) + 6f
                }

                // Draw dashed blank answer lines
                val step = spacing.blankHeightPt.toFloat() / (spacing.guideLines + 1)
                for (ln in 1..spacing.guideLines) {
                    val ly = curY + ln * step
                    if (ly < bottomLimit) {
                        canvas.drawLine(marginX + 8f, ly, pageW - marginX, ly, dashPaint)
                    }
                }
                curY += spacing.blankHeightPt + 12f
            }

            pdf.finishPage(currentPage)

            if (includeAnswerKey && items.any { it.answerNote.isNotBlank() }) {
                pageNum++
                val ansPage = pdf.startPage(PdfDocument.PageInfo.Builder(pageW, pageH, pageNum).create())
                val ac = ansPage.canvas
                ac.drawColor(android.graphics.Color.WHITE)
                ac.drawText("${paperTitle.ifBlank { "错题巩固练习卷" }} · 参考解析与批注", marginX, 46f, headerTitlePaint)
                ac.drawLine(marginX, 56f, pageW - marginX, 56f, rulePaint)
                var ay = 78f
                for ((idx, item) in items.withIndex()) {
                    if (item.answerNote.isBlank()) continue
                    ay = drawWrappedTextLines(
                        canvas = ac,
                        text = "第 ${idx + 1} 题解析：${item.answerNote}",
                        x = marginX,
                        startY = ay,
                        maxWidth = contentW,
                        paint = bodyPaint,
                        maxLines = 8
                    ) + 10f
                    if (ay > bottomLimit) break
                }
                pdf.finishPage(ansPage)
            }

            val bos = ByteArrayOutputStream()
            pdf.writeTo(bos)
            return bos.toByteArray()
        } finally {
            pdf.close()
        }
    }

    fun applyScreenMoireFilterBitmap(source: Bitmap): Bitmap {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(source)
        val cleaned = DocScannerUltimateEngine.suppressScreenMoireRgba(rgba, source.width, source.height)
        return StudioBitmapEngine.rgbaBytesToBitmap(cleaned, source.width, source.height)
    }

    fun fuseDualAntiGlareBitmaps(shotA: Bitmap, shotB: Bitmap): Bitmap {
        val targetW = min(1800, shotA.width)
        val scale = targetW.toFloat() / max(1, shotA.width).toFloat()
        val targetH = max(16, (shotA.height * scale).roundToInt())
        val normA = if (shotA.width == targetW && shotA.height == targetH) shotA else Bitmap.createScaledBitmap(shotA, targetW, targetH, true)
        val normB = if (shotB.width == targetW && shotB.height == targetH) shotB else Bitmap.createScaledBitmap(shotB, targetW, targetH, true)
        return try {
            val rgbaA = StudioBitmapEngine.bitmapToRgbaBytes(normA)
            val rgbaB = StudioBitmapEngine.bitmapToRgbaBytes(normB)
            val fused = DocScannerUltimateEngine.mergeAntiGlareDualShotsRgba(rgbaA, rgbaB, targetW, targetH)
            StudioBitmapEngine.rgbaBytesToBitmap(fused, targetW, targetH)
        } finally {
            if (normA !== shotA) normA.recycle()
            if (normB !== shotB) normB.recycle()
        }
    }

    suspend fun translateFullPdfAndExport(
        context: Context,
        pdfUri: Uri,
        targetLang: String,
        mode: PdfBilingualExportMode,
        translator: (suspend (String, String) -> Result<String>)?
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val pageBitmaps = AndroidDocHubBridge.renderPdfPagesToBitmaps(context, pdfUri, maxPages = 20, maxEdge = 1350).getOrThrow()
            try {
                if (pageBitmaps.isEmpty()) error("PDF 不包含有效页面")

                val allPageBlocks = ArrayList<List<TranslatedPdfPageBlock>>(pageBitmaps.size)
                for (bmp in pageBitmaps) {
                    val ocr = AndroidDocHubBridge.recognizeStructuredOcr(bmp).getOrNull()
                    val blocks = if (ocr != null && ocr.lines.isNotEmpty()) {
                        DocScannerUltimateEngine.groupOcrBoxesIntoTranslationParagraphs(
                            lines = ocr.lines,
                            pageWidth = bmp.width.toFloat(),
                            pageHeight = bmp.height.toFloat()
                        )
                    } else {
                        emptyList()
                    }
                    allPageBlocks.add(blocks)
                }

                // Batch translate per page to avoid rate limits and preserve paragraph alignment
                val translatedPages = ArrayList<List<TranslatedPdfPageBlock>>(allPageBlocks.size)
                for (blocks in allPageBlocks) {
                    if (blocks.isEmpty()) {
                        translatedPages.add(emptyList())
                        continue
                    }
                    val joined = blocks.mapIndexed { idx, b -> "[#${idx + 1}] ${b.sourceText.replace('\n', ' ')}" }
                        .joinToString("\n")
                    val rawTranslated = if (translator != null) {
                        translator(joined, targetLang).getOrElse { err ->
                            throw IllegalStateException("调用翻译接口失败：${err.message}")
                        }
                    } else {
                        error("请先在「设置 → 翻译接口」中配置翻译服务地址后再执行整篇 PDF 翻译")
                    }

                    val linesByMarker = HashMap<Int, String>()
                    val fallbackLines = rawTranslated.lines().map { it.trim() }.filter { it.isNotEmpty() }
                    for (ln in fallbackLines) {
                        val m = Regex("""^\[?#?(\d+)[.\]:：\s]+(.*)$""").find(ln)
                        if (m != null) {
                            val idx1 = m.groupValues[1].toIntOrNull() ?: 0
                            if (idx1 >= 1) linesByMarker[idx1 - 1] = m.groupValues[2].trim()
                        }
                    }
                    translatedPages.add(
                        blocks.mapIndexed { idx, blk ->
                            val tr = linesByMarker[idx] ?: fallbackLines.getOrElse(idx) { blk.sourceText }
                            blk.copy(translatedText = tr)
                        }
                    )
                }

                val pdf = PdfDocument()
                try {
                    val bmpPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
                    val whiteFill = Paint().apply { color = android.graphics.Color.WHITE; style = Paint.Style.FILL }
                    val dividerPaint = Paint().apply { color = android.graphics.Color.rgb(203, 213, 225); strokeWidth = 1f }
                    val badgePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = android.graphics.Color.rgb(37, 99, 235)
                        textSize = 10f
                        typeface = Typeface.DEFAULT_BOLD
                    }
                    val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = android.graphics.Color.rgb(15, 23, 42)
                        textSize = 10.5f
                    }

                    for (pIdx in pageBitmaps.indices) {
                        val srcBmp = pageBitmaps[pIdx]
                        val blocks = translatedPages[pIdx]

                        if (mode == PdfBilingualExportMode.SIDE_BY_SIDE) {
                            // Landscape A4: Left = Original Page, Right = Aligned Bilingual Translation
                            val pw = 842
                            val ph = 595
                            val page = pdf.startPage(PdfDocument.PageInfo.Builder(pw, ph, pIdx + 1).create())
                            val c = page.canvas
                            c.drawColor(android.graphics.Color.WHITE)

                            val leftColW = 404f
                            val scale = min((leftColW - 28f) / srcBmp.width, (ph - 44f) / srcBmp.height)
                            val dw = srcBmp.width * scale
                            val dh = srcBmp.height * scale
                            val dl = 16f + (leftColW - 28f - dw) * 0.5f
                            val dt = 26f + (ph - 44f - dh) * 0.5f
                            c.drawBitmap(srcBmp, null, RectF(dl, dt, dl + dw, dt + dh), bmpPaint)
                            c.drawLine(418f, 20f, 418f, ph - 20f, dividerPaint)

                            c.drawText("原文 · 第 ${pIdx + 1}/${pageBitmaps.size} 页", 18f, 18f, badgePaint)
                            c.drawText("译文对照 ($targetLang) · 第 ${pIdx + 1}/${pageBitmaps.size} 页", 434f, 18f, badgePaint)

                            var rightY = 40f
                            val rightX = 434f
                            val rightW = pw - rightX - 22f
                            if (blocks.isEmpty()) {
                                c.drawText("（本页未检测到可翻译文字段落）", rightX, rightY + 12f, textPaint)
                            } else {
                                for (blk in blocks) {
                                    textPaint.textSize = blk.fontSizePt.coerceIn(9f, 13.5f)
                                    val targetY = max(rightY, dt + blk.topNorm * dh + textPaint.textSize)
                                    if (targetY > ph - 24f) break
                                    rightY = drawWrappedTextLines(
                                        canvas = c,
                                        text = blk.translatedText,
                                        x = rightX,
                                        startY = targetY,
                                        maxWidth = rightW,
                                        paint = textPaint,
                                        maxLines = 10
                                    ) + 6f
                                }
                            }
                            pdf.finishPage(page)
                        } else {
                            // In-place layout overlay
                            val pw = 595
                            val ph = (595f * (srcBmp.height.toFloat() / max(1, srcBmp.width).toFloat())).roundToInt().coerceIn(420, 1200)
                            val page = pdf.startPage(PdfDocument.PageInfo.Builder(pw, ph, pIdx + 1).create())
                            val c = page.canvas
                            c.drawColor(android.graphics.Color.WHITE)
                            c.drawBitmap(srcBmp, null, RectF(0f, 0f, pw.toFloat(), ph.toFloat()), bmpPaint)

                            for (blk in blocks) {
                                val rx0 = blk.leftNorm * pw
                                val ry0 = blk.topNorm * ph
                                val rx1 = blk.rightNorm * pw
                                val ry1 = blk.bottomNorm * ph
                                c.drawRect(RectF(rx0 - 2f, ry0 - 2f, rx1 + 2f, ry1 + 2f), whiteFill)
                                textPaint.textSize = blk.fontSizePt.coerceIn(8f, 15f)
                                drawWrappedTextLines(
                                    canvas = c,
                                    text = blk.translatedText,
                                    x = rx0,
                                    startY = ry0 + textPaint.textSize,
                                    maxWidth = (rx1 - rx0).coerceAtLeast(36f),
                                    paint = textPaint,
                                    maxLines = 8
                                )
                            }
                            pdf.finishPage(page)
                        }
                    }

                    val bos = ByteArrayOutputStream()
                    pdf.writeTo(bos)
                    bos.toByteArray()
                } finally {
                    pdf.close()
                }
            } finally {
                pageBitmaps.forEach { runCatching { it.recycle() } }
            }
        }
    }

    suspend fun stampStraddleSealOnPdfAndroid(
        context: Context,
        pdfUri: Uri,
        sealConfig: OfficialSealConfig,
        centerYNorm: Float
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = AndroidDocHubBridge.renderPdfPagesToBitmaps(context, pdfUri, maxPages = 40, maxEdge = 1500).getOrThrow()
            try {
                if (pages.isEmpty()) error("PDF 中未包含有效页面")
                val n = pages.size
                val stampedPages = pages.mapIndexed { idx, src ->
                    val mutable = src.copy(Bitmap.Config.ARGB_8888, true)
                    val c = Canvas(mutable)
                    val sealDiam = (mutable.height * 0.18f).coerceIn(96f, 360f)
                    val sealW = sealDiam
                    val sealH = if (sealConfig.shape == OfficialSealShape.OVAL) sealDiam * 0.72f else sealDiam
                    val stripW = (sealW / n.toFloat()).coerceAtLeast(6f)
                    val dstLeft = mutable.width - stripW
                    val dstTop = (centerYNorm.coerceIn(0.15f, 0.85f) * mutable.height - sealH * 0.5f)
                        .coerceIn(4f, max(4f, mutable.height - sealH - 4f))

                    // Vector-render the full circular/oval Chinese official seal clipped to slice [idx/n, (idx+1)/n] flush to right edge
                    val fullSealLeft = dstLeft - idx * stripW
                    c.save()
                    c.clipRect(dstLeft, dstTop, mutable.width.toFloat(), dstTop + sealH)
                    AndroidDocHubBridge.drawOfficialSealOnCanvas(
                        c,
                        RectF(fullSealLeft, dstTop, fullSealLeft + sealW, dstTop + sealH),
                        sealConfig
                    )
                    c.restore()
                    mutable
                }
                try {
                    AndroidDocHubBridge.exportPagesToPdf(stampedPages, PdfPageSizeMode.FIT_IMAGE, quality = 90).getOrThrow()
                } finally {
                    stampedPages.forEach { it.recycle() }
                }
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }

    suspend fun fillPdfAcroFormAndroid(
        context: Context,
        pdfUri: Uri,
        rawPdfBytes: ByteArray,
        fields: List<PdfAcroFormField>,
        values: Map<String, String>,
        stampTamperDigestFooter: Boolean
    ): Result<Pair<ByteArray, String>> = withContext(Dispatchers.IO) {
        runCatching {
            val pages = AndroidDocHubBridge.renderPdfPagesToBitmaps(context, pdfUri, maxPages = 40, maxEdge = 1500).getOrThrow()
            try {
                if (pages.isEmpty()) {
                    return@runCatching DocScannerUltimateEngine.fillPdfAcroFormFieldsPureJvm(rawPdfBytes, values)
                }
                val (_, rawDigest) = DocScannerUltimateEngine.fillPdfAcroFormFieldsPureJvm(rawPdfBytes, values)
                val pdf = PdfDocument()
                try {
                    val bmpPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
                    val fieldPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = android.graphics.Color.rgb(15, 23, 42)
                        textSize = 11.5f
                        typeface = Typeface.DEFAULT_BOLD
                    }
                    val footerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        color = android.graphics.Color.rgb(100, 116, 139)
                        textSize = 8.5f
                        typeface = Typeface.MONOSPACE
                    }

                    for ((pIdx, bmp) in pages.withIndex()) {
                        val firstFieldOnPage = fields.firstOrNull { it.pageIndex == pIdx }
                        val pw = (firstFieldOnPage?.pageWidthPt?.roundToInt() ?: 595).coerceIn(200, 1600)
                        val ph = (firstFieldOnPage?.pageHeightPt?.roundToInt() ?: (pw * bmp.height / max(1, bmp.width))).coerceIn(200, 2000)
                        val page = pdf.startPage(PdfDocument.PageInfo.Builder(pw, ph, pIdx + 1).create())
                        val c = page.canvas
                        c.drawColor(android.graphics.Color.WHITE)
                        c.drawBitmap(bmp, null, Rect(0, 0, pw, ph), bmpPaint)

                        for (f in fields) {
                            if (f.pageIndex != pIdx) continue
                            val v = values[f.name]?.trim().orEmpty()
                            if (v.isEmpty()) continue
                            val lx = f.leftNorm * pw
                            val ty = f.topNorm * ph
                            val rx = f.rightNorm * pw
                            val by = f.bottomNorm * ph
                            val boxH = (by - ty).coerceAtLeast(12f)

                            if (f.kind == PdfFormFieldKind.CHECKBOX) {
                                val checked = v.equals("true", ignoreCase = true) || v == "1" || v.equals("yes", ignoreCase = true)
                                if (checked) {
                                    fieldPaint.textSize = (boxH * 0.85f).coerceIn(10f, 22f)
                                    c.drawText("✓", lx + 2f, by - boxH * 0.15f, fieldPaint)
                                }
                            } else {
                                fieldPaint.textSize = (boxH * 0.62f).coerceIn(9f, 16f)
                                drawWrappedTextLines(
                                    canvas = c,
                                    text = v,
                                    x = lx + 3f,
                                    startY = ty + fieldPaint.textSize + 1f,
                                    maxWidth = (rx - lx - 4f).coerceAtLeast(24f),
                                    paint = fieldPaint,
                                    maxLines = 3
                                )
                            }
                        }

                        if (stampTamperDigestFooter && pIdx == pages.lastIndex) {
                            c.drawText(
                                "防篡改校验摘要 (SHA-256): ${rawDigest.take(32)}...",
                                24f,
                                ph - 12f,
                                footerPaint
                            )
                        }
                        pdf.finishPage(page)
                    }

                    val bos = ByteArrayOutputStream()
                    pdf.writeTo(bos)
                    val outBytes = bos.toByteArray()
                    outBytes to DocScannerUltimateEngine.sha256Hex(outBytes)
                } finally {
                    pdf.close()
                }
            } finally {
                pages.forEach { runCatching { it.recycle() } }
            }
        }
    }
}

// ============================================================================
// 1. Native Android TextToSpeech Sentence-Highlighted OCR Proofreading Bar
// ============================================================================

@Composable
fun OcrTtsProofreadingBar(
    ocrText: String,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val mainExecutor = remember(appContext) { ContextCompat.getMainExecutor(appContext) }

    val sentences: List<ProofreadSentenceSpan> = remember(ocrText) {
        DocScannerUltimateEngine.splitTextIntoProofreadSentences(ocrText)
    }

    var ttsRef by remember { mutableStateOf<TextToSpeech?>(null) }
    var ttsReady by remember { mutableStateOf(false) }
    var isSpeaking by remember { mutableStateOf(false) }
    var activeIdx by remember { mutableIntStateOf(0) }
    var speechRate by remember { mutableFloatStateOf(1.0f) }

    fun speakSentenceAt(index: Int, engine: TextToSpeech?) {
        val tts = engine ?: ttsRef ?: return
        if (sentences.isEmpty()) return
        val clamped = index.coerceIn(0, sentences.lastIndex)
        activeIdx = clamped
        isSpeaking = true
        tts.setSpeechRate(speechRate)
        val params = Bundle()
        tts.speak(sentences[clamped].text, TextToSpeech.QUEUE_FLUSH, params, "ocr_sent_$clamped")
    }

    DisposableEffect(appContext) {
        var engine: TextToSpeech? = null
        engine = TextToSpeech(appContext) { status ->
            if (status == TextToSpeech.SUCCESS) {
                val zhRes = engine?.setLanguage(Locale.SIMPLIFIED_CHINESE) ?: TextToSpeech.LANG_MISSING_DATA
                if (zhRes == TextToSpeech.LANG_MISSING_DATA || zhRes == TextToSpeech.LANG_NOT_SUPPORTED) {
                    engine?.setLanguage(Locale.getDefault())
                }
                engine?.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                    override fun onStart(utteranceId: String?) {}
                    override fun onDone(utteranceId: String?) {
                        val idx = utteranceId?.removePrefix("ocr_sent_")?.toIntOrNull() ?: return
                        mainExecutor.execute {
                            if (isSpeaking && idx + 1 < sentences.size) {
                                speakSentenceAt(idx + 1, engine)
                            } else {
                                isSpeaking = false
                            }
                        }
                    }

                    @Deprecated("Deprecated in Java")
                    override fun onError(utteranceId: String?) {
                        mainExecutor.execute { isSpeaking = false }
                    }
                })
                ttsReady = true
            }
        }
        ttsRef = engine

        onDispose {
            isSpeaking = false
            ttsRef = null
            runCatching { engine?.stop() }
            runCatching { engine?.shutdown() }
        }
    }

    LaunchedEffect(sentences.size) {
        if (activeIdx >= sentences.size) activeIdx = 0
    }

    if (sentences.isEmpty()) return

    val activeSentence = sentences.getOrNull(activeIdx.coerceIn(0, sentences.lastIndex))

    Surface(
        shape = RoundedCornerShape(10.dp),
        color = StudioPalette.Elevated,
        border = BorderStroke(1.dp, if (isSpeaking) StudioPalette.Success else StudioPalette.BrandRing),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(
                    text = "语音高亮听读校对 (${activeIdx + 1}/${sentences.size} 句)",
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                    color = if (isSpeaking) StudioPalette.Success else StudioPalette.BrandText,
                    modifier = Modifier.weight(1f)
                )
                listOf(0.8f, 1.0f, 1.25f, 1.5f).forEach { rate ->
                    StudioChipButton("${rate}x", selected = speechRate == rate) {
                        speechRate = rate
                        if (isSpeaking) speakSentenceAt(activeIdx, ttsRef)
                    }
                }
            }

            if (activeSentence != null) {
                Surface(
                    shape = RoundedCornerShape(8.dp),
                    color = if (isSpeaking) Color(0x2610B981) else StudioPalette.Card,
                    border = BorderStroke(1.dp, if (isSpeaking) StudioPalette.Success else StudioPalette.BorderSubtle),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = activeSentence.text,
                        fontSize = 12.5.sp,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp)
                    )
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                Button(
                    onClick = {
                        if (!ttsReady) {
                            onNotify("系统语音朗读引擎正在初始化，请稍候再试")
                        } else if (isSpeaking) {
                            isSpeaking = false
                            runCatching { ttsRef?.stop() }
                        } else {
                            speakSentenceAt(activeIdx, ttsRef)
                        }
                    },
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.weight(1.2f)
                ) {
                    Text(if (isSpeaking) "暂停朗读" else "开始听读校对", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    enabled = activeIdx > 0,
                    onClick = {
                        val prev = (activeIdx - 1).coerceAtLeast(0)
                        activeIdx = prev
                        if (isSpeaking) speakSentenceAt(prev, ttsRef)
                    },
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.weight(1f)
                ) { Text("上一句", fontSize = 11.5.sp) }
                OutlinedButton(
                    enabled = activeIdx < sentences.lastIndex,
                    onClick = {
                        val next = (activeIdx + 1).coerceAtMost(sentences.lastIndex)
                        activeIdx = next
                        if (isSpeaking) speakSentenceAt(next, ttsRef)
                    },
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.weight(1f)
                ) { Text("下一句", fontSize = 11.5.sp) }
            }
        }
    }
}

// ============================================================================
// 2. Zero-Config Official OneID Personal Cloud Document Vault Card
// ============================================================================

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OneIdPersonalCloudVaultCard(
    localConvertedFiles: List<ConvertedFileRecord>,
    onSaveDownloadedFile: suspend (ByteArray, String, String, String, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onSetBusy: (String) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val secretStore = remember { SecureSecretStore(appContext) }
    val scope = rememberCoroutineScope()

    var session by remember { mutableStateOf(OneIdCloudVaultClient.loadSession(secretStore)) }
    var accountInput by remember { mutableStateOf("") }
    var passwordInput by remember { mutableStateOf("") }
    var loggingIn by remember { mutableStateOf(false) }

    var currentFolder by remember { mutableStateOf("/") }
    var showTrash by remember { mutableStateOf(false) }
    var quota by remember { mutableStateOf<VaultQuotaInfo?>(null) }
    var subfolders by remember { mutableStateOf<List<String>>(emptyList()) }
    var items by remember { mutableStateOf<List<VaultCloudItem>>(emptyList()) }
    var loadingVault by remember { mutableStateOf(false) }
    var vaultErr by remember { mutableStateOf("") }
    var showMkdirDialog by remember { mutableStateOf(false) }
    var mkdirInput by remember { mutableStateOf("") }

    suspend fun withValidToken(): String? {
        val cur = session ?: return null
        val fresh = OneIdCloudVaultClient.ensureFreshSession(cur, secretStore).getOrElse { cur }
        session = fresh
        return fresh.accessToken
    }

    fun refreshVault(targetFolder: String = currentFolder, trashMode: Boolean = showTrash) {
        if (session == null) return
        loadingVault = true
        vaultErr = ""
        scope.launch {
            val tok = withValidToken()
            if (tok == null) {
                loadingVault = false
                return@launch
            }
            val qRes = OneIdCloudVaultClient.getQuota(tok)
            val lRes = OneIdCloudVaultClient.listItems(tok, targetFolder, trashMode)
            loadingVault = false
            qRes.onSuccess { quota = it }
            lRes.onSuccess { resp ->
                currentFolder = resp.currentFolder
                subfolders = resp.folders
                items = resp.items
            }.onFailure { err ->
                vaultErr = err.message ?: "读取个人云空间失败"
            }
        }
    }

    LaunchedEffect(session?.sub) {
        if (session != null) {
            refreshVault("/", false)
        }
    }

    val uploadDocPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null || session == null) return@rememberLauncherForActivityResult
        scope.launch {
            val fname = runCatching {
                appContext.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull()?.takeIf { it.isNotBlank() } ?: "文档_${System.currentTimeMillis() / 1000}.pdf"
            val mime = appContext.contentResolver.getType(uri) ?: "application/octet-stream"
            onSetBusy("正在加密直传「$fname」到官方个人云空间...")
            val tok = withValidToken()
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val bytes = appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        ?: error("无法读取所选本地文件")
                    OneIdCloudVaultClient.uploadFile(tok ?: error("会话已失效"), currentFolder, fname, mime, bytes).getOrThrow()
                }
            }
            onSetBusy("")
            res.onSuccess {
                onNotify("已上传至官方个人云空间：$fname")
                refreshVault(currentFolder, showTrash)
            }.onFailure { err ->
                onNotify("上传云空间失败：${err.message}")
            }
        }
    }

    StudioSectionCard {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    "官方个人云文档空间（登录即用 · 免配置）",
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.BrandText
                )
                Text(
                    "无需申请任何第三方开发密钥或填写地址，使用官方通行证账号即可多端加密同步扫描件与转换文档",
                    fontSize = 11.sp,
                    color = StudioPalette.TextMuted
                )
            }
            val activeSession = session
            if (activeSession != null) {
                TextButton(
                    onClick = {
                        OneIdCloudVaultClient.clearSession(secretStore)
                        session = null
                        quota = null
                        items = emptyList()
                        onNotify("已退出官方个人云空间账号")
                    },
                    contentPadding = PaddingValues(horizontal = 6.dp, vertical = 2.dp)
                ) {
                    Text("退出(${activeSession.username.take(8)})", fontSize = 11.sp, color = StudioPalette.Danger)
                }
            }
        }

        if (session == null) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedTextField(
                    value = accountInput,
                    onValueChange = { accountInput = it },
                    singleLine = true,
                    label = { Text("官方账号 / 邮箱 / 手机", fontSize = 11.5.sp) },
                    modifier = Modifier.weight(1f)
                )
                OutlinedTextField(
                    value = passwordInput,
                    onValueChange = { passwordInput = it },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    label = { Text("登录密码", fontSize = 11.5.sp) },
                    modifier = Modifier.weight(1f)
                )
            }
            Button(
                enabled = !loggingIn && accountInput.isNotBlank() && passwordInput.isNotBlank(),
                onClick = {
                    loggingIn = true
                    scope.launch {
                        val res = OneIdCloudVaultClient.loginOneIdDirect(accountInput, passwordInput)
                        loggingIn = false
                        res.onSuccess { sess ->
                            OneIdCloudVaultClient.saveSession(secretStore, sess)
                            session = sess
                            passwordInput = ""
                            onNotify("已登录官方个人云空间：${sess.username}")
                        }.onFailure { err ->
                            onNotify("登录未成功：${err.message}")
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(10.dp)
            ) {
                Text(if (loggingIn) "正在安全验证通行证..." else "一键登录并开启个人云空间", fontWeight = FontWeight.Bold)
            }
        } else {
            quota?.let { q ->
                val ratio = (q.usedBytes.toFloat() / max(1L, q.quotaBytes).toFloat()).coerceIn(0f, 1f)
                val usedMb = String.format(Locale.US, "%.1f MB", q.usedBytes / (1024.0 * 1024.0))
                val totalMb = String.format(Locale.US, "%.0f MB", q.quotaBytes / (1024.0 * 1024.0))
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(horizontalArrangement = Arrangement.SpaceBetween, modifier = Modifier.fillMaxWidth()) {
                        Text("已用空间：$usedMb / $totalMb · 文档 ${q.itemCount} 份", fontSize = 11.sp, color = StudioPalette.TextSecondary)
                        Text("回收站 ${q.trashCount} 份", fontSize = 11.sp, color = StudioPalette.TextMuted)
                    }
                    LinearProgressIndicator(
                        progress = { ratio },
                        modifier = Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(3.dp)),
                        color = StudioPalette.BrandPrimary,
                        trackColor = StudioPalette.Elevated
                    )
                }
            }

            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Button(
                    onClick = { uploadDocPicker.launch(arrayOf("*/*")) },
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(8.dp)
                ) { Text("上传本地文件", fontSize = 11.5.sp) }

                if (localConvertedFiles.isNotEmpty()) {
                    OutlinedButton(
                        onClick = {
                            val latest = localConvertedFiles.first()
                            val f = File(latest.filePath)
                            if (!f.isFile) {
                                onNotify("最新转换成品本地文件不存在")
                                return@OutlinedButton
                            }
                            scope.launch {
                                onSetBusy("正在同步「${latest.title}」至官方个人云空间...")
                                val tok = withValidToken()
                                val res = withContext(Dispatchers.IO) {
                                    runCatching {
                                        OneIdCloudVaultClient.uploadFile(
                                            accessToken = tok ?: error("未登录"),
                                            folderPath = currentFolder,
                                            fileName = latest.title,
                                            mimeType = "application/octet-stream",
                                            bytes = f.readBytes()
                                        ).getOrThrow()
                                    }
                                }
                                onSetBusy("")
                                res.onSuccess {
                                    onNotify("已同步最新成品「${latest.title}」到个人云空间")
                                    refreshVault(currentFolder, showTrash)
                                }.onFailure { err ->
                                    onNotify("同步失败：${err.message}")
                                }
                            }
                        },
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(8.dp)
                    ) { Text("一键备份最新成品", fontSize = 11.5.sp) }
                }

                OutlinedButton(
                    onClick = { showMkdirDialog = true },
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(8.dp)
                ) { Text("新建文件夹", fontSize = 11.5.sp) }

                StudioChipButton(if (showTrash) "返回正常目录" else "回收站", selected = showTrash) {
                    val next = !showTrash
                    showTrash = next
                    refreshVault(currentFolder, next)
                }

                StudioChipButton("刷新") {
                    refreshVault(currentFolder, showTrash)
                }
            }

            // Folder Navigation Chips
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                StudioChipButton("根目录 /", selected = currentFolder == "/") {
                    refreshVault("/", showTrash)
                }
                subfolders.forEach { dir ->
                    StudioChipButton(dir, selected = currentFolder == dir) {
                        refreshVault(dir, showTrash)
                    }
                }
            }

            if (loadingVault) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                    Text("正在同步云端文档列表…", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                }
            } else if (vaultErr.isNotBlank()) {
                Text(vaultErr, fontSize = 11.5.sp, color = StudioPalette.Danger)
            } else if (items.isEmpty()) {
                Text(
                    if (showTrash) "云空间回收站为空" else "当前云文件夹暂无文档，点击「上传本地文件」或「一键备份最新成品」立即归档",
                    fontSize = 11.5.sp,
                    color = StudioPalette.TextMuted
                )
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    items.filter { !it.isFolder }.take(30).forEach { item ->
                        val isTrashed = item.trashedAtMs > 0L || showTrash
                        Surface(
                            shape = RoundedCornerShape(9.dp),
                            color = StudioPalette.Elevated,
                            border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(item.name, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = StudioPalette.TextPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    val kb = String.format(Locale.US, "%.1f KB", item.sizeBytes / 1024.0)
                                    Text("${item.folderPath} · $kb", fontSize = 10.5.sp, color = StudioPalette.TextMuted)
                                }
                                if (!isTrashed) {
                                    StudioChipButton("下载") {
                                        scope.launch {
                                            onSetBusy("正在从个人云空间下载「${item.name}」...")
                                            val tok = withValidToken() ?: return@launch
                                            val dl = OneIdCloudVaultClient.downloadFile(tok, item.id)
                                            onSetBusy("")
                                            dl.onSuccess { bytes ->
                                                val ext = item.name.substringAfterLast('.', "pdf")
                                                val saved = onSaveDownloadedFile(bytes, item.name, ext, "官方个人云", item.mimeType)
                                                saved.onSuccess { rec ->
                                                    onNotify("已下载至本地：${rec.title}")
                                                    onShareFile(File(rec.filePath), item.mimeType.ifBlank { "application/octet-stream" })
                                                }
                                            }.onFailure { err ->
                                                onNotify("下载失败：${err.message}")
                                            }
                                        }
                                    }
                                    StudioChipButton("删") {
                                        scope.launch {
                                            val tok = withValidToken() ?: return@launch
                                            OneIdCloudVaultClient.trashItem(tok, item.id)
                                                .onSuccess {
                                                    onNotify("已移入云空间回收站：${item.name}")
                                                    refreshVault(currentFolder, showTrash)
                                                }
                                                .onFailure { onNotify("删除失败：${it.message}") }
                                        }
                                    }
                                } else {
                                    StudioChipButton("恢复") {
                                        scope.launch {
                                            val tok = withValidToken() ?: return@launch
                                            OneIdCloudVaultClient.restoreItem(tok, item.id)
                                                .onSuccess {
                                                    onNotify("已恢复文档：${item.name}")
                                                    refreshVault(currentFolder, showTrash)
                                                }
                                                .onFailure { onNotify("恢复失败：${it.message}") }
                                        }
                                    }
                                    StudioChipButton("彻底清除") {
                                        scope.launch {
                                            val tok = withValidToken() ?: return@launch
                                            OneIdCloudVaultClient.purgeItem(tok, item.id)
                                                .onSuccess {
                                                    onNotify("已彻底清除：${item.name}")
                                                    refreshVault(currentFolder, showTrash)
                                                }
                                                .onFailure { onNotify("清除失败：${it.message}") }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (showMkdirDialog) {
        AlertDialog(
            onDismissRequest = { showMkdirDialog = false },
            title = { Text("新建云端文件夹", fontSize = 15.sp) },
            text = {
                OutlinedTextField(
                    value = mkdirInput,
                    onValueChange = { mkdirInput = it },
                    singleLine = true,
                    label = { Text("文件夹名称（如 2026合同归档）") },
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(
                    enabled = mkdirInput.isNotBlank(),
                    onClick = {
                        val target = OneIdCloudVaultClient.normalizeVaultFolderPath("$currentFolder/${mkdirInput.trim()}")
                        showMkdirDialog = false
                        mkdirInput = ""
                        scope.launch {
                            val tok = withValidToken() ?: return@launch
                            OneIdCloudVaultClient.mkdir(tok, target)
                                .onSuccess { created ->
                                    onNotify("已创建文件夹：$created")
                                    refreshVault(created, false)
                                }
                                .onFailure { onNotify("创建失败：${it.message}") }
                        }
                    }
                ) { Text("创建") }
            },
            dismissButton = {
                TextButton(onClick = { showMkdirDialog = false }) { Text("取消") }
            }
        )
    }
}

// ============================================================================
// 3. Exam Question Auto-Segmentation, Mistake Bank & 1-Click Practice Exam A4 PDF
// ============================================================================

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ExamMistakeBankDialog(
    activeScanBitmapPaths: List<String>,
    onSavePracticePdf: suspend (ByteArray, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var mistakes by remember { mutableStateOf(DocScannerUltimateBridge.loadMistakeBank(appContext)) }
    var subjectFilter by remember { mutableStateOf<ExamSubjectTag?>(null) }
    var masteryFilter by remember { mutableStateOf<MistakeMasteryStatus?>(null) }
    var selectedIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    var paperTitle by remember { mutableStateOf("错题巩固专项练习卷") }
    var answerSpacing by remember { mutableStateOf(AnswerSpacePreset.STANDARD) }
    var includeAnswerKey by remember { mutableStateOf(true) }
    var busyText by remember { mutableStateOf("") }
    var editingNoteItem by remember { mutableStateOf<MistakeBankItem?>(null) }

    fun persist(next: List<MistakeBankItem>) {
        mistakes = next
        scope.launch(Dispatchers.IO) { DocScannerUltimateBridge.saveMistakeBank(appContext, next) }
    }

    val examPhotoPicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        if (uris.isNotEmpty()) {
            scope.launch {
                busyText = "正在自动切分题目并擦除手写笔迹 (${uris.size} 页)..."
                val extracted = withContext(Dispatchers.IO) {
                    val out = ArrayList<MistakeBankItem>()
                    uris.take(10).forEachIndexed { idx, u ->
                        val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, u, 2200) ?: return@forEachIndexed
                        try {
                            DocScannerUltimateBridge.extractExamQuestionsFromBitmap(appContext, bmp, "试卷P${idx + 1}")
                                .onSuccess { out.addAll(it) }
                        } finally {
                            bmp.recycle()
                        }
                    }
                    out
                }
                busyText = ""
                if (extracted.isEmpty()) {
                    onNotify("未能从所选试卷照片中拆出题目")
                } else {
                    val merged = extracted + mistakes
                    persist(merged)
                    selectedIds = selectedIds + extracted.map { it.id }
                    onNotify("已自动切分并去手写导入 ${extracted.size} 道题目到错题本")
                }
            }
        }
    }

    val filtered = remember(mistakes, subjectFilter, masteryFilter) {
        mistakes.filter { m ->
            (subjectFilter == null || m.subject == subjectFilter) &&
                (masteryFilter == null || m.mastery == masteryFilter)
        }
    }

    Dialog(onDismissRequest = { if (busyText.isEmpty()) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween, modifier = Modifier.fillMaxWidth()) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("智能错题本 · 自动切题去手写与一键组卷", fontSize = 15.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                        Text("共收录 ${mistakes.size} 道错题 · 已勾选 ${selectedIds.size} 道组卷", fontSize = 11.sp, color = StudioPalette.TextMuted)
                    }
                    TextButton(onClick = onDismiss, enabled = busyText.isEmpty()) { Text("关闭") }
                }

                if (busyText.isNotBlank()) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                        Text(busyText, fontSize = 12.sp, color = StudioPalette.BrandText)
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        enabled = busyText.isEmpty(),
                        onClick = { examPhotoPicker.launch("image/*") },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp)
                    ) { Text("导入试卷自动切题", fontSize = 12.sp) }

                    if (activeScanBitmapPaths.isNotEmpty()) {
                        OutlinedButton(
                            enabled = busyText.isEmpty(),
                            onClick = {
                                scope.launch {
                                    busyText = "正在从当前扫描页切分错题并去手写..."
                                    val extracted = withContext(Dispatchers.IO) {
                                        val list = ArrayList<MistakeBankItem>()
                                        activeScanBitmapPaths.forEachIndexed { idx, path ->
                                            val bmp = StudioBitmapEngine.loadBitmapFromFile(path, 2200) ?: return@forEachIndexed
                                            try {
                                                DocScannerUltimateBridge.extractExamQuestionsFromBitmap(appContext, bmp, "扫描卷P${idx + 1}")
                                                    .onSuccess { list.addAll(it) }
                                            } finally {
                                                bmp.recycle()
                                            }
                                        }
                                        list
                                    }
                                    busyText = ""
                                    if (extracted.isNotEmpty()) {
                                        persist(extracted + mistakes)
                                        selectedIds = selectedIds + extracted.map { it.id }
                                        onNotify("已从当前扫描卷导入 ${extracted.size} 道净版题目")
                                    } else {
                                        onNotify("当前扫描页未识别到题目文字")
                                    }
                                }
                            },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(9.dp)
                        ) { Text("切分当前扫描卷(${activeScanBitmapPaths.size}页)", fontSize = 11.5.sp) }
                    }
                }

                // Subject & Mastery Filters
                Row(modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StudioChipButton("全部学科", selected = subjectFilter == null) { subjectFilter = null }
                    ExamSubjectTag.entries.forEach { s ->
                        StudioChipButton(s.label, selected = subjectFilter == s) { subjectFilter = s }
                    }
                }
                Row(modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StudioChipButton("全部状态", selected = masteryFilter == null) { masteryFilter = null }
                    MistakeMasteryStatus.entries.forEach { st ->
                        StudioChipButton(st.label, selected = masteryFilter == st) { masteryFilter = st }
                    }
                    StudioChipButton("全选当前(${filtered.size})") {
                        selectedIds = filtered.map { it.id }.toSet()
                    }
                }

                // Mistake Cards List
                Column(
                    modifier = Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (filtered.isEmpty()) {
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = StudioPalette.Card,
                            border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text(
                                "点击上方「导入试卷自动切题」，系统将自动按题号拆分每道题、自动擦除蓝黑红笔手写痕迹并归类到对应学科。",
                                fontSize = 12.sp,
                                color = StudioPalette.TextMuted,
                                modifier = Modifier.padding(14.dp)
                            )
                        }
                    } else {
                        filtered.forEach { item ->
                            val isSel = item.id in selectedIds
                            val cropBmp = remember(item.croppedImagePath) {
                                if (item.croppedImagePath.isNotBlank() && File(item.croppedImagePath).isFile) {
                                    StudioBitmapEngine.loadBitmapFromFile(item.croppedImagePath, 900)
                                } else null
                            }
                            Surface(
                                shape = RoundedCornerShape(10.dp),
                                color = StudioPalette.Card,
                                border = BorderStroke(if (isSel) 1.5.dp else 1.dp, if (isSel) StudioPalette.BrandText else StudioPalette.BorderSubtle),
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                        Checkbox(
                                            checked = isSel,
                                            onCheckedChange = { on ->
                                                selectedIds = if (on) selectedIds + item.id else selectedIds - item.id
                                            }
                                        )
                                        Text(item.title, fontSize = 12.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary, modifier = Modifier.weight(1f))
                                        StudioChipButton(item.subject.label, selected = true) {
                                            val list = ExamSubjectTag.entries
                                            val nxt = list[(list.indexOf(item.subject) + 1) % list.size]
                                            persist(mistakes.map { if (it.id == item.id) it.copy(subject = nxt) else it })
                                        }
                                        StudioChipButton(item.mastery.label, selected = item.mastery == MistakeMasteryStatus.MASTERED) {
                                            val list = MistakeMasteryStatus.entries
                                            val nxt = list[(list.indexOf(item.mastery) + 1) % list.size]
                                            persist(mistakes.map { if (it.id == item.id) it.copy(mastery = nxt) else it })
                                        }
                                    }
                                    if (cropBmp != null) {
                                        Image(
                                            bitmap = cropBmp.asImageBitmap(),
                                            contentDescription = item.title,
                                            contentScale = ContentScale.FillWidth,
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .heightIn(max = 150.dp)
                                                .clip(RoundedCornerShape(6.dp))
                                                .background(Color.White)
                                        )
                                    } else {
                                        Text(item.questionText, fontSize = 12.sp, color = StudioPalette.TextSecondary, maxLines = 4)
                                    }
                                    Row(horizontalArrangement = Arrangement.SpaceBetween, modifier = Modifier.fillMaxWidth()) {
                                        TextButton(onClick = { editingNoteItem = item }) {
                                            Text(if (item.answerNote.isBlank()) "+ 添加解析批注" else "编辑解析", fontSize = 11.sp)
                                        }
                                        TextButton(onClick = {
                                            runCatching { File(item.croppedImagePath).delete() }
                                            persist(mistakes.filterNot { it.id == item.id })
                                            selectedIds = selectedIds - item.id
                                        }) {
                                            Text("移除", fontSize = 11.sp, color = StudioPalette.Danger)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Practice Exam PDF Composer Footer
                Surface(
                    shape = RoundedCornerShape(11.dp),
                    color = StudioPalette.Card,
                    border = BorderStroke(1.dp, StudioPalette.BorderStrong),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedTextField(
                            value = paperTitle,
                            onValueChange = { paperTitle = it },
                            singleLine = true,
                            label = { Text("A4 练习卷标题", fontSize = 11.sp) },
                            modifier = Modifier.fillMaxWidth()
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            AnswerSpacePreset.entries.forEach { sp ->
                                StudioChipButton(sp.label, selected = answerSpacing == sp) { answerSpacing = sp }
                            }
                            StudioChipButton("附卷末解析页", selected = includeAnswerKey) { includeAnswerKey = !includeAnswerKey }
                        }
                        val chosen = mistakes.filter { it.id in selectedIds }.ifEmpty { filtered }
                        Button(
                            enabled = busyText.isEmpty() && chosen.isNotEmpty(),
                            onClick = {
                                scope.launch {
                                    busyText = "正在排版生成 A4 错题重练试卷 (${chosen.size} 题)..."
                                    val res = withContext(Dispatchers.IO) {
                                        val pdfBytes = DocScannerUltimateBridge.buildPracticeExamPdfWithAndroidCanvas(
                                            paperTitle = paperTitle,
                                            items = chosen,
                                            spacing = answerSpacing,
                                            includeAnswerKey = includeAnswerKey
                                        )
                                        val fn = "${paperTitle.trim().ifBlank { "错题练习卷" }}_${System.currentTimeMillis() / 1000}.pdf"
                                        onSavePracticePdf(pdfBytes, fn)
                                    }
                                    busyText = ""
                                    res.onSuccess { rec ->
                                        onNotify("已生成 A4 错题练习卷：${rec.title}")
                                        onShareFile(File(rec.filePath), "application/pdf")
                                    }.onFailure { err ->
                                        onNotify("组卷导出失败：${err.message}")
                                    }
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(9.dp)
                        ) {
                            Text("一键组卷导出 A4 练习卷 PDF (${chosen.size} 题)", fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }
    }

    val noteTarget = editingNoteItem
    if (noteTarget != null) {
        var draft by remember(noteTarget.id) { mutableStateOf(noteTarget.answerNote) }
        AlertDialog(
            onDismissRequest = { editingNoteItem = null },
            title = { Text("错题答案与复习批注", fontSize = 15.sp) },
            text = {
                OutlinedTextField(
                    value = draft,
                    onValueChange = { draft = it },
                    label = { Text("输入标准答案或易错点提示（组卷时可自动附在卷末）") },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 100.dp, max = 200.dp)
                )
            },
            confirmButton = {
                Button(onClick = {
                    persist(mistakes.map { if (it.id == noteTarget.id) it.copy(answerNote = draft.trim()) else it })
                    editingNoteItem = null
                }) { Text("保存批注") }
            },
            dismissButton = {
                TextButton(onClick = { editingNoteItem = null }) { Text("取消") }
            }
        )
    }
}

// ============================================================================
// 4. Dual-Shot Laminated ID / Certificate Anti-Glare Fusion Dialog
// ============================================================================

@Composable
fun DualShotAntiGlareDialog(
    onAddFusedToScanner: (Bitmap) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var shotA by remember { mutableStateOf<Bitmap?>(null) }
    var shotB by remember { mutableStateOf<Bitmap?>(null) }
    var fusedBmp by remember { mutableStateOf<Bitmap?>(null) }
    var fusing by remember { mutableStateOf(false) }

    val pickA = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { u ->
        if (u != null) {
            scope.launch {
                shotA = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, u, 1800) }
            }
        }
    }
    val pickB = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { u ->
        if (u != null) {
            scope.launch {
                shotB = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, u, 1800) }
            }
        }
    }

    LaunchedEffect(shotA, shotB) {
        val a = shotA
        val b = shotB
        if (a != null && b != null) {
            fusing = true
            fusedBmp = withContext(Dispatchers.Default) {
                DocScannerUltimateBridge.fuseDualAntiGlareBitmaps(a, b)
            }
            fusing = false
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize().padding(12.dp), shape = RoundedCornerShape(16.dp), color = StudioPalette.Card) {
            Column(modifier = Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                    Text("塑封证件 / 铜版纸双拍防反光融合", fontSize = 15.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }
                Text(
                    "轻微变换角度拍摄 2 张带反光白斑的身份证、驾驶证、毕业证或铜版纸画册，系统将自动对齐并互补消除眩光高光斑。",
                    fontSize = 11.5.sp,
                    color = StudioPalette.TextMuted
                )

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(onClick = { pickA.launch("image/*") }, modifier = Modifier.weight(1f)) {
                        Text(if (shotA == null) "选第 1 张角度照" else "已选第 1 张 ✓", fontSize = 12.sp)
                    }
                    OutlinedButton(onClick = { pickB.launch("image/*") }, modifier = Modifier.weight(1f)) {
                        Text(if (shotB == null) "选第 2 张互补照" else "已选第 2 张 ✓", fontSize = 12.sp)
                    }
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(StudioPalette.Stage)
                        .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(10.dp)),
                    contentAlignment = Alignment.Center
                ) {
                    when {
                        fusing -> Text("正在配准双图并消除眩光高光斑…", color = StudioPalette.BrandText, fontSize = 12.5.sp)
                        fusedBmp != null -> Image(
                            bitmap = fusedBmp!!.asImageBitmap(),
                            contentDescription = "去反光合成图",
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize()
                        )
                        shotA != null -> Image(
                            bitmap = shotA!!.asImageBitmap(),
                            contentDescription = "第一张照片",
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize()
                        )
                        else -> Text("请依次选择同一证件的两张不同反光位置照片", color = StudioPalette.TextMuted, fontSize = 12.sp)
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        enabled = fusedBmp != null && !fusing,
                        onClick = {
                            val b = fusedBmp ?: return@OutlinedButton
                            scope.launch {
                                val saved = withContext(Dispatchers.IO) {
                                    val jpg = StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.JPEG, 95)
                                    StudioBitmapEngine.saveImageToGallery(
                                        appContext,
                                        jpg,
                                        "PinShot_AntiGlare_${System.currentTimeMillis() / 1000}.jpg",
                                        "image/jpeg"
                                    )
                                }
                                onNotify(if (saved.isSuccess) "无反光合成证件照已保存至相册" else "保存失败")
                            }
                        },
                        modifier = Modifier.weight(1f)
                    ) { Text("存入相册") }

                    Button(
                        enabled = fusedBmp != null && !fusing,
                        onClick = {
                            val b = fusedBmp ?: return@Button
                            onAddFusedToScanner(b.copy(Bitmap.Config.ARGB_8888, false))
                        },
                        modifier = Modifier.weight(1.2f)
                    ) { Text("导入扫描工作台") }
                }
            }
        }
    }
}

// ============================================================================
// 5. Multi-Page PDF Full-Document Translation & Bilingual PDF Exporter Dialog
// ============================================================================

@Composable
fun PdfFullTranslationDialog(
    onTranslateText: (suspend (String, String) -> Result<String>)?,
    onSaveExportedPdf: suspend (ByteArray, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var pdfUri by remember { mutableStateOf<Uri?>(null) }
    var pdfName by remember { mutableStateOf("") }
    var targetLang by remember { mutableStateOf("中文") }
    var mode by remember { mutableStateOf(PdfBilingualExportMode.SIDE_BY_SIDE) }
    var running by remember { mutableStateOf(false) }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u ->
        if (u != null) {
            pdfUri = u
            pdfName = runCatching {
                appContext.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull()?.substringBeforeLast('.') ?: "翻译文档"
        }
    }

    AlertDialog(
        onDismissRequest = { if (!running) onDismiss() },
        title = { Text("多页 PDF 整篇翻译与双语对照导出", fontSize = 15.sp, fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedButton(
                    enabled = !running,
                    onClick = { picker.launch(arrayOf("application/pdf")) },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (pdfUri == null) "选择要整篇翻译的 PDF 文档" else "已选：$pdfName.pdf")
                }

                Text("目标语言", fontSize = 12.sp, color = StudioPalette.TextMuted)
                Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("中文", "英文", "日文", "韩文", "法文", "德文").forEach { lang ->
                        StudioChipButton(lang, selected = targetLang == lang) { targetLang = lang }
                    }
                }

                Text("双语 PDF 排版样式", fontSize = 12.sp, color = StudioPalette.TextMuted)
                PdfBilingualExportMode.entries.forEach { m ->
                    Surface(
                        shape = RoundedCornerShape(9.dp),
                        color = if (mode == m) StudioPalette.BrandSoft else StudioPalette.Elevated,
                        border = BorderStroke(1.dp, if (mode == m) StudioPalette.BrandText else StudioPalette.BorderSubtle),
                        modifier = Modifier.fillMaxWidth().clickable { mode = m }
                    ) {
                        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(m.label, fontSize = 12.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                            Text(m.summary, fontSize = 11.sp, color = StudioPalette.TextMuted)
                        }
                    }
                }

                if (running) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                        Text("正在逐页识别版式并生成双语 PDF…", fontSize = 12.sp, color = StudioPalette.BrandText)
                    }
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !running && pdfUri != null,
                onClick = {
                    val u = pdfUri ?: return@Button
                    running = true
                    scope.launch {
                        val res = DocScannerUltimateBridge.translateFullPdfAndExport(
                            context = appContext,
                            pdfUri = u,
                            targetLang = targetLang,
                            mode = mode,
                            translator = onTranslateText
                        ).mapCatching { bytes ->
                            val suffix = if (mode == PdfBilingualExportMode.SIDE_BY_SIDE) "双栏对照" else "译文回填"
                            onSaveExportedPdf(bytes, "${pdfName}_${targetLang}_${suffix}.pdf").getOrThrow()
                        }
                        running = false
                        res.onSuccess { rec ->
                            onNotify("已生成双语 PDF：${rec.title}")
                            onShareFile(File(rec.filePath), "application/pdf")
                            onDismiss()
                        }.onFailure { err ->
                            onNotify("PDF 全文翻译失败：${err.message}")
                        }
                    }
                }
            ) { Text("开始翻译并导出 PDF") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !running) { Text("取消") }
        }
    )
}

// ============================================================================
// 6. Multi-Page Contract Straddle Seal (骑缝章) & PDF AcroForm Filler Dialog
// ============================================================================

@Composable
fun PdfStraddleSealAndAcroFormDialog(
    initialTab: Int = 0, // 0 = 多页骑缝章, 1 = PDF 表单填写 (AcroForm)
    onSaveExportedPdf: suspend (ByteArray, String, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var tab by remember(initialTab) { mutableIntStateOf(initialTab.coerceIn(0, 1)) }
    var pdfUri by remember { mutableStateOf<Uri?>(null) }
    var pdfTitle by remember { mutableStateOf("") }
    var rawPdfBytes by remember { mutableStateOf<ByteArray?>(null) }
    var running by remember { mutableStateOf(false) }

    // Straddle seal config
    var sealShape by remember { mutableStateOf(OfficialSealShape.CIRCULAR) }
    var sealTopText by remember { mutableStateOf("瞬贴合同审阅专用章") }
    var sealBottomText by remember { mutableStateOf("骑缝核验章") }
    var sealStar by remember { mutableStateOf(true) }
    var centerYNorm by remember { mutableFloatStateOf(0.50f) }

    // AcroForm inspector & filler state
    var formFields by remember { mutableStateOf<List<PdfAcroFormField>>(emptyList()) }
    var fieldValues by remember { mutableStateOf<Map<String, String>>(emptyMap()) }
    var stampDigestFooter by remember { mutableStateOf(true) }
    var customFieldName by remember { mutableStateOf("") }
    var customFieldVal by remember { mutableStateOf("") }
    var customFieldXNorm by remember { mutableFloatStateOf(0.20f) }
    var customFieldYNorm by remember { mutableFloatStateOf(0.30f) }

    val pdfPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u ->
        if (u != null) {
            pdfUri = u
            pdfTitle = runCatching {
                appContext.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull()?.substringBeforeLast('.') ?: "合同文档"
            scope.launch {
                val loaded = withContext(Dispatchers.IO) {
                    val bytes = appContext.contentResolver.openInputStream(u)?.use { it.readBytes() }
                    val fields = if (bytes != null) DocScannerUltimateEngine.inspectPdfAcroFormFields(bytes) else emptyList()
                    bytes to fields
                }
                rawPdfBytes = loaded.first
                formFields = loaded.second
                fieldValues = loaded.second.associate { it.name to it.value }
            }
        }
    }

    Dialog(onDismissRequest = { if (!running) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                    Text("合同骑缝章与 PDF 表单填写", fontSize = 15.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    TextButton(onClick = onDismiss, enabled = !running) { Text("关闭") }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    StudioChipButton("多页合同骑缝章", selected = tab == 0) { tab = 0 }
                    StudioChipButton("PDF 表单识别填写", selected = tab == 1) { tab = 1 }
                }

                OutlinedButton(
                    enabled = !running,
                    onClick = { pdfPicker.launch(arrayOf("application/pdf")) },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (pdfUri == null) "选择合同或表单 PDF 文件" else "已选：$pdfTitle.pdf")
                }

                Column(
                    modifier = Modifier.weight(1f).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    if (tab == 0) {
                        StudioSectionCard {
                            Text("多页合同自动均分骑缝红章", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                            Text(
                                "系统将根据合同总页数 N 把矢量公章纵向均分为 N 等份条带，严丝合缝贴齐每一页右侧边缘；纸质打印展开核验即可完整拼合为一整枚印章。",
                                fontSize = 11.5.sp,
                                color = StudioPalette.TextMuted
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OfficialSealShape.entries.forEach { sh ->
                                    StudioChipButton(sh.label, selected = sealShape == sh) { sealShape = sh }
                                }
                                StudioChipButton("中心五角星", selected = sealStar) { sealStar = !sealStar }
                            }
                            OutlinedTextField(
                                value = sealTopText,
                                onValueChange = { sealTopText = it.take(22) },
                                singleLine = true,
                                label = { Text("印章环形单位名称") },
                                modifier = Modifier.fillMaxWidth()
                            )
                            OutlinedTextField(
                                value = sealBottomText,
                                onValueChange = { sealBottomText = it.take(10) },
                                singleLine = true,
                                label = { Text("印章底部横排文字") },
                                modifier = Modifier.fillMaxWidth()
                            )
                            Text("纵向盖章位置（距页顶 ${(centerYNorm * 100).roundToInt()}%）", fontSize = 12.sp, color = StudioPalette.TextSecondary)
                            Slider(value = centerYNorm, onValueChange = { centerYNorm = it }, valueRange = 0.20f..0.80f)
                        }
                    } else {
                        StudioSectionCard {
                            Text("交互式表单域 (/AcroForm) 识别与填写 (${formFields.size} 项)", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                            if (rawPdfBytes != null && formFields.isEmpty()) {
                                Text("当前 PDF 未内嵌标准交互表单域，您可在下方添加自定义坐标填空项直接印制到页面上：", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                            }
                            formFields.forEach { field ->
                                val curVal = fieldValues[field.name].orEmpty()
                                if (field.kind == PdfFormFieldKind.CHECKBOX) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                        verticalAlignment = Alignment.CenterVertically
                                    ) {
                                        Text("${field.name} (第 ${field.pageIndex + 1} 页勾选框)", fontSize = 12.5.sp, color = StudioPalette.TextPrimary)
                                        Switch(
                                            checked = curVal.equals("true", ignoreCase = true) || curVal == "1",
                                            onCheckedChange = { on ->
                                                fieldValues = fieldValues + (field.name to if (on) "true" else "false")
                                            }
                                        )
                                    }
                                } else {
                                    OutlinedTextField(
                                        value = curVal,
                                        onValueChange = { v -> fieldValues = fieldValues + (field.name to v) },
                                        singleLine = true,
                                        label = { Text("${field.name}（第 ${field.pageIndex + 1} 页）") },
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                }
                            }

                            // Allow adding coordinate field on any PDF (even flat scanned forms)
                            Text("补充坐标填写项（支持无表单域的扁平 PDF）", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = StudioPalette.TextSecondary)
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                                OutlinedTextField(
                                    value = customFieldName,
                                    onValueChange = { customFieldName = it },
                                    singleLine = true,
                                    label = { Text("标签", fontSize = 11.sp) },
                                    modifier = Modifier.weight(0.8f)
                                )
                                OutlinedTextField(
                                    value = customFieldVal,
                                    onValueChange = { customFieldVal = it },
                                    singleLine = true,
                                    label = { Text("填写文字", fontSize = 11.sp) },
                                    modifier = Modifier.weight(1.2f)
                                )
                            }
                            Text(
                                "坐标位置：横向 ${(customFieldXNorm * 100).roundToInt()}% · 纵向 ${(customFieldYNorm * 100).roundToInt()}%",
                                fontSize = 11.sp,
                                color = StudioPalette.TextMuted
                            )
                            Slider(value = customFieldXNorm, onValueChange = { customFieldXNorm = it }, valueRange = 0.05f..0.85f)
                            Slider(value = customFieldYNorm, onValueChange = { customFieldYNorm = it }, valueRange = 0.05f..0.92f)
                            OutlinedButton(
                                enabled = customFieldVal.isNotBlank(),
                                onClick = {
                                    val fname = customFieldName.trim().ifBlank { "填空_${formFields.size + 1}" }
                                    val lx = customFieldXNorm * 595f
                                    val uy = (1f - customFieldYNorm) * 842f
                                    val added = PdfAcroFormField(
                                        objectNum = 9000 + formFields.size,
                                        name = fname,
                                        kind = PdfFormFieldKind.TEXT,
                                        value = customFieldVal,
                                        pageIndex = 0,
                                        rectPt = floatArrayOf(lx, uy - 20f, (lx + 240f).coerceAtMost(575f), uy)
                                    )
                                    formFields = formFields + added
                                    fieldValues = fieldValues + (fname to customFieldVal)
                                    customFieldName = ""
                                    customFieldVal = ""
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) { Text("+ 添加到第 1 页填写清单", fontSize = 11.5.sp) }

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text("在末页附加 SHA-256 防篡改核验摘要角标", fontSize = 12.sp, color = StudioPalette.TextPrimary)
                                Switch(checked = stampDigestFooter, onCheckedChange = { stampDigestFooter = it })
                            }
                        }
                    }
                }

                Button(
                    enabled = !running && pdfUri != null,
                    onClick = {
                        val u = pdfUri ?: return@Button
                        running = true
                        scope.launch {
                            if (tab == 0) {
                                val cfg = OfficialSealConfig(
                                    shape = sealShape,
                                    topUnitText = sealTopText,
                                    bottomLabelText = sealBottomText,
                                    showCenterStar = sealStar
                                )
                                val res = DocScannerUltimateBridge.stampStraddleSealOnPdfAndroid(appContext, u, cfg, centerYNorm)
                                    .mapCatching { bytes ->
                                        onSaveExportedPdf(bytes, "${pdfTitle}_骑缝章.pdf", "合同骑缝章").getOrThrow()
                                    }
                                running = false
                                res.onSuccess { rec ->
                                    onNotify("已加盖多页骑缝章并导出：${rec.title}")
                                    onShareFile(File(rec.filePath), "application/pdf")
                                    onDismiss()
                                }.onFailure { err ->
                                    onNotify("加盖骑缝章失败：${err.message}")
                                }
                            } else {
                                val bytes = rawPdfBytes ?: ByteArray(0)
                                val res = DocScannerUltimateBridge.fillPdfAcroFormAndroid(
                                    context = appContext,
                                    pdfUri = u,
                                    rawPdfBytes = bytes,
                                    fields = formFields,
                                    values = fieldValues,
                                    stampTamperDigestFooter = stampDigestFooter
                                ).mapCatching { (filledBytes, digest) ->
                                    val rec = onSaveExportedPdf(filledBytes, "${pdfTitle}_已填表.pdf", "PDF表单填写").getOrThrow()
                                    rec to digest
                                }
                                running = false
                                res.onSuccess { (rec, digest) ->
                                    onNotify("表单填写完成（校验摘要 ${digest.take(12)}）：${rec.title}")
                                    onShareFile(File(rec.filePath), "application/pdf")
                                    onDismiss()
                                }.onFailure { err ->
                                    onNotify("表单导出失败：${err.message}")
                                }
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(
                        if (running) "正在生成标准 PDF..."
                        else if (tab == 0) "一键加盖全本骑缝章并导出 PDF"
                        else "完成填写并导出防篡改 PDF",
                        fontWeight = FontWeight.Bold
                    )
                }
            }
        }
    }
}
