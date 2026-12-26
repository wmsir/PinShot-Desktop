package cn.fwpt.pinshot.mobile.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.net.URLDecoder
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.Base64
import java.util.Locale
import java.util.concurrent.TimeUnit
import java.util.zip.Inflater
import java.util.zip.InflaterInputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

// ============================================================================
// 1. Exam Question Segmentation, Mistake Bank & Practice Exam A4 PDF Models
// ============================================================================

enum class ExamSubjectTag(val label: String) {
    MATH("数学"),
    PHYSICS("物理"),
    CHEMISTRY("化学"),
    ENGLISH("英语"),
    CHINESE("语文"),
    BIOLOGY("生物"),
    GENERAL("综合")
}

enum class MistakeMasteryStatus(val label: String) {
    UNMASTERED("待攻克"),
    REVIEWING("复习中"),
    MASTERED("已掌握")
}

enum class AnswerSpacePreset(val label: String, val blankHeightPt: Int, val guideLines: Int) {
    COMPACT("紧凑留白", 68, 2),
    STANDARD("标准作答区", 128, 4),
    GENEROUS("宽裕演算区", 210, 6)
}

data class SegmentedExamQuestion(
    val index: Int,
    val questionNumberLabel: String,
    val promptText: String,
    val subjectGuess: ExamSubjectTag,
    val leftNorm: Float,
    val topNorm: Float,
    val rightNorm: Float,
    val bottomNorm: Float
)

data class MistakeBankItem(
    val id: String,
    val title: String,
    val questionText: String,
    val subject: ExamSubjectTag,
    val mastery: MistakeMasteryStatus = MistakeMasteryStatus.UNMASTERED,
    val croppedImagePath: String = "",
    val answerNote: String = "",
    val sourceExamTitle: String = "",
    val createdAtMs: Long = System.currentTimeMillis(),
    val reviewCount: Int = 0
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("title", title)
        put("questionText", questionText)
        put("subject", subject.name)
        put("mastery", mastery.name)
        put("croppedImagePath", croppedImagePath)
        put("answerNote", answerNote)
        put("sourceExamTitle", sourceExamTitle)
        put("createdAtMs", createdAtMs)
        put("reviewCount", reviewCount)
    }

    companion object {
        fun fromJson(o: JSONObject): MistakeBankItem {
            val subjName = o.optString("subject", "GENERAL")
            val subj = ExamSubjectTag.entries.firstOrNull { it.name == subjName } ?: ExamSubjectTag.GENERAL
            val mastName = o.optString("mastery", "UNMASTERED")
            val mast = MistakeMasteryStatus.entries.firstOrNull { it.name == mastName } ?: MistakeMasteryStatus.UNMASTERED
            return MistakeBankItem(
                id = o.optString("id", "mk_${System.currentTimeMillis()}"),
                title = o.optString("title", "错题"),
                questionText = o.optString("questionText", ""),
                subject = subj,
                mastery = mast,
                croppedImagePath = o.optString("croppedImagePath", ""),
                answerNote = o.optString("answerNote", ""),
                sourceExamTitle = o.optString("sourceExamTitle", ""),
                createdAtMs = o.optLong("createdAtMs", 0L),
                reviewCount = o.optInt("reviewCount", 0)
            )
        }
    }
}

// ============================================================================
// 2. Bilingual PDF, Contract Straddle Seal, AcroForm & Page-Turn Models
// ============================================================================

enum class PdfBilingualExportMode(val label: String, val summary: String) {
    SIDE_BY_SIDE("左右双栏对照", "左栏展示原文档页面，右栏按段落对齐呈现译文"),
    IN_PLACE_OVERLAY("原版式回填", "在原页面对应文本区块白底覆盖并回填译文")
}

data class TranslatedPdfPageBlock(
    val leftNorm: Float,
    val topNorm: Float,
    val rightNorm: Float,
    val bottomNorm: Float,
    val sourceText: String,
    val translatedText: String,
    val fontSizePt: Float = 11f
)

data class StraddleSealSlice(
    val pageIndex: Int,
    val totalPages: Int,
    val sliceRgba: ByteArray,
    val sliceWidth: Int,
    val sliceHeight: Int,
    val targetLeftNorm: Float,
    val targetTopNorm: Float,
    val targetRightNorm: Float,
    val targetBottomNorm: Float
)

enum class PdfFormFieldKind(val label: String) {
    TEXT("文本输入"),
    CHECKBOX("勾选框"),
    CHOICE("下拉选项")
}

data class PdfAcroFormField(
    val objectNum: Int,
    val name: String,
    val kind: PdfFormFieldKind,
    val value: String,
    val pageIndex: Int,
    val rectPt: FloatArray,
    val pageWidthPt: Float = 595f,
    val pageHeightPt: Float = 842f
) {
    val leftNorm: Float
        get() = (min(rectPt[0], rectPt[2]) / max(1f, pageWidthPt)).coerceIn(0f, 1f)
    val rightNorm: Float
        get() = (max(rectPt[0], rectPt[2]) / max(1f, pageWidthPt)).coerceIn(0f, 1f)
    val topNorm: Float
        get() = ((pageHeightPt - max(rectPt[1], rectPt[3])) / max(1f, pageHeightPt)).coerceIn(0f, 1f)
    val bottomNorm: Float
        get() = ((pageHeightPt - min(rectPt[1], rectPt[3])) / max(1f, pageHeightPt)).coerceIn(0f, 1f)
}

enum class PageTurnPhase(val label: String) {
    READY_FIRST_PAGE("等待首帧稳定"),
    COOLDOWN_WAIT_TURN("已拍·请翻至下一页"),
    TURNING_PAGE("检测到翻页动作..."),
    SETTLING_STILLNESS("翻页静止·正在对焦稳拍"),
    TRIGGER_SHUTTER("对焦清晰·自动快门")
}

data class PageTurnEvaluation(
    val phase: PageTurnPhase,
    val motionMad: Float,
    val laplacianSharpness: Float,
    val stillnessElapsedMs: Long,
    val shouldFireShutter: Boolean
)

data class ProofreadSentenceSpan(
    val index: Int,
    val text: String,
    val startOffset: Int,
    val endOffset: Int
)

// ============================================================================
// 3. Native Electronic PDF Styled Text / Table / Hyperlink Models
// ============================================================================

data class NativePdfTextRun(
    val text: String,
    val pageIndex: Int,
    val xPt: Float,
    val yTopPt: Float,
    val fontSizePt: Float,
    val bold: Boolean,
    val colorHex: String,
    val hyperlinkUrl: String = ""
)

data class NativePdfHyperlink(
    val pageIndex: Int,
    val leftPt: Float,
    val topPt: Float,
    val rightPt: Float,
    val bottomPt: Float,
    val url: String
)

data class NativePdfExtractedPage(
    val pageIndex: Int,
    val widthPt: Float,
    val heightPt: Float,
    val runs: List<NativePdfTextRun>,
    val tables: List<RecognizedTable>,
    val hyperlinks: List<NativePdfHyperlink>
)

data class NativePdfDocumentExtract(
    val pages: List<NativePdfExtractedPage>,
    val hasElectronicText: Boolean
)

// ============================================================================
// 4. Pure-JVM Document Scanner Ultimate Engine
// ============================================================================

object DocScannerUltimateEngine {

    private val TOP_QUESTION_START_RE = Regex(
        """^\s*(?:第\s*[0-9一二三四五六七八九十百]+\s*题|[一二三四五六七八九十]+\s*[、.．]|[0-9]{1,2}\s*[.、．)]|[(（]\s*[0-9]{1,2}\s*[)）]|Q(?:uestion)?\s*[0-9]{1,2}\b)""",
        RegexOption.IGNORE_CASE
    )
    private val OPTION_CHOICE_RE = Regex("""^\s*[A-DＡ-Ｄ]\s*[.、．)）]""")

    fun serializeMistakeBankJson(items: List<MistakeBankItem>): String {
        val arr = JSONArray()
        for (item in items) {
            arr.put(item.toJson())
        }
        return arr.toString()
    }

    fun deserializeMistakeBankJson(raw: String): List<MistakeBankItem> {
        val trimmed = raw.trim()
        if (trimmed.isEmpty() || !trimmed.startsWith("[")) return emptyList()
        return runCatching {
            val arr = JSONArray(trimmed)
            val list = ArrayList<MistakeBankItem>(arr.length())
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                list.add(MistakeBankItem.fromJson(obj))
            }
            list
        }.getOrDefault(emptyList())
    }

    fun guessExamSubject(text: String): ExamSubjectTag {
        val t = text.trim()
        if (t.isEmpty()) return ExamSubjectTag.GENERAL
        val lower = t.lowercase(Locale.ROOT)
        if (listOf("mol", "溶液", "反应", "化学", "酸碱", "氧化", "沉淀", "h2so4", "naoh", "co2", "离子").any { lower.contains(it) }) {
            return ExamSubjectTag.CHEMISTRY
        }
        if (listOf("加速度", "电压", "电流", "电阻", "磁场", "动能", "牛顿", "滑轮", "电场", "摩擦").any { lower.contains(it) }) {
            return ExamSubjectTag.PHYSICS
        }
        if (listOf("细胞", "染色体", "基因", "光合作用", "蛋白质", "生态", "遗传").any { lower.contains(it) }) {
            return ExamSubjectTag.BIOLOGY
        }
        if (listOf("函数", "方程", "已知", "求证", "向量", "椭圆", "抛物线", "三角形", "sin", "cos", "log", "数列", "导数", "\\frac").any { lower.contains(it) }) {
            return ExamSubjectTag.MATH
        }
        var asciiLetters = 0
        var cjkChars = 0
        for (c in t) {
            if (c in 'A'..'Z' || c in 'a'..'z') asciiLetters++
            else if (c.code in 0x4E00..0x9FFF) cjkChars++
        }
        if (asciiLetters >= 18 && asciiLetters > cjkChars * 2) {
            return ExamSubjectTag.ENGLISH
        }
        if (listOf("文言文", "阅读下面", "古诗", "修辞", "作者", "成语").any { lower.contains(it) }) {
            return ExamSubjectTag.CHINESE
        }
        return ExamSubjectTag.GENERAL
    }

    /**
     * Automatically segments an exam page's OCR line boxes into distinct question regions.
     */
    fun segmentExamQuestions(
        lines: List<OcrLineBox>,
        pageWidth: Float,
        pageHeight: Float
    ): List<SegmentedExamQuestion> {
        val pw = max(1f, pageWidth)
        val ph = max(1f, pageHeight)
        val valid = lines.filter { it.text.isNotBlank() && it.bottom > it.top && it.right > it.left }
            .sortedWith(compareBy<OcrLineBox> { it.top }.thenBy { it.left })
        if (valid.isEmpty()) return emptyList()

        // Group lines into reading rows first
        val rows = ArrayList<MutableList<OcrLineBox>>()
        for (box in valid) {
            val h = max(6f, box.bottom - box.top)
            val cy = (box.top + box.bottom) * 0.5f
            val lastRow = rows.lastOrNull()
            if (lastRow != null) {
                val rTop = lastRow.minOf { it.top }
                val rBot = lastRow.maxOf { it.bottom }
                val rCy = (rTop + rBot) * 0.5f
                if (abs(cy - rCy) <= max(h, rBot - rTop) * 0.62f) {
                    lastRow.add(box)
                    continue
                }
            }
            rows.add(mutableListOf(box))
        }
        rows.forEach { r -> r.sortBy { it.left } }

        data class RowCluster(
            val text: String,
            val left: Float,
            val top: Float,
            val right: Float,
            val bottom: Float
        )

        val rowClusters = rows.map { r ->
            RowCluster(
                text = r.joinToString(" ") { it.text.trim() },
                left = r.minOf { it.left },
                top = r.minOf { it.top },
                right = r.maxOf { it.right },
                bottom = r.maxOf { it.bottom }
            )
        }

        val avgRowH = (rowClusters.map { it.bottom - it.top }.average().toFloat()).coerceAtLeast(10f)
        val starterIndices = ArrayList<Int>()
        for (i in rowClusters.indices) {
            val row = rowClusters[i]
            val txt = row.text.trim()
            if (OPTION_CHOICE_RE.containsMatchIn(txt)) continue
            val m = TOP_QUESTION_START_RE.find(txt)
            if (m != null) {
                starterIndices.add(i)
            } else if (starterIndices.isNotEmpty() && i > 0) {
                // Large vertical whitespace gap with left-aligned non-option starter
                val prev = rowClusters[i - 1]
                val gap = row.top - prev.bottom
                if (gap > avgRowH * 2.4f && txt.length >= 8 && !txt.startsWith("答") && !txt.startsWith("解")) {
                    starterIndices.add(i)
                }
            }
        }

        if (starterIndices.isEmpty()) {
            val fullText = rowClusters.joinToString("\n") { it.text }
            val padX = pw * 0.02f
            val padY = ph * 0.015f
            return listOf(
                SegmentedExamQuestion(
                    index = 0,
                    questionNumberLabel = "第 1 题",
                    promptText = fullText,
                    subjectGuess = guessExamSubject(fullText),
                    leftNorm = ((rowClusters.minOf { it.left } - padX) / pw).coerceIn(0f, 0.95f),
                    topNorm = ((rowClusters.minOf { it.top } - padY) / ph).coerceIn(0f, 0.95f),
                    rightNorm = ((rowClusters.maxOf { it.right } + padX) / pw).coerceIn(0.05f, 1f),
                    bottomNorm = ((rowClusters.maxOf { it.bottom } + padY) / ph).coerceIn(0.05f, 1f)
                )
            )
        }

        val pageMinX = rowClusters.minOf { it.left }
        val pageMaxX = rowClusters.maxOf { it.right }
        val padX = pw * 0.022f
        val padTop = avgRowH * 0.35f
        val padBot = avgRowH * 0.45f

        val out = ArrayList<SegmentedExamQuestion>(starterIndices.size)
        for (qIdx in starterIndices.indices) {
            val startRow = starterIndices[qIdx]
            val endRowExclusive = if (qIdx + 1 < starterIndices.size) starterIndices[qIdx + 1] else rowClusters.size
            val slice = rowClusters.subList(startRow, endRowExclusive)
            val prompt = slice.joinToString("\n") { it.text.trim() }
            val anchorMatch = TOP_QUESTION_START_RE.find(slice.first().text.trim())?.value?.trim()
                ?.trimEnd('.', '、', '．', ')')
                .orEmpty()
            val label = if (anchorMatch.isNotEmpty()) {
                if (anchorMatch.startsWith("第") || anchorMatch.contains("题")) anchorMatch else "第 $anchorMatch 题"
            } else {
                "第 ${qIdx + 1} 题"
            }

            val topPx = max(0f, slice.minOf { it.top } - padTop)
            val nextTopPx = if (endRowExclusive < rowClusters.size) rowClusters[endRowExclusive].top else ph
            val rawBot = slice.maxOf { it.bottom } + padBot
            val botPx = min(ph, min(rawBot, max(slice.maxOf { it.bottom } + 2f, nextTopPx - avgRowH * 0.15f)))
            val leftPx = max(0f, min(pageMinX, slice.minOf { it.left }) - padX)
            val rightPx = min(pw, max(pageMaxX, slice.maxOf { it.right }) + padX)

            val lNorm = (leftPx / pw).coerceIn(0f, 0.96f)
            val tNorm = (topPx / ph).coerceIn(0f, 0.96f)
            val rNorm = (rightPx / pw).coerceIn(lNorm + 0.04f, 1f)
            val bNorm = (botPx / ph).coerceIn(tNorm + 0.03f, 1f)

            out.add(
                SegmentedExamQuestion(
                    index = out.size,
                    questionNumberLabel = label,
                    promptText = prompt,
                    subjectGuess = guessExamSubject(prompt),
                    leftNorm = lNorm,
                    topNorm = tNorm,
                    rightNorm = rNorm,
                    bottomNorm = bNorm
                )
            )
        }
        return out
    }

    /**
     * Crops an individual segmented question from the exam RGBA buffer and erases blue/red/pencil handwriting.
     */
    fun cropAndEraseQuestionHandwritingRgba(
        pageRgba: ByteArray,
        pageWidth: Int,
        pageHeight: Int,
        question: SegmentedExamQuestion
    ): RgbaImageBuffer {
        if (pageWidth < 4 || pageHeight < 4 || pageRgba.size < pageWidth * pageHeight * 4) {
            return RgbaImageBuffer(ByteArray(16) { 255.toByte() }, 2, 2)
        }
        val x0 = (question.leftNorm.coerceIn(0f, 0.98f) * pageWidth).roundToInt().coerceIn(0, pageWidth - 2)
        val y0 = (question.topNorm.coerceIn(0f, 0.98f) * pageHeight).roundToInt().coerceIn(0, pageHeight - 2)
        val x1 = (question.rightNorm.coerceIn(0.02f, 1f) * pageWidth).roundToInt().coerceIn(x0 + 2, pageWidth)
        val y1 = (question.bottomNorm.coerceIn(0.02f, 1f) * pageHeight).roundToInt().coerceIn(y0 + 2, pageHeight)
        val cw = x1 - x0
        val ch = y1 - y0
        val cropped = ByteArray(cw * ch * 4)
        for (y in 0 until ch) {
            System.arraycopy(pageRgba, ((y0 + y) * pageWidth + x0) * 4, cropped, y * cw * 4, cw * 4)
        }
        val cleaned = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            cropped,
            cw,
            ch,
            ScanEnhanceFilter.ERASE_HANDWRITING
        )
        return RgbaImageBuffer(cleaned, cw, ch)
    }

    private fun escapePdfLiteralAscii(raw: String): String {
        val sb = StringBuilder(raw.length + 8)
        for (c in raw) {
            when (c) {
                '\\' -> sb.append("\\\\")
                '(' -> sb.append("\\(")
                ')' -> sb.append("\\)")
                in ' '..'~' -> sb.append(c)
                else -> sb.append('?')
            }
        }
        return sb.toString()
    }

    private fun encodePdfUtf16Hex(raw: String): String {
        val utf16 = raw.toByteArray(StandardCharsets.UTF_16BE)
        val sb = StringBuilder(4 + utf16.size * 2)
        sb.append("FEFF")
        for (b in utf16) {
            sb.append(String.format(Locale.US, "%02X", b.toInt() and 0xFF))
        }
        return sb.toString()
    }

    /**
     * Pure-JVM Multi-Page A4 Practice Exam PDF 1.4 Composer (`595 x 842 pt`).
     * Supports embedded JPEG question crops, configurable blank answer spaces with dashed ruling lines,
     * automatic multi-page pagination, and an optional end-of-paper Answer/Notes Reference page.
     */
    fun composeMistakePracticeExamPdfBytes(
        paperTitle: String,
        items: List<MistakeBankItem>,
        questionJpegsById: Map<String, Triple<ByteArray, Int, Int>> = emptyMap(),
        spacing: AnswerSpacePreset = AnswerSpacePreset.STANDARD,
        includeAnswerKeyPage: Boolean = true
    ): ByteArray {
        require(items.isNotEmpty()) { "请至少选择 1 道错题进行组卷" }
        val pageW = 595
        val pageH = 842
        val marginX = 42f
        val contentW = pageW - marginX * 2f
        val topStart = 768f
        val bottomMargin = 48f

        data class PlacedImg(
            val resName: String,
            val jpeg: ByteArray,
            val pxW: Int,
            val pxH: Int,
            val xPt: Float,
            val yBottomPt: Float,
            val drawWPt: Float,
            val drawHPt: Float
        )

        data class ComposedPage(
            val streamCommands: String,
            val images: List<PlacedImg>
        )

        val pages = ArrayList<ComposedPage>()
        var curCmds = StringBuilder()
        var curImgs = ArrayList<PlacedImg>()
        var cursorY = topStart
        var imgSeq = 1

        fun startHeaderOnCurrentPage(pageNumber: Int) {
            curCmds.append("q 0.15 0.39 0.92 RG 1.2 w ")
                .append(String.format(Locale.US, "%.1f %.1f m %.1f %.1f l S Q\n", marginX, 790f, pageW - marginX, 790f))
            val safeAsciiHeader = "Practice Exam - Page $pageNumber (${items.size} Questions | ${spacing.name})"
            curCmds.append("BT /F1 11 Tf 0.12 0.16 0.23 rg ")
                .append(String.format(Locale.US, "%.1f %.1f Td (%s) Tj ET\n", marginX, 800f, escapePdfLiteralAscii(safeAsciiHeader)))
            cursorY = 772f
        }

        fun flushPage() {
            if (curCmds.isNotEmpty() || curImgs.isNotEmpty()) {
                pages.add(ComposedPage(curCmds.toString(), curImgs.toList()))
                curCmds = StringBuilder()
                curImgs = ArrayList()
            }
        }

        startHeaderOnCurrentPage(1)

        for ((idx, item) in items.withIndex()) {
            val imgSpec = questionJpegsById[item.id]?.takeIf { it.first.isNotEmpty() && it.second > 0 && it.third > 0 }
            val imgDrawW: Float
            val imgDrawH: Float
            if (imgSpec != null) {
                val aspect = imgSpec.third.toFloat() / max(1, imgSpec.second).toFloat()
                imgDrawW = min(contentW, 480f)
                imgDrawH = (imgDrawW * aspect).coerceIn(36f, 280f)
            } else {
                imgDrawW = 0f
                imgDrawH = 26f
            }

            val neededH = 22f + imgDrawH + spacing.blankHeightPt + 16f
            if (cursorY - neededH < bottomMargin && cursorY < 750f) {
                flushPage()
                startHeaderOnCurrentPage(pages.size + 1)
            }

            // Question badge bar & ASCII index tag
            val qHeader = "Q${idx + 1}. [${item.subject.name}]"
            curCmds.append("BT /F1 10.5 Tf 0.09 0.25 0.68 rg ")
                .append(String.format(Locale.US, "%.1f %.1f Td (%s) Tj ET\n", marginX, cursorY, escapePdfLiteralAscii(qHeader)))
            cursorY -= 16f

            if (imgSpec != null) {
                val resName = "Im$imgSeq"
                imgSeq++
                val yBot = cursorY - imgDrawH
                curImgs.add(
                    PlacedImg(
                        resName = resName,
                        jpeg = imgSpec.first,
                        pxW = imgSpec.second,
                        pxH = imgSpec.third,
                        xPt = marginX,
                        yBottomPt = yBot,
                        drawWPt = imgDrawW,
                        drawHPt = imgDrawH
                    )
                )
                curCmds.append(
                    String.format(
                        Locale.US,
                        "q %.2f 0 0 %.2f %.2f %.2f cm /%s Do Q\n",
                        imgDrawW,
                        imgDrawH,
                        marginX,
                        yBot,
                        resName
                    )
                )
                cursorY = yBot - 10f
            } else {
                val asciiSnippet = item.questionText.replace('\n', ' ').take(76)
                curCmds.append("BT /F1 10 Tf 0.15 0.18 0.24 rg ")
                    .append(String.format(Locale.US, "%.1f %.1f Td (%s) Tj ET\n", marginX + 6f, cursorY - 6f, escapePdfLiteralAscii(asciiSnippet)))
                cursorY -= 24f
            }

            // Dashed answer workspace lines
            val lineCount = spacing.guideLines.coerceIn(1, 10)
            val step = spacing.blankHeightPt.toFloat() / (lineCount + 1)
            curCmds.append("q 0.76 0.81 0.88 RG 0.6 w [3 3] 0 d\n")
            for (ln in 1..lineCount) {
                val ly = cursorY - ln * step
                if (ly > bottomMargin) {
                    curCmds.append(
                        String.format(Locale.US, "%.1f %.1f m %.1f %.1f l S\n", marginX + 8f, ly, pageW - marginX, ly)
                    )
                }
            }
            curCmds.append("Q\n")
            cursorY -= (spacing.blankHeightPt + 14f)
        }

        flushPage()

        if (includeAnswerKeyPage && items.any { it.answerNote.isNotBlank() }) {
            val ansCmd = StringBuilder()
            ansCmd.append("BT /F1 12 Tf 0.10 0.15 0.25 rg ")
                .append(String.format(Locale.US, "%.1f %.1f Td (Answer & Review Notes) Tj ET\n", marginX, 796f))
            var ay = 768f
            for ((idx, item) in items.withIndex()) {
                if (item.answerNote.isBlank()) continue
                val noteLine = "Q${idx + 1}: ${item.answerNote.replace('\n', ' ').take(82)}"
                ansCmd.append("BT /F1 10 Tf 0.20 0.24 0.32 rg ")
                    .append(String.format(Locale.US, "%.1f %.1f Td (%s) Tj ET\n", marginX, ay, escapePdfLiteralAscii(noteLine)))
                ay -= 20f
                if (ay < 60f) break
            }
            pages.add(ComposedPage(ansCmd.toString(), emptyList()))
        }

        // Assemble standard PDF 1.4 binary with exact xref offsets
        // Objects: 1 = Catalog, 2 = Pages, 3 = Font Helvetica (/F1), then per page: contentObj, imageObjs..., pageObj
        val out = ByteArrayOutputStream(32 * 1024)
        out.write("%PDF-1.4\n%\u00E2\u00E3\u00CF\u00D3\n".toByteArray(StandardCharsets.ISO_8859_1))

        val offsets = LinkedHashMap<Int, Int>()
        var nextObjId = 4
        val pageObjIds = ArrayList<Int>(pages.size)

        fun beginObj(id: Int) {
            offsets[id] = out.size()
            out.write("$id 0 obj\n".toByteArray(StandardCharsets.US_ASCII))
        }

        fun endObj() {
            out.write("\nendobj\n".toByteArray(StandardCharsets.US_ASCII))
        }

        // Font object 3
        beginObj(3)
        out.write("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".toByteArray(StandardCharsets.US_ASCII))
        endObj()

        for (pg in pages) {
            val contentId = nextObjId++
            val streamBytes = pg.streamCommands.toByteArray(StandardCharsets.US_ASCII)
            beginObj(contentId)
            out.write("<< /Length ${streamBytes.size} >>\nstream\n".toByteArray(StandardCharsets.US_ASCII))
            out.write(streamBytes)
            out.write("\nendstream".toByteArray(StandardCharsets.US_ASCII))
            endObj()

            val xObjRefs = StringBuilder()
            for (im in pg.images) {
                val imId = nextObjId++
                beginObj(imId)
                out.write(
                    (
                        "<< /Type /XObject /Subtype /Image /Width ${im.pxW} /Height ${im.pxH} " +
                            "/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${im.jpeg.size} >>\nstream\n"
                        ).toByteArray(StandardCharsets.US_ASCII)
                )
                out.write(im.jpeg)
                out.write("\nendstream".toByteArray(StandardCharsets.US_ASCII))
                endObj()
                xObjRefs.append("/${im.resName} $imId 0 R ")
            }

            val pageId = nextObjId++
            pageObjIds.add(pageId)
            beginObj(pageId)
            val resDict = if (xObjRefs.isNotEmpty()) {
                "<< /Font << /F1 3 0 R >> /XObject << $xObjRefs >> >>"
            } else {
                "<< /Font << /F1 3 0 R >> >>"
            }
            out.write(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 $pageW $pageH] /Resources $resDict /Contents $contentId 0 R >>"
                    .toByteArray(StandardCharsets.US_ASCII)
            )
            endObj()
        }

        // Pages object 2
        beginObj(2)
        val kidsStr = pageObjIds.joinToString(" ") { "$it 0 R" }
        out.write("<< /Type /Pages /Kids [ $kidsStr ] /Count ${pageObjIds.size} >>".toByteArray(StandardCharsets.US_ASCII))
        endObj()

        // Info object
        val infoId = nextObjId++
        beginObj(infoId)
        out.write("<< /Title <${encodePdfUtf16Hex(paperTitle)}> >>".toByteArray(StandardCharsets.US_ASCII))
        endObj()

        // Catalog object 1
        beginObj(1)
        out.write("<< /Type /Catalog /Pages 2 0 R >>".toByteArray(StandardCharsets.US_ASCII))
        endObj()

        val totalObjs = nextObjId
        val xrefOffset = out.size()
        out.write("xref\n0 $totalObjs\n".toByteArray(StandardCharsets.US_ASCII))
        out.write("0000000000 65535 f \n".toByteArray(StandardCharsets.US_ASCII))
        for (id in 1 until totalObjs) {
            val off = offsets[id] ?: 0
            out.write(String.format(Locale.US, "%010d 00000 n \n", off).toByteArray(StandardCharsets.US_ASCII))
        }
        out.write(
            "trailer\n<< /Size $totalObjs /Root 1 0 R /Info $infoId 0 R >>\nstartxref\n$xrefOffset\n%%EOF\n"
                .toByteArray(StandardCharsets.US_ASCII)
        )
        return out.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 2. Screen Moiré Suppression & Dual-Shot Laminated ID Anti-Glare Fusion
    // ------------------------------------------------------------------------

    /**
     * Suppresses rainbow LCD/OLED subpixel chroma Moiré & periodic grid ripple interference
     * while preserving sharp high-contrast character edges.
     */
    fun suppressScreenMoireRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        strength: Float = 0.82f
    ): ByteArray {
        val n = width * height
        if (width < 5 || height < 5 || rgba.size < n * 4) return rgba.copyOf()
        val s = strength.coerceIn(0.1f, 1.0f)

        val yCh = FloatArray(n)
        val cbCh = FloatArray(n)
        val crCh = FloatArray(n)
        for (i in 0 until n) {
            val o = i * 4
            val r = rgba[o].toInt() and 0xFF
            val g = rgba[o + 1].toInt() and 0xFF
            val b = rgba[o + 2].toInt() and 0xFF
            yCh[i] = 0.299f * r + 0.587f * g + 0.114f * b
            cbCh[i] = -0.168736f * r - 0.331264f * g + 0.5f * b
            crCh[i] = 0.5f * r - 0.418688f * g - 0.081312f * b
        }

        // Wide separable 7x7 chroma low-pass filter eliminates rainbow sub-pixel Moiré fringes
        fun boxBlurChroma(src: FloatArray, radius: Int): FloatArray {
            val tmp = FloatArray(n)
            val dst = FloatArray(n)
            for (y in 0 until height) {
                val row = y * width
                for (x in 0 until width) {
                    var sum = 0f
                    var cnt = 0
                    for (dx in -radius..radius) {
                        val nx = (x + dx).coerceIn(0, width - 1)
                        sum += src[row + nx]
                        cnt++
                    }
                    tmp[row + x] = sum / cnt
                }
            }
            for (y in 0 until height) {
                for (x in 0 until width) {
                    var sum = 0f
                    var cnt = 0
                    for (dy in -radius..radius) {
                        val ny = (y + dy).coerceIn(0, height - 1)
                        sum += tmp[ny * width + x]
                        cnt++
                    }
                    dst[y * width + x] = sum / cnt
                }
            }
            return dst
        }

        val smoothCb = boxBlurChroma(cbCh, 3)
        val smoothCr = boxBlurChroma(crCh, 3)

        // Directional notch attenuation on luminance: damps oscillatory 2-3px screen grid ripples
        // while protecting strong monotonic text edges
        val out = ByteArray(n * 4)
        for (y in 0 until height) {
            val row = y * width
            for (x in 0 until width) {
                val idx = row + x
                val cY = yCh[idx]
                val l1 = yCh[row + max(0, x - 1)]
                val r1 = yCh[row + min(width - 1, x + 1)]
                val u1 = yCh[max(0, y - 1) * width + x]
                val d1 = yCh[min(height - 1, y + 1) * width + x]
                val avg4 = (l1 + r1 + u1 + d1) * 0.25f

                // Oscillation detector: center is local extremum vs both horizontal or vertical neighbors
                val hOsc = (cY - l1) * (cY - r1) > 0f && abs(l1 - r1) < 26f
                val vOsc = (cY - u1) * (cY - d1) > 0f && abs(u1 - d1) < 26f
                val rippleAmp = abs(cY - avg4)
                val finalY = if ((hOsc || vOsc) && rippleAmp < 44f) {
                    cY * (1f - 0.78f * s) + avg4 * (0.78f * s)
                } else {
                    cY
                }

                val fCb = cbCh[idx] * (1f - 0.88f * s) + smoothCb[idx] * (0.88f * s)
                val fCr = crCh[idx] * (1f - 0.88f * s) + smoothCr[idx] * (0.88f * s)

                val r = (finalY + 1.402f * fCr).roundToInt().coerceIn(0, 255)
                val g = (finalY - 0.344136f * fCb - 0.714136f * fCr).roundToInt().coerceIn(0, 255)
                val b = (finalY + 1.772f * fCb).roundToInt().coerceIn(0, 255)
                val o = idx * 4
                out[o] = r.toByte()
                out[o + 1] = g.toByte()
                out[o + 2] = b.toByte()
                out[o + 3] = rgba[o + 3]
            }
        }
        return out
    }

    /**
     * Aligns two shots of a plastic-laminated ID card / certificate and replaces specular glare
     * hotspots in Shot A with diffuse non-glare pixels from Shot B (and vice-versa).
     */
    fun mergeAntiGlareDualShotsRgba(
        shotARgba: ByteArray,
        shotBRgba: ByteArray,
        width: Int,
        height: Int,
        autoAlignMaxShiftPx: Int = 8
    ): ByteArray {
        val n = width * height
        if (width < 4 || height < 4 || shotARgba.size < n * 4 || shotBRgba.size < n * 4) {
            return shotARgba.copyOf()
        }

        fun glareWeight(rgba: ByteArray, pxIdx: Int): Float {
            val o = pxIdx * 4
            val r = rgba[o].toInt() and 0xFF
            val g = rgba[o + 1].toInt() and 0xFF
            val b = rgba[o + 2].toInt() and 0xFF
            val maxC = maxOf(r, g, b)
            val minC = minOf(r, g, b)
            val luma = 0.299f * r + 0.587f * g + 0.114f * b
            val sat = (maxC - minC).toFloat()
            // Specular glare is bright (high luma / near 255) and washed out (low chroma saturation)
            val brightFactor = ((luma - 185f) / 62f).coerceIn(0f, 1f)
            val desatFactor = ((58f - sat) / 58f).coerceIn(0.15f, 1f)
            return (brightFactor * desatFactor).coerceIn(0f, 1f)
        }

        // Estimate coarse integer shift (dx, dy) between Shot A and Shot B on non-glare midtone gradients
        var bestDx = 0
        var bestDy = 0
        val maxShift = min(autoAlignMaxShiftPx.coerceIn(0, 16), min(width, height) / 5)
        if (maxShift >= 1) {
            val step = max(1, min(width, height) / 48)
            var bestCost = Double.POSITIVE_INFINITY
            for (dy in -maxShift..maxShift) {
                for (dx in -maxShift..maxShift) {
                    var errSum = 0.0
                    var count = 0
                    var y = maxShift
                    while (y < height - maxShift) {
                        var x = maxShift
                        while (x < width - maxShift) {
                            val idxA = y * width + x
                            val idxB = (y + dy) * width + (x + dx)
                            val gA = glareWeight(shotARgba, idxA)
                            val gB = glareWeight(shotBRgba, idxB)
                            if (gA < 0.35f && gB < 0.35f) {
                                val oA = idxA * 4
                                val oB = idxB * 4
                                val dR = abs((shotARgba[oA].toInt() and 0xFF) - (shotBRgba[oB].toInt() and 0xFF))
                                val dG = abs((shotARgba[oA + 1].toInt() and 0xFF) - (shotBRgba[oB + 1].toInt() and 0xFF))
                                val dB = abs((shotARgba[oA + 2].toInt() and 0xFF) - (shotBRgba[oB + 2].toInt() and 0xFF))
                                errSum += (dR + dG + dB)
                                count++
                            }
                            x += step
                        }
                        y += step
                    }
                    if (count >= 12) {
                        val avgErr = errSum / count + (abs(dx) + abs(dy)) * 0.35
                        if (avgErr < bestCost) {
                            bestCost = avgErr
                            bestDx = dx
                            bestDy = dy
                        }
                    }
                }
            }
        }

        val out = ByteArray(n * 4)
        for (y in 0 until height) {
            val by = (y + bestDy).coerceIn(0, height - 1)
            for (x in 0 until width) {
                val bx = (x + bestDx).coerceIn(0, width - 1)
                val idxA = y * width + x
                val idxB = by * width + bx
                val oA = idxA * 4
                val oB = idxB * 4

                val gA = glareWeight(shotARgba, idxA)
                val gB = glareWeight(shotBRgba, idxB)

                val rA = shotARgba[oA].toInt() and 0xFF
                val gChA = shotARgba[oA + 1].toInt() and 0xFF
                val bA = shotARgba[oA + 2].toInt() and 0xFF

                val rB = shotBRgba[oB].toInt() and 0xFF
                val gChB = shotBRgba[oB + 1].toInt() and 0xFF
                val bB = shotBRgba[oB + 2].toInt() and 0xFF

                // Weight strongly toward whichever shot has lower specular glare & darker diffuse ink
                val weightB = when {
                    gA > gB + 0.15f -> ((gA - gB) * 1.45f).coerceIn(0.55f, 1f)
                    gB > gA + 0.15f -> (1f - ((gB - gA) * 1.45f).coerceIn(0.55f, 1f))
                    else -> {
                        val lumaA = rA + gChA + bA
                        val lumaB = rB + gChB + bB
                        if (lumaA > 640 && lumaB < lumaA - 45) 0.85f
                        else if (lumaB > 640 && lumaA < lumaB - 45) 0.15f
                        else 0.5f
                    }
                }
                val weightA = 1f - weightB
                out[oA] = (rA * weightA + rB * weightB).roundToInt().coerceIn(0, 255).toByte()
                out[oA + 1] = (gChA * weightA + gChB * weightB).roundToInt().coerceIn(0, 255).toByte()
                out[oA + 2] = (bA * weightA + bB * weightB).roundToInt().coerceIn(0, 255).toByte()
                out[oA + 3] = 255.toByte()
            }
        }
        return out
    }

    // ------------------------------------------------------------------------
    // 3. Multi-Page PDF Full-Document Translation Block Planner
    // ------------------------------------------------------------------------

    fun groupOcrBoxesIntoTranslationParagraphs(
        lines: List<OcrLineBox>,
        pageWidth: Float,
        pageHeight: Float
    ): List<TranslatedPdfPageBlock> {
        val pw = max(1f, pageWidth)
        val ph = max(1f, pageHeight)
        val sorted = lines.filter { it.text.isNotBlank() }
            .sortedWith(compareBy<OcrLineBox> { it.top }.thenBy { it.left })
        if (sorted.isEmpty()) return emptyList()

        val blocks = ArrayList<TranslatedPdfPageBlock>()
        var curLines = mutableListOf(sorted.first())

        fun flushCluster() {
            if (curLines.isEmpty()) return
            val text = DocScannerAlgorithms.reconstructParagraphs(curLines).trim()
            if (text.isNotEmpty()) {
                val l = (curLines.minOf { it.left } / pw).coerceIn(0f, 0.96f)
                val t = (curLines.minOf { it.top } / ph).coerceIn(0f, 0.96f)
                val r = (curLines.maxOf { it.right } / pw).coerceIn(l + 0.04f, 1f)
                val b = (curLines.maxOf { it.bottom } / ph).coerceIn(t + 0.02f, 1f)
                val avgLineHPt = ((curLines.map { it.bottom - it.top }.average().toFloat() / ph) * 842f * 0.72f)
                    .coerceIn(8.5f, 20f)
                blocks.add(
                    TranslatedPdfPageBlock(
                        leftNorm = l,
                        topNorm = t,
                        rightNorm = r,
                        bottomNorm = b,
                        sourceText = text,
                        translatedText = "",
                        fontSizePt = avgLineHPt
                    )
                )
            }
            curLines = mutableListOf()
        }

        for (i in 1 until sorted.size) {
            val prev = curLines.last()
            val cur = sorted[i]
            val prevH = max(8f, prev.bottom - prev.top)
            val vGap = cur.top - prev.bottom
            if (vGap <= prevH * 1.15f && abs(cur.left - curLines.first().left) <= pw * 0.22f) {
                curLines.add(cur)
            } else {
                flushCluster()
                curLines.add(cur)
            }
        }
        flushCluster()
        return blocks
    }

    // ------------------------------------------------------------------------
    // 4. Multi-Page Contract Straddle Seal (骑缝章) & PDF AcroForm Engine
    // ------------------------------------------------------------------------

    /**
     * Vertically slices a red vector official seal across `N` contract pages flush to the right margin (`rightNorm = 1.0f`).
     */
    fun generateStraddleSealSlicesRgba(
        sealConfig: OfficialSealConfig,
        pageCount: Int,
        sealDiameterPx: Int = 240,
        centerYNorm: Float = 0.50f,
        sealHeightNormOnPage: Float = 0.16f,
        pageWidthToHeightAspect: Float = 595f / 842f
    ): List<StraddleSealSlice> {
        val nPages = pageCount.coerceIn(1, 200)
        val fullW = sealDiameterPx.coerceIn(64, 960)
        val fullH = if (sealConfig.shape == OfficialSealShape.OVAL) {
            (fullW * 0.72f).roundToInt().coerceAtLeast(48)
        } else {
            fullW
        }
        val fullSealRgba = PdfVisualEditorEngine.rasterizeOfficialSealRgba(sealConfig, fullW, fullH)

        val hNorm = sealHeightNormOnPage.coerceIn(0.06f, 0.45f)
        val cy = centerYNorm.coerceIn(hNorm * 0.55f, 1f - hNorm * 0.55f)
        val topNorm = (cy - hNorm * 0.5f).coerceIn(0f, 0.95f)
        val botNorm = (cy + hNorm * 0.5f).coerceIn(topNorm + 0.04f, 1f)
        val fullSealWidthNormOnPage = (hNorm / max(0.2f, pageWidthToHeightAspect)) * (fullW.toFloat() / fullH.toFloat())

        val slices = ArrayList<StraddleSealSlice>(nPages)
        for (pageIdx in 0 until nPages) {
            val x0 = (pageIdx * fullW) / nPages
            val x1 = max(x0 + 1, ((pageIdx + 1) * fullW) / nPages).coerceAtMost(fullW)
            val sw = (x1 - x0).coerceAtLeast(1)
            val sliceBuf = ByteArray(sw * fullH * 4)
            for (y in 0 until fullH) {
                System.arraycopy(fullSealRgba, (y * fullW + x0) * 4, sliceBuf, y * sw * 4, sw * 4)
            }
            val stripFraction = sw.toFloat() / fullW.toFloat()
            val stripWidthNorm = (fullSealWidthNormOnPage * stripFraction).coerceIn(0.008f, 0.35f)
            slices.add(
                StraddleSealSlice(
                    pageIndex = pageIdx,
                    totalPages = nPages,
                    sliceRgba = sliceBuf,
                    sliceWidth = sw,
                    sliceHeight = fullH,
                    targetLeftNorm = (1f - stripWidthNorm).coerceIn(0f, 0.992f),
                    targetTopNorm = topNorm,
                    targetRightNorm = 1.0f,
                    targetBottomNorm = botNorm
                )
            )
        }
        return slices
    }

    fun stampStraddleSealOnPagesRgba(
        pages: List<RgbaImageBuffer>,
        sealConfig: OfficialSealConfig,
        centerYNorm: Float = 0.50f
    ): List<RgbaImageBuffer> {
        if (pages.isEmpty()) return emptyList()
        val first = pages.first()
        val aspect = first.width.toFloat() / max(1, first.height).toFloat()
        val targetSealHNorm = 0.24f
        val targetSealDiameter = max(72, (first.height * targetSealHNorm).roundToInt())
        val slices = generateStraddleSealSlicesRgba(
            sealConfig = sealConfig,
            pageCount = pages.size,
            sealDiameterPx = targetSealDiameter,
            centerYNorm = centerYNorm,
            sealHeightNormOnPage = targetSealHNorm,
            pageWidthToHeightAspect = aspect
        )
        return pages.mapIndexed { idx, pg ->
            val slice = slices[idx]
            val dstW = ((slice.targetRightNorm - slice.targetLeftNorm) * pg.width).roundToInt().coerceIn(4, pg.width)
            val dstH = ((slice.targetBottomNorm - slice.targetTopNorm) * pg.height).roundToInt().coerceIn(12, pg.height)
            val dstX0 = (pg.width - dstW).coerceAtLeast(0)
            val dstY0 = (slice.targetTopNorm * pg.height).roundToInt().coerceIn(0, max(0, pg.height - dstH))

            // Premultiplied-alpha area-max resampling preserves crisp saturated red ink strokes on narrow 1/N strips
            val scaledSlice = ByteArray(dstW * dstH * 4)
            for (dy in 0 until dstH) {
                val sy0 = (dy * slice.sliceHeight) / dstH
                val sy1 = max(sy0 + 1, ((dy + 1) * slice.sliceHeight) / dstH).coerceAtMost(slice.sliceHeight)
                for (dx in 0 until dstW) {
                    val sx0 = (dx * slice.sliceWidth) / dstW
                    val sx1 = max(sx0 + 1, ((dx + 1) * slice.sliceWidth) / dstW).coerceAtMost(slice.sliceWidth)
                    var bestA = 0
                    var bestR = 0
                    var bestG = 0
                    var bestB = 0
                    for (sy in sy0 until sy1) {
                        for (sx in sx0 until sx1) {
                            val so = (sy * slice.sliceWidth + sx) * 4
                            val sa = slice.sliceRgba[so + 3].toInt() and 0xFF
                            if (sa > bestA) {
                                bestA = sa
                                bestR = slice.sliceRgba[so].toInt() and 0xFF
                                bestG = slice.sliceRgba[so + 1].toInt() and 0xFF
                                bestB = slice.sliceRgba[so + 2].toInt() and 0xFF
                            }
                        }
                    }
                    val doff = (dy * dstW + dx) * 4
                    scaledSlice[doff] = bestR.toByte()
                    scaledSlice[doff + 1] = bestG.toByte()
                    scaledSlice[doff + 2] = bestB.toByte()
                    scaledSlice[doff + 3] = bestA.toByte()
                }
            }
            val copy = pg.rgba.copyOf()
            for (sy in 0 until dstH) {
                val py = dstY0 + sy
                if (py !in 0 until pg.height) continue
                for (sx in 0 until dstW) {
                    val px = dstX0 + sx
                    if (px !in 0 until pg.width) continue
                    val sOff = (sy * dstW + sx) * 4
                    val alpha = (scaledSlice[sOff + 3].toInt() and 0xFF) / 255f
                    if (alpha <= 0.01f) continue
                    val dOff = (py * pg.width + px) * 4
                    val inv = 1f - alpha
                    copy[dOff] = ((scaledSlice[sOff].toInt() and 0xFF) * alpha + (copy[dOff].toInt() and 0xFF) * inv).roundToInt().coerceIn(0, 255).toByte()
                    copy[dOff + 1] = ((scaledSlice[sOff + 1].toInt() and 0xFF) * alpha + (copy[dOff + 1].toInt() and 0xFF) * inv).roundToInt().coerceIn(0, 255).toByte()
                    copy[dOff + 2] = ((scaledSlice[sOff + 2].toInt() and 0xFF) * alpha + (copy[dOff + 2].toInt() and 0xFF) * inv).roundToInt().coerceIn(0, 255).toByte()
                }
            }
            RgbaImageBuffer(copy, pg.width, pg.height)
        }
    }

    // --- PDF Object & AcroForm Inspector / Filler ---

    private val PDF_OBJ_RE = Regex("""(?s)(\d+)\s+(\d+)\s+obj\b(.*?)\bendobj\b""")

    private fun decodePdfStringToken(token: String): String {
        val t = token.trim()
        if (t.startsWith("<") && t.endsWith(">") && !t.startsWith("<<")) {
            val hex = t.substring(1, t.length - 1).filter { !it.isWhitespace() }
            val padded = if (hex.length % 2 == 1) "${hex}0" else hex
            val bytes = ByteArray(padded.length / 2)
            for (i in bytes.indices) {
                bytes[i] = (padded.substring(i * 2, i * 2 + 2).toIntOrNull(16) ?: 0).toByte()
            }
            return if (bytes.size >= 2 && (bytes[0].toInt() and 0xFF) == 0xFE && (bytes[1].toInt() and 0xFF) == 0xFF) {
                String(bytes, 2, bytes.size - 2, StandardCharsets.UTF_16BE)
            } else {
                String(bytes, StandardCharsets.UTF_8)
            }
        }
        if (t.startsWith("(") && t.endsWith(")")) {
            val inner = t.substring(1, t.length - 1)
            val bos = ByteArrayOutputStream(inner.length)
            var i = 0
            while (i < inner.length) {
                val c = inner[i]
                if (c == '\\' && i + 1 < inner.length) {
                    val nxt = inner[i + 1]
                    if (nxt in '0'..'7') {
                        var oct = ""
                        var j = i + 1
                        while (j < inner.length && j < i + 4 && inner[j] in '0'..'7') {
                            oct += inner[j]
                            j++
                        }
                        bos.write(oct.toInt(8) and 0xFF)
                        i = j
                        continue
                    }
                    when (nxt) {
                        'n' -> bos.write('\n'.code)
                        'r' -> bos.write('\r'.code)
                        't' -> bos.write('\t'.code)
                        'b' -> bos.write('\b'.code)
                        'f' -> bos.write(12)
                        else -> bos.write(nxt.code and 0xFF)
                    }
                    i += 2
                } else {
                    bos.write(c.code and 0xFF)
                    i++
                }
            }
            val raw = bos.toByteArray()
            return if (raw.size >= 2 && (raw[0].toInt() and 0xFF) == 0xFE && (raw[1].toInt() and 0xFF) == 0xFF) {
                String(raw, 2, raw.size - 2, StandardCharsets.UTF_16BE)
            } else {
                String(raw, StandardCharsets.UTF_8)
            }
        }
        return t.removePrefix("/")
    }

    private fun extractPdfKeyStringValue(dictBody: String, key: String): String? {
        val m = Regex("""/$key\s*(\((?:\\.|[^\\()])*\)|<[0-9A-Fa-f\s]*>|/[A-Za-z0-9_.-]+)""").find(dictBody)
            ?: return null
        return decodePdfStringToken(m.groupValues[1])
    }

    private fun extractPdfStringLiteralOnly(dictBody: String, key: String): String? {
        val m = Regex("""/$key\s*(\((?:\\.|[^\\()])*\)|<[0-9A-Fa-f\s]+>)""").find(dictBody)
            ?: return null
        return decodePdfStringToken(m.groupValues[1])
    }

    private fun extractPdfRect(dictBody: String): FloatArray? {
        val m = Regex("""/Rect\s*\[\s*([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s*]""").find(dictBody)
            ?: return null
        val nums = FloatArray(4)
        for (i in 0..3) {
            nums[i] = m.groupValues[i + 1].toFloatOrNull() ?: return null
        }
        return nums
    }

    fun inspectPdfAcroFormFields(pdfBytes: ByteArray): List<PdfAcroFormField> {
        if (pdfBytes.size < 16) return emptyList()
        val rawLatin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val objMap = LinkedHashMap<Int, String>()
        for (m in PDF_OBJ_RE.findAll(rawLatin)) {
            val id = m.groupValues[1].toIntOrNull() ?: continue
            objMap[id] = m.groupValues[3]
        }
        if (objMap.isEmpty()) return emptyList()

        // Discover ordered Page objects and their MediaBox dimensions
        val pageOrder = ArrayList<Int>()
        val pageDims = HashMap<Int, Pair<Float, Float>>()
        for ((id, body) in objMap) {
            if (Regex("""/Type\s*/Page\b""").containsMatchIn(body) && !Regex("""/Type\s*/Pages\b""").containsMatchIn(body)) {
                pageOrder.add(id)
                val mb = Regex("""/MediaBox\s*\[\s*([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s*]""").find(body)
                if (mb != null) {
                    val x0 = mb.groupValues[1].toFloatOrNull() ?: 0f
                    val y0 = mb.groupValues[2].toFloatOrNull() ?: 0f
                    val x1 = mb.groupValues[3].toFloatOrNull() ?: 595f
                    val y1 = mb.groupValues[4].toFloatOrNull() ?: 842f
                    pageDims[id] = abs(x1 - x0).coerceAtLeast(72f) to abs(y1 - y0).coerceAtLeast(72f)
                } else {
                    pageDims[id] = 595f to 842f
                }
            }
        }

        // Map widget annotation object ID -> page index via Page /Annots references
        val annotToPageIdx = HashMap<Int, Int>()
        pageOrder.forEachIndexed { pIdx, pObjId ->
            val pBody = objMap[pObjId].orEmpty()
            val annArr = Regex("""/Annots\s*\[([^\]]*)]""").find(pBody)?.groupValues?.get(1).orEmpty()
            for (refM in Regex("""(\d+)\s+\d+\s+R""").findAll(annArr)) {
                val aId = refM.groupValues[1].toIntOrNull() ?: continue
                annotToPageIdx[aId] = pIdx
            }
        }

        val results = ArrayList<PdfAcroFormField>()
        val visited = HashSet<Int>()

        fun walkFieldObject(objId: Int, parentName: String, inheritedFt: String) {
            if (!visited.add(objId)) return
            val body = objMap[objId] ?: return
            val localT = extractPdfKeyStringValue(body, "T").orEmpty().trim()
            val fullName = when {
                parentName.isNotEmpty() && localT.isNotEmpty() -> "$parentName.$localT"
                localT.isNotEmpty() -> localT
                else -> parentName
            }
            val ft = Regex("""/FT\s*/([A-Za-z]+)""").find(body)?.groupValues?.get(1) ?: inheritedFt

            val kidsBlock = Regex("""/Kids\s*\[([^\]]*)]""").find(body)?.groupValues?.get(1)
            val rect = extractPdfRect(body)
            if (kidsBlock != null && rect == null) {
                for (km in Regex("""(\d+)\s+\d+\s+R""").findAll(kidsBlock)) {
                    val kidId = km.groupValues[1].toIntOrNull() ?: continue
                    walkFieldObject(kidId, fullName, ft)
                }
                return
            }

            if (fullName.isEmpty() && rect == null) return
            val kind = when (ft) {
                "Btn" -> PdfFormFieldKind.CHECKBOX
                "Ch" -> PdfFormFieldKind.CHOICE
                else -> PdfFormFieldKind.TEXT
            }
            val rawVal = extractPdfKeyStringValue(body, "V").orEmpty()
            val cleanVal = if (kind == PdfFormFieldKind.CHECKBOX) {
                if (rawVal.equals("Off", ignoreCase = true) || rawVal.isBlank()) "false" else "true"
            } else {
                rawVal
            }
            val pRef = Regex("""/P\s+(\d+)\s+\d+\s+R""").find(body)?.groupValues?.get(1)?.toIntOrNull()
            val pageIdx = when {
                pRef != null && pageOrder.indexOf(pRef) >= 0 -> pageOrder.indexOf(pRef)
                annotToPageIdx.containsKey(objId) -> annotToPageIdx[objId] ?: 0
                else -> 0
            }
            val dims = pageOrder.getOrNull(pageIdx)?.let { pageDims[it] } ?: (595f to 842f)
            results.add(
                PdfAcroFormField(
                    objectNum = objId,
                    name = fullName.ifEmpty { "field_$objId" },
                    kind = kind,
                    value = cleanVal,
                    pageIndex = pageIdx,
                    rectPt = rect ?: floatArrayOf(72f, 700f, 260f, 722f),
                    pageWidthPt = dims.first,
                    pageHeightPt = dims.second
                )
            )
        }

        // Start from /AcroForm /Fields if present
        var foundAcroRoot = false
        for ((_, body) in objMap) {
            val acroRef = Regex("""/AcroForm\s+(\d+)\s+\d+\s+R""").find(body)?.groupValues?.get(1)?.toIntOrNull()
            val acroDict = if (acroRef != null) objMap[acroRef] else if (body.contains("/Fields")) body else null
            if (acroDict != null) {
                val fieldsBlock = Regex("""/Fields\s*\[([^\]]*)]""").find(acroDict)?.groupValues?.get(1)
                if (fieldsBlock != null) {
                    foundAcroRoot = true
                    for (fm in Regex("""(\d+)\s+\d+\s+R""").findAll(fieldsBlock)) {
                        val fId = fm.groupValues[1].toIntOrNull() ?: continue
                        walkFieldObject(fId, "", "")
                    }
                }
            }
        }

        // Fallback: scan widget objects directly if /AcroForm was inline or non-standard
        if (!foundAcroRoot || results.isEmpty()) {
            for ((id, body) in objMap) {
                if (body.contains("/Subtype") && body.contains("/Widget") || body.contains("/FT")) {
                    walkFieldObject(id, "", "")
                }
            }
        }
        return results
    }

    /**
     * Pure-JVM AcroForm value updater + SHA-256 tamper-evident digest sealer.
     * Appends a clean PDF incremental update revision updating `/V` on filled fields so existing
     * signatures/streams stay intact and returns `(updatedPdfBytes, sha256HexDigest)`.
     */
    fun fillPdfAcroFormFieldsPureJvm(
        pdfBytes: ByteArray,
        fieldValues: Map<String, String>
    ): Pair<ByteArray, String> {
        val fields = inspectPdfAcroFormFields(pdfBytes)
        if (fields.isEmpty() || fieldValues.isEmpty()) {
            val sha = sha256Hex(pdfBytes)
            return pdfBytes.copyOf() to sha
        }
        val rawLatin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val objMap = LinkedHashMap<Int, String>()
        for (m in PDF_OBJ_RE.findAll(rawLatin)) {
            val id = m.groupValues[1].toIntOrNull() ?: continue
            objMap[id] = m.groupValues[3]
        }

        val rootRef = Regex("""/Root\s+(\d+)\s+\d+\s+R""").findAll(rawLatin).lastOrNull()
            ?.groupValues?.get(1)?.toIntOrNull() ?: 1
        val prevXref = Regex("""startxref\s+(\d+)""").findAll(rawLatin).lastOrNull()
            ?.groupValues?.get(1)?.toIntOrNull()

        val bos = ByteArrayOutputStream(pdfBytes.size + 2048)
        bos.write(pdfBytes)
        if (pdfBytes.last() != '\n'.code.toByte()) bos.write('\n'.code)

        val updatedOffsets = LinkedHashMap<Int, Int>()
        for (field in fields) {
            val newVal = fieldValues[field.name] ?: continue
            val origBody = objMap[field.objectNum] ?: continue
            val encodedV = if (field.kind == PdfFormFieldKind.CHECKBOX) {
                val truthy = newVal.equals("true", ignoreCase = true) ||
                    newVal.equals("yes", ignoreCase = true) ||
                    newVal == "1" ||
                    newVal == "✓"
                if (truthy) "/Yes" else "/Off"
            } else {
                val hasNonAscii = newVal.any { it.code > 126 }
                if (hasNonAscii) "<${encodePdfUtf16Hex(newVal)}>" else "(${escapePdfLiteralAscii(newVal)})"
            }

            val strippedV = Regex("""/V\s*(\((?:\\.|[^\\()])*\)|<[0-9A-Fa-f\s]*>|/[A-Za-z0-9_.-]+)""")
                .replace(origBody, "")
            val updatedBody = strippedV.replaceFirst("<<", "<< /V $encodedV ")
            updatedOffsets[field.objectNum] = bos.size()
            bos.write("${field.objectNum} 0 obj\n$updatedBody\nendobj\n".toByteArray(StandardCharsets.ISO_8859_1))
        }

        if (updatedOffsets.isNotEmpty()) {
            val maxId = max((objMap.keys.maxOrNull() ?: 1), (updatedOffsets.keys.maxOrNull() ?: 1)) + 1
            val xrefPos = bos.size()
            bos.write("xref\n".toByteArray(StandardCharsets.US_ASCII))
            for ((objId, off) in updatedOffsets) {
                bos.write("$objId 1\n".toByteArray(StandardCharsets.US_ASCII))
                bos.write(String.format(Locale.US, "%010d 00000 n \n", off).toByteArray(StandardCharsets.US_ASCII))
            }
            val prevClause = if (prevXref != null) " /Prev $prevXref" else ""
            bos.write(
                "trailer\n<< /Size $maxId /Root $rootRef 0 R$prevClause >>\nstartxref\n$xrefPos\n%%EOF\n"
                    .toByteArray(StandardCharsets.US_ASCII)
            )
        }

        val finalBytes = bos.toByteArray()
        return finalBytes to sha256Hex(finalBytes)
    }

    fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        val sb = StringBuilder(64)
        for (b in digest) sb.append(String.format(Locale.US, "%02x", b.toInt() and 0xFF))
        return sb.toString()
    }

    // ------------------------------------------------------------------------
    // 5. Hands-Free Page-Turn Stillness Auto-Shutter + TTS Sentence Splitter
    // ------------------------------------------------------------------------

    class PageTurnAutoShutterMachine(
        val motionSpikeThreshold: Float = 15.0f,
        val stillnessThreshold: Float = 4.8f,
        val minSharpnessScore: Float = 12.0f,
        val requiredStillnessMs: Long = 600L,
        val postCaptureCooldownMs: Long = 900L
    ) {
        private var prevGridLuma: IntArray? = null
        private var waitingForPageTurn: Boolean = false
        private var sawTurnMotionSpike: Boolean = false
        private var stillnessStartMs: Long = -1L
        private var lastCaptureMs: Long = -100_000L

        fun reset(requirePageTurnFirst: Boolean = false) {
            prevGridLuma = null
            waitingForPageTurn = requirePageTurnFirst
            sawTurnMotionSpike = false
            stillnessStartMs = -1L
        }

        fun markManualOrAutoCaptured(nowMs: Long) {
            lastCaptureMs = nowMs
            waitingForPageTurn = true
            sawTurnMotionSpike = false
            stillnessStartMs = -1L
        }

        fun evaluate(
            rgba: ByteArray,
            width: Int,
            height: Int,
            nowMs: Long
        ): PageTurnEvaluation {
            val gw = 48
            val gh = 48
            if (width < 8 || height < 8 || rgba.size < width * height * 4) {
                return PageTurnEvaluation(PageTurnPhase.READY_FIRST_PAGE, 0f, 0f, 0L, false)
            }

            // Downsample central 80% document zone to 48x48 luminance grid
            val curGrid = IntArray(gw * gh)
            val xOff = width / 10
            val yOff = height / 10
            val spanW = max(4, width - xOff * 2)
            val spanH = max(4, height - yOff * 2)
            for (gy in 0 until gh) {
                val sy = (yOff + (gy * spanH) / gh).coerceIn(0, height - 1)
                for (gx in 0 until gw) {
                    val sx = (xOff + (gx * spanW) / gw).coerceIn(0, width - 1)
                    val o = (sy * width + sx) * 4
                    val r = rgba[o].toInt() and 0xFF
                    val g = rgba[o + 1].toInt() and 0xFF
                    val b = rgba[o + 2].toInt() and 0xFF
                    curGrid[gy * gw + gx] = (r * 77 + g * 150 + b * 29) ushr 8
                }
            }

            // Compute 4-neighbor Laplacian focus sharpness score
            var lapSum = 0L
            var lapCnt = 0
            for (gy in 1 until gh - 1) {
                val row = gy * gw
                for (gx in 1 until gw - 1) {
                    val c = curGrid[row + gx]
                    val lap = abs(4 * c - curGrid[row + gx - 1] - curGrid[row + gx + 1] - curGrid[row - gw + gx] - curGrid[row + gw + gx])
                    lapSum += lap
                    lapCnt++
                }
            }
            val sharpness = if (lapCnt > 0) lapSum.toFloat() / lapCnt.toFloat() else 0f

            val prev = prevGridLuma
            prevGridLuma = curGrid
            if (prev == null) {
                stillnessStartMs = nowMs
                val initPhase = if (waitingForPageTurn) PageTurnPhase.COOLDOWN_WAIT_TURN else PageTurnPhase.READY_FIRST_PAGE
                return PageTurnEvaluation(initPhase, 0f, sharpness, 0L, false)
            }

            var diffSum = 0L
            for (i in curGrid.indices) {
                diffSum += abs(curGrid[i] - prev[i])
            }
            val mad = diffSum.toFloat() / curGrid.size.toFloat()

            if (nowMs - lastCaptureMs < postCaptureCooldownMs) {
                if (mad >= motionSpikeThreshold) {
                    sawTurnMotionSpike = true
                }
                return PageTurnEvaluation(PageTurnPhase.COOLDOWN_WAIT_TURN, mad, sharpness, 0L, false)
            }

            if (waitingForPageTurn && !sawTurnMotionSpike) {
                return if (mad >= motionSpikeThreshold) {
                    sawTurnMotionSpike = true
                    stillnessStartMs = -1L
                    PageTurnEvaluation(PageTurnPhase.TURNING_PAGE, mad, sharpness, 0L, false)
                } else {
                    PageTurnEvaluation(PageTurnPhase.COOLDOWN_WAIT_TURN, mad, sharpness, 0L, false)
                }
            }

            // Either capturing initial page, or sawTurnMotionSpike == true
            if (mad > stillnessThreshold) {
                stillnessStartMs = -1L
                val ph = if (mad >= motionSpikeThreshold) PageTurnPhase.TURNING_PAGE else PageTurnPhase.SETTLING_STILLNESS
                return PageTurnEvaluation(ph, mad, sharpness, 0L, false)
            }

            if (stillnessStartMs < 0L) {
                stillnessStartMs = nowMs
            }
            val elapsed = (nowMs - stillnessStartMs).coerceAtLeast(0L)
            if (elapsed >= requiredStillnessMs && sharpness >= minSharpnessScore) {
                lastCaptureMs = nowMs
                waitingForPageTurn = true
                sawTurnMotionSpike = false
                stillnessStartMs = -1L
                return PageTurnEvaluation(PageTurnPhase.TRIGGER_SHUTTER, mad, sharpness, elapsed, true)
            }

            return PageTurnEvaluation(PageTurnPhase.SETTLING_STILLNESS, mad, sharpness, elapsed, false)
        }
    }

    fun splitTextIntoProofreadSentences(text: String): List<ProofreadSentenceSpan> {
        if (text.isBlank()) return emptyList()
        val delimiters = setOf('。', '！', '？', '；', '!', '?', ';', '\n')
        val out = ArrayList<ProofreadSentenceSpan>()
        var segStart = -1
        for (i in text.indices) {
            val c = text[i]
            if (segStart < 0 && !c.isWhitespace()) {
                segStart = i
            }
            if (segStart >= 0 && c in delimiters) {
                val endExcl = if (c == '\n') i else i + 1
                val sub = text.substring(segStart, endExcl).trim()
                if (sub.isNotEmpty()) {
                    out.add(ProofreadSentenceSpan(out.size, sub, segStart, endExcl))
                }
                segStart = -1
            }
        }
        if (segStart >= 0 && segStart < text.length) {
            val sub = text.substring(segStart).trim()
            if (sub.isNotEmpty()) {
                out.add(ProofreadSentenceSpan(out.size, sub, segStart, text.length))
            }
        }
        return out
    }

    // ------------------------------------------------------------------------
    // 6. Native Electronic PDF Styled Text / Color / Hyperlink / Vector-Table
    // ------------------------------------------------------------------------

    private fun inflateFlateStream(compressed: ByteArray): ByteArray? {
        for (nowrap in booleanArrayOf(false, true)) {
            val res = runCatching {
                InflaterInputStream(ByteArrayInputStream(compressed), Inflater(nowrap)).use { it.readBytes() }
            }.getOrNull()
            if (res != null && res.isNotEmpty()) return res
        }
        return null
    }

    private fun extractPdfStreamPayload(objBody: String): ByteArray? {
        val sIdx = objBody.indexOf("stream")
        if (sIdx < 0) return null
        var dataStart = sIdx + 6
        if (dataStart < objBody.length && objBody[dataStart] == '\r') dataStart++
        if (dataStart < objBody.length && objBody[dataStart] == '\n') dataStart++
        val eIdx = objBody.lastIndexOf("endstream")
        if (eIdx <= dataStart) return null
        var dataEnd = eIdx
        while (dataEnd > dataStart && (objBody[dataEnd - 1] == '\n' || objBody[dataEnd - 1] == '\r')) {
            dataEnd--
        }
        val rawBytes = objBody.substring(dataStart, dataEnd).toByteArray(StandardCharsets.ISO_8859_1)
        val dictPart = objBody.substring(0, sIdx)
        return if (dictPart.contains("/FlateDecode")) {
            inflateFlateStream(rawBytes)
        } else {
            rawBytes
        }
    }

    private fun parseToUnicodeCMap(cmapText: String): Map<Int, String> {
        val map = HashMap<Int, String>()
        for (block in Regex("""(?s)beginbfchar(.*?)endbfchar""").findAll(cmapText)) {
            for (pair in Regex("""<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>""").findAll(block.groupValues[1])) {
                val code = pair.groupValues[1].toIntOrNull(16) ?: continue
                val dstHex = pair.groupValues[2]
                val sb = StringBuilder()
                var k = 0
                while (k + 4 <= dstHex.length) {
                    val cp = dstHex.substring(k, k + 4).toIntOrNull(16) ?: 0
                    if (cp > 0) sb.append(cp.toChar())
                    k += 4
                }
                if (sb.isEmpty() && dstHex.length == 2) {
                    val cp = dstHex.toIntOrNull(16) ?: 0
                    if (cp > 0) sb.append(cp.toChar())
                }
                if (sb.isNotEmpty()) map[code] = sb.toString()
            }
        }
        for (block in Regex("""(?s)beginbfrange(.*?)endbfrange""").findAll(cmapText)) {
            for (rng in Regex("""<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>""").findAll(block.groupValues[1])) {
                val start = rng.groupValues[1].toIntOrNull(16) ?: continue
                val end = rng.groupValues[2].toIntOrNull(16) ?: continue
                val targetStart = rng.groupValues[3].toIntOrNull(16) ?: continue
                if (end >= start && end - start <= 1024) {
                    for (offset in 0..(end - start)) {
                        map[start + offset] = (targetStart + offset).toChar().toString()
                    }
                }
            }
        }
        return map
    }

    private fun rgbFloatsToHex(r: Float, g: Float, b: Float): String {
        val ri = (r.coerceIn(0f, 1f) * 255f).roundToInt()
        val gi = (g.coerceIn(0f, 1f) * 255f).roundToInt()
        val bi = (b.coerceIn(0f, 1f) * 255f).roundToInt()
        return String.format(Locale.US, "#%02X%02X%02X", ri, gi, bi)
    }

    /**
     * Tokenizes PDF content streams (`BT..ET`, `Tf`, `Tm`/`Td`/`TD`, `rg`/`k`/`g`, `Tj`/`TJ`,
     * vector table ruling rectangles/lines `re`/`m`/`l`/`S`, and `/Annots` `/URI` hyperlinks).
     */
    fun extractNativeElectronicPdf(pdfBytes: ByteArray): NativePdfDocumentExtract {
        if (pdfBytes.size < 16) return NativePdfDocumentExtract(emptyList(), false)
        val rawLatin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val objMap = LinkedHashMap<Int, String>()
        for (m in PDF_OBJ_RE.findAll(rawLatin)) {
            val id = m.groupValues[1].toIntOrNull() ?: continue
            objMap[id] = m.groupValues[3]
        }
        if (objMap.isEmpty()) return NativePdfDocumentExtract(emptyList(), false)

        val pageIds = ArrayList<Int>()
        for ((id, body) in objMap) {
            if (Regex("""/Type\s*/Page\b""").containsMatchIn(body) && !Regex("""/Type\s*/Pages\b""").containsMatchIn(body)) {
                pageIds.add(id)
            }
        }

        val extractedPages = ArrayList<NativePdfExtractedPage>(pageIds.size)
        var totalChars = 0

        for ((pageIdx, pageObjId) in pageIds.withIndex()) {
            val pageBody = objMap[pageObjId] ?: continue
            var pageW = 595f
            var pageH = 842f
            Regex("""/MediaBox\s*\[\s*([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s+([-+0-9.]+)\s*]""").find(pageBody)?.let { mb ->
                val x0 = mb.groupValues[1].toFloatOrNull() ?: 0f
                val y0 = mb.groupValues[2].toFloatOrNull() ?: 0f
                val x1 = mb.groupValues[3].toFloatOrNull() ?: 595f
                val y1 = mb.groupValues[4].toFloatOrNull() ?: 842f
                pageW = abs(x1 - x0).coerceAtLeast(72f)
                pageH = abs(y1 - y0).coerceAtLeast(72f)
            }

            // Parse /Font resources on page (or referenced Resources object) for Bold flag & /ToUnicode CMap
            val resRef = Regex("""/Resources\s+(\d+)\s+\d+\s+R""").find(pageBody)?.groupValues?.get(1)?.toIntOrNull()
            val resDict = if (resRef != null) objMap[resRef].orEmpty() else pageBody
            val fontBoldMap = HashMap<String, Boolean>()
            val fontCMap = HashMap<String, Map<Int, String>>()
            for (fm in Regex("""/(F[A-Za-z0-9_.-]*|[A-Za-z0-9_.-]+)\s+(\d+)\s+\d+\s+R""").findAll(resDict)) {
                val fName = fm.groupValues[1]
                val fObjId = fm.groupValues[2].toIntOrNull() ?: continue
                val fBody = objMap[fObjId] ?: continue
                if (!fBody.contains("/Font")) continue
                if (Regex("""Bold|Heavy|Black|SimHei""", RegexOption.IGNORE_CASE).containsMatchIn(fBody)) {
                    fontBoldMap[fName] = true
                }
                val tuId = Regex("""/ToUnicode\s+(\d+)\s+\d+\s+R""").find(fBody)?.groupValues?.get(1)?.toIntOrNull()
                if (tuId != null) {
                    val cmapBytes = objMap[tuId]?.let { extractPdfStreamPayload(it) }
                    if (cmapBytes != null) {
                        val cmap = parseToUnicodeCMap(String(cmapBytes, StandardCharsets.ISO_8859_1))
                        if (cmap.isNotEmpty()) fontCMap[fName] = cmap
                    }
                }
            }

            // Parse /Annots /Link /URI hyperlinks
            val pageLinks = ArrayList<NativePdfHyperlink>()
            val annRefs = ArrayList<Int>()
            Regex("""/Annots\s*\[([^\]]*)]""").find(pageBody)?.let { am ->
                for (rm in Regex("""(\d+)\s+\d+\s+R""").findAll(am.groupValues[1])) {
                    rm.groupValues[1].toIntOrNull()?.let { annRefs.add(it) }
                }
            }
            Regex("""/Annots\s+(\d+)\s+\d+\s+R""").find(pageBody)?.groupValues?.get(1)?.toIntOrNull()?.let { arrObj ->
                val arrBody = objMap[arrObj].orEmpty()
                for (rm in Regex("""(\d+)\s+\d+\s+R""").findAll(arrBody)) {
                    rm.groupValues[1].toIntOrNull()?.let { annRefs.add(it) }
                }
            }
            for (aId in annRefs) {
                val aBody = objMap[aId] ?: continue
                val rect = extractPdfRect(aBody) ?: continue
                var uri = extractPdfStringLiteralOnly(aBody, "URI")
                if (uri == null) {
                    val actionRef = Regex("""/A\s+(\d+)\s+\d+\s+R""").find(aBody)?.groupValues?.get(1)?.toIntOrNull()
                    if (actionRef != null) {
                        uri = objMap[actionRef]?.let { extractPdfStringLiteralOnly(it, "URI") }
                    }
                }
                if (!uri.isNullOrBlank()) {
                    val l = min(rect[0], rect[2])
                    val r = max(rect[0], rect[2])
                    val tTop = pageH - max(rect[1], rect[3])
                    val bTop = pageH - min(rect[1], rect[3])
                    pageLinks.add(NativePdfHyperlink(pageIdx, l, tTop, r, bTop, uri.trim()))
                }
            }

            // Collect all /Contents streams for this page
            val contentIds = ArrayList<Int>()
            Regex("""/Contents\s*\[([^\]]*)]""").find(pageBody)?.let { cm ->
                for (rm in Regex("""(\d+)\s+\d+\s+R""").findAll(cm.groupValues[1])) {
                    rm.groupValues[1].toIntOrNull()?.let { contentIds.add(it) }
                }
            }
            if (contentIds.isEmpty()) {
                Regex("""/Contents\s+(\d+)\s+\d+\s+R""").find(pageBody)?.groupValues?.get(1)?.toIntOrNull()?.let {
                    contentIds.add(it)
                }
            }

            val combinedStream = ByteArrayOutputStream()
            for (cid in contentIds) {
                val payload = objMap[cid]?.let { extractPdfStreamPayload(it) } ?: continue
                combinedStream.write(payload)
                combinedStream.write('\n'.code)
            }
            if (combinedStream.size() == 0 && pageBody.contains("stream")) {
                extractPdfStreamPayload(pageBody)?.let { combinedStream.write(it) }
            }

            val contentText = String(combinedStream.toByteArray(), StandardCharsets.ISO_8859_1)
            val parsedStream = parsePdfContentStream(
                content = contentText,
                pageIndex = pageIdx,
                pageHeightPt = pageH,
                fontBoldMap = fontBoldMap,
                fontCMap = fontCMap,
                hyperlinks = pageLinks
            )

            for (r in parsedStream.first) {
                totalChars += r.text.count { !it.isWhitespace() }
            }
            extractedPages.add(
                NativePdfExtractedPage(
                    pageIndex = pageIdx,
                    widthPt = pageW,
                    heightPt = pageH,
                    runs = parsedStream.first,
                    tables = parsedStream.second,
                    hyperlinks = pageLinks
                )
            )
        }

        return NativePdfDocumentExtract(
            pages = extractedPages,
            hasElectronicText = totalChars >= 4
        )
    }

    private fun decodeGlyphTokenWithCMap(rawToken: String, cmap: Map<Int, String>?): String {
        if (cmap != null && cmap.isNotEmpty() && rawToken.startsWith("<") && rawToken.endsWith(">")) {
            val hex = rawToken.substring(1, rawToken.length - 1).filter { !it.isWhitespace() }
            if (hex.length >= 4 && hex.length % 4 == 0) {
                val sb = StringBuilder()
                var k = 0
                var mappedAny = false
                while (k + 4 <= hex.length) {
                    val code = hex.substring(k, k + 4).toIntOrNull(16) ?: 0
                    val hit = cmap[code]
                    if (hit != null) {
                        sb.append(hit)
                        mappedAny = true
                    } else if (code > 0) {
                        sb.append(code.toChar())
                    }
                    k += 4
                }
                if (mappedAny) return sb.toString()
            } else if (hex.length >= 2 && hex.length % 2 == 0) {
                val sb = StringBuilder()
                var k = 0
                var mappedAny = false
                while (k + 2 <= hex.length) {
                    val code = hex.substring(k, k + 2).toIntOrNull(16) ?: 0
                    val hit = cmap[code]
                    if (hit != null) {
                        sb.append(hit)
                        mappedAny = true
                    } else if (code in 32..126) {
                        sb.append(code.toChar())
                    }
                    k += 2
                }
                if (mappedAny) return sb.toString()
            }
        }
        return decodePdfStringToken(rawToken)
    }

    private fun tokenizePdfStream(src: String): List<String> {
        val tokens = ArrayList<String>()
        var i = 0
        val len = src.length
        while (i < len) {
            val c = src[i]
            when {
                c.isWhitespace() -> i++
                c == '%' -> {
                    while (i < len && src[i] != '\n' && src[i] != '\r') i++
                }
                c == '(' -> {
                    val start = i
                    i++
                    var depth = 1
                    while (i < len && depth > 0) {
                        if (src[i] == '\\') {
                            i += 2
                            continue
                        }
                        if (src[i] == '(') depth++
                        else if (src[i] == ')') depth--
                        i++
                    }
                    tokens.add(src.substring(start, i.coerceAtMost(len)))
                }
                c == '<' -> {
                    if (i + 1 < len && src[i + 1] == '<') {
                        tokens.add("<<")
                        i += 2
                    } else {
                        val end = src.indexOf('>', i + 1)
                        if (end > i) {
                            tokens.add(src.substring(i, end + 1))
                            i = end + 1
                        } else {
                            i++
                        }
                    }
                }
                c == '>' && i + 1 < len && src[i + 1] == '>' -> {
                    tokens.add(">>")
                    i += 2
                }
                c == '[' -> {
                    val end = src.indexOf(']', i + 1)
                    if (end > i) {
                        tokens.add(src.substring(i, end + 1))
                        i = end + 1
                    } else {
                        i++
                    }
                }
                else -> {
                    val start = i
                    i++
                    while (i < len && !src[i].isWhitespace() && src[i] !in "()<>[]/%") i++
                    tokens.add(src.substring(start, i))
                }
            }
        }
        return tokens
    }

    private fun parsePdfContentStream(
        content: String,
        pageIndex: Int,
        pageHeightPt: Float,
        fontBoldMap: Map<String, Boolean>,
        fontCMap: Map<String, Map<Int, String>>,
        hyperlinks: List<NativePdfHyperlink>
    ): Pair<List<NativePdfTextRun>, List<RecognizedTable>> {
        val tokens = tokenizePdfStream(content)
        if (tokens.isEmpty()) return emptyList<NativePdfTextRun>() to emptyList()

        val runs = ArrayList<NativePdfTextRun>()
        val hLines = ArrayList<Triple<Float, Float, Float>>() // yTop, x0, x1
        val vLines = ArrayList<Triple<Float, Float, Float>>() // x, yTop0, yTop1

        var curFontName = "F1"
        var curFontSize = 11f
        var curScaleY = 1f
        var curX = 0f
        var curY = 0f
        var leading = 14f
        var curColorHex = "#0F172A"
        var pathX = 0f
        var pathY = 0f

        val operands = ArrayList<String>(12)

        fun opFloat(idxFromStart: Int): Float = operands.getOrNull(idxFromStart)?.toFloatOrNull() ?: 0f

        fun matchHyperlink(xPt: Float, yTopPt: Float, widthEstPt: Float, fontSize: Float): String {
            val cx = xPt + widthEstPt * 0.35f
            val cy = yTopPt
            for (hl in hyperlinks) {
                val pad = max(4f, fontSize * 0.8f)
                if (cx in (hl.leftPt - pad)..(hl.rightPt + pad) &&
                    cy in (hl.topPt - pad)..(hl.bottomPt + pad)
                ) {
                    return hl.url
                }
            }
            return ""
        }

        fun emitTextRun(rawDecoded: String) {
            val clean = rawDecoded.replace('\u0000', ' ').trim()
            if (clean.isEmpty()) return
            val effSize = (curFontSize * abs(curScaleY)).coerceIn(6f, 72f)
            val yTop = (pageHeightPt - curY).coerceIn(0f, pageHeightPt)
            val bold = (fontBoldMap[curFontName] == true) || effSize >= 15.5f
            val url = matchHyperlink(curX, yTop, clean.length * effSize * 0.55f, effSize)
            runs.add(
                NativePdfTextRun(
                    text = clean,
                    pageIndex = pageIndex,
                    xPt = curX.coerceAtLeast(0f),
                    yTopPt = yTop,
                    fontSizePt = effSize,
                    bold = bold,
                    colorHex = curColorHex,
                    hyperlinkUrl = url
                )
            )
        }

        for (tok in tokens) {
            val isNumber = tok.firstOrNull()?.let { it.isDigit() || it == '-' || it == '+' || it == '.' } == true &&
                tok.toFloatOrNull() != null
            val isLiteralOrNameOrArray = tok.startsWith("(") || tok.startsWith("<") || tok.startsWith("/") || tok.startsWith("[")
            if (isNumber || isLiteralOrNameOrArray) {
                operands.add(tok)
                continue
            }

            when (tok) {
                "BT" -> {
                    curX = 0f
                    curY = 0f
                    curScaleY = 1f
                }
                "Tf" -> {
                    if (operands.size >= 2) {
                        curFontName = operands[operands.size - 2].removePrefix("/")
                        curFontSize = operands.last().toFloatOrNull()?.let { abs(it) }?.takeIf { it > 0.1f } ?: 11f
                    }
                }
                "TL" -> {
                    if (operands.isNotEmpty()) {
                        leading = abs(operands.last().toFloatOrNull() ?: 14f).coerceAtLeast(6f)
                    }
                }
                "Tm" -> {
                    if (operands.size >= 6) {
                        val base = operands.size - 6
                        val d = operands[base + 3].toFloatOrNull() ?: 1f
                        val e = operands[base + 4].toFloatOrNull() ?: 0f
                        val f = operands[base + 5].toFloatOrNull() ?: 0f
                        curScaleY = if (abs(d) > 0.01f) abs(d) else 1f
                        curX = e
                        curY = f
                    }
                }
                "Td", "TD" -> {
                    if (operands.size >= 2) {
                        val tx = operands[operands.size - 2].toFloatOrNull() ?: 0f
                        val ty = operands.last().toFloatOrNull() ?: 0f
                        if (tok == "TD" && abs(ty) > 0.01f) leading = abs(ty)
                        curX += tx * curScaleY
                        curY += ty * curScaleY
                    }
                }
                "T*" -> {
                    curY -= leading * curScaleY
                }
                "rg" -> {
                    if (operands.size >= 3) {
                        val b = operands.size - 3
                        curColorHex = rgbFloatsToHex(opFloat(b), opFloat(b + 1), opFloat(b + 2))
                    }
                }
                "g" -> {
                    if (operands.isNotEmpty()) {
                        val gr = operands.last().toFloatOrNull() ?: 0f
                        curColorHex = rgbFloatsToHex(gr, gr, gr)
                    }
                }
                "k" -> {
                    if (operands.size >= 4) {
                        val b = operands.size - 4
                        val c = opFloat(b).coerceIn(0f, 1f)
                        val m = opFloat(b + 1).coerceIn(0f, 1f)
                        val y = opFloat(b + 2).coerceIn(0f, 1f)
                        val k = opFloat(b + 3).coerceIn(0f, 1f)
                        curColorHex = rgbFloatsToHex((1f - c) * (1f - k), (1f - m) * (1f - k), (1f - y) * (1f - k))
                    }
                }
                "Tj", "'" -> {
                    if (tok == "'") curY -= leading * curScaleY
                    val strTok = operands.lastOrNull()
                    if (strTok != null) {
                        emitTextRun(decodeGlyphTokenWithCMap(strTok, fontCMap[curFontName]))
                    }
                }
                "TJ" -> {
                    val arrTok = operands.lastOrNull()
                    if (arrTok != null && arrTok.startsWith("[") && arrTok.endsWith("]")) {
                        val innerTokens = tokenizePdfStream(arrTok.substring(1, arrTok.length - 1))
                        val sb = StringBuilder()
                        val cmap = fontCMap[curFontName]
                        for (itok in innerTokens) {
                            if (itok.startsWith("(") || itok.startsWith("<")) {
                                sb.append(decodeGlyphTokenWithCMap(itok, cmap))
                            } else {
                                val kern = itok.toFloatOrNull() ?: 0f
                                if (kern <= -180f && sb.isNotEmpty() && !sb.endsWith(' ')) {
                                    sb.append(' ')
                                }
                            }
                        }
                        emitTextRun(sb.toString())
                    }
                }
                "m" -> {
                    if (operands.size >= 2) {
                        pathX = operands[operands.size - 2].toFloatOrNull() ?: 0f
                        pathY = operands.last().toFloatOrNull() ?: 0f
                    }
                }
                "l" -> {
                    if (operands.size >= 2) {
                        val nx = operands[operands.size - 2].toFloatOrNull() ?: 0f
                        val ny = operands.last().toFloatOrNull() ?: 0f
                        if (abs(ny - pathY) <= 1.5f && abs(nx - pathX) >= 16f) {
                            val yTop = pageHeightPt - ny
                            hLines.add(Triple(yTop, min(pathX, nx), max(pathX, nx)))
                        } else if (abs(nx - pathX) <= 1.5f && abs(ny - pathY) >= 10f) {
                            val yt0 = pageHeightPt - max(pathY, ny)
                            val yt1 = pageHeightPt - min(pathY, ny)
                            vLines.add(Triple(nx, yt0, yt1))
                        }
                        pathX = nx
                        pathY = ny
                    }
                }
                "re" -> {
                    if (operands.size >= 4) {
                        val b = operands.size - 4
                        val rx = opFloat(b)
                        val ry = opFloat(b + 1)
                        val rw = opFloat(b + 2)
                        val rh = opFloat(b + 3)
                        if (abs(rw) >= 18f && abs(rh) >= 10f) {
                            val x0 = min(rx, rx + rw)
                            val x1 = max(rx, rx + rw)
                            val yt0 = pageHeightPt - max(ry, ry + rh)
                            val yt1 = pageHeightPt - min(ry, ry + rh)
                            hLines.add(Triple(yt0, x0, x1))
                            hLines.add(Triple(yt1, x0, x1))
                            vLines.add(Triple(x0, yt0, yt1))
                            vLines.add(Triple(x1, yt0, yt1))
                        }
                    }
                }
            }
            operands.clear()
        }

        val orderedRuns = runs.sortedWith(compareBy<NativePdfTextRun> { (it.yTopPt / 4f).roundToInt() }.thenBy { it.xPt })
        val tables = reconstructVectorTablesFromLines(orderedRuns, hLines, vLines)
        return orderedRuns to tables
    }

    private fun clusterCoordinates(vals: List<Float>, tol: Float = 4.0f): List<Float> {
        if (vals.isEmpty()) return emptyList()
        val sorted = vals.sorted()
        val out = ArrayList<Float>()
        var acc = sorted[0]
        var cnt = 1
        for (i in 1 until sorted.size) {
            if (sorted[i] - (acc / cnt) <= tol) {
                acc += sorted[i]
                cnt++
            } else {
                out.add(acc / cnt)
                acc = sorted[i]
                cnt = 1
            }
        }
        out.add(acc / cnt)
        return out
    }

    private fun reconstructVectorTablesFromLines(
        runs: List<NativePdfTextRun>,
        hLines: List<Triple<Float, Float, Float>>,
        vLines: List<Triple<Float, Float, Float>>
    ): List<RecognizedTable> {
        if (hLines.size >= 3 && vLines.size >= 3) {
            val rowBounds = clusterCoordinates(hLines.map { it.first }, 4.5f)
            val colBounds = clusterCoordinates(vLines.map { it.first }, 5.0f)
            if (rowBounds.size >= 3 && colBounds.size >= 3) {
                val nRows = (rowBounds.size - 1).coerceAtMost(200)
                val nCols = (colBounds.size - 1).coerceAtMost(32)
                val grid = Array(nRows) { Array(nCols) { StringBuilder() } }
                var assignedCount = 0
                for (run in runs) {
                    val cy = run.yTopPt - run.fontSizePt * 0.25f
                    val cx = run.xPt + 2f
                    var rHit = -1
                    for (r in 0 until nRows) {
                        if (cy >= rowBounds[r] - 4f && cy <= rowBounds[r + 1] + 5f) {
                            rHit = r
                            break
                        }
                    }
                    var cHit = -1
                    for (c in 0 until nCols) {
                        if (cx >= colBounds[c] - 5f && cx <= colBounds[c + 1] + 4f) {
                            cHit = c
                            break
                        }
                    }
                    if (rHit >= 0 && cHit >= 0) {
                        val sb = grid[rHit][cHit]
                        if (sb.isNotEmpty()) sb.append(' ')
                        sb.append(run.text)
                        assignedCount++
                    }
                }
                if (assignedCount >= 2) {
                    return listOf(
                        RecognizedTable(
                            rows = grid.map { row -> row.map { it.toString().trim() } },
                            columnCount = nCols
                        )
                    )
                }
            }
        }

        // Coordinate-aligned fallback table detector when electronic PDF uses borderless whitespace columns
        val boxes = runs.map { r ->
            OcrLineBox(
                text = r.text,
                left = r.xPt,
                top = max(0f, r.yTopPt - r.fontSizePt),
                right = r.xPt + max(12f, r.text.length * r.fontSizePt * 0.55f),
                bottom = r.yTopPt
            )
        }
        val boxTbl = DocScannerAlgorithms.reconstructTableFromBoxes(boxes)
        return listOfNotNull(boxTbl)
    }

    private fun escapeXmlText(raw: String): String {
        val sb = StringBuilder(raw.length + 12)
        for (c in raw) {
            when (c) {
                '&' -> sb.append("&amp;")
                '<' -> sb.append("&lt;")
                '>' -> sb.append("&gt;")
                '"' -> sb.append("&quot;")
                '\'' -> sb.append("&apos;")
                else -> if (c.code >= 0x20 || c == '\t' || c == '\n') sb.append(c)
            }
        }
        return sb.toString()
    }

    /**
     * Converts a `NativePdfDocumentExtract` into a high-fidelity styled `.docx` archive preserving
     * exact font sizes (`<w:sz>`), RGB/CMYK fill colors (`<w:color>`), bold runs (`<w:b/>`),
     * left indentation (`<w:ind>`), clickable external hyperlinks (`<w:hyperlink>`), and vector tables!
     */
    fun buildStyledDocxFromNativePdf(
        title: String,
        extracted: NativePdfDocumentExtract
    ): ByteArray {
        val linkRelMap = LinkedHashMap<String, String>()
        var linkSeq = 1
        for (pg in extracted.pages) {
            for (r in pg.runs) {
                val u = r.hyperlinkUrl.trim()
                if (u.isNotEmpty() && !linkRelMap.containsKey(u)) {
                    linkRelMap[u] = "rIdLink${linkSeq++}"
                }
            }
        }

        val bodyXml = StringBuilder(8192)
        bodyXml.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
        bodyXml.append(
            """<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" """ +
                """xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>"""
        )

        if (title.isNotBlank()) {
            bodyXml.append(
                """<w:p><w:r><w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="0F172A"/></w:rPr>""" +
                    """<w:t>${escapeXmlText(title)}</w:t></w:r></w:p>"""
            )
        }

        for ((pIdx, pg) in extracted.pages.withIndex()) {
            if (pIdx > 0) {
                bodyXml.append("""<w:p><w:r><w:br w:type="page"/></w:r></w:p>""")
            }
            val minX = pg.runs.minOfOrNull { it.xPt } ?: 42f

            // Group runs on the same baseline row (within 4.5 pt) into a paragraph
            val rowGroups = ArrayList<MutableList<NativePdfTextRun>>()
            for (run in pg.runs) {
                val last = rowGroups.lastOrNull()
                if (last != null && abs(last.first().yTopPt - run.yTopPt) <= 4.5f) {
                    last.add(run)
                } else {
                    rowGroups.add(mutableListOf(run))
                }
            }

            for (row in rowGroups) {
                row.sortBy { it.xPt }
                val indentPt = (row.first().xPt - minX).coerceIn(0f, 360f)
                val indentTwips = (indentPt * 20f).roundToInt()
                bodyXml.append("<w:p>")
                if (indentTwips >= 80) {
                    bodyXml.append("""<w:pPr><w:ind w:left="$indentTwips"/></w:pPr>""")
                }
                for ((rIdx, run) in row.withIndex()) {
                    val halfPts = (run.fontSizePt * 2f).roundToInt().coerceIn(14, 144)
                    val hexClean = run.colorHex.removePrefix("#").uppercase(Locale.ROOT)
                        .takeIf { it.length == 6 } ?: "0F172A"
                    val prefixSpace = if (rIdx > 0) " " else ""
                    val runXml = buildString {
                        append("<w:r><w:rPr>")
                        if (run.bold) append("<w:b/>")
                        if (run.hyperlinkUrl.isNotBlank()) {
                            append("""<w:u w:val="single"/>""")
                        }
                        append("""<w:sz w:val="$halfPts"/><w:color w:val="$hexClean"/>""")
                        append("</w:rPr>")
                        append("""<w:t xml:space="preserve">${escapeXmlText(prefixSpace + run.text)}</w:t></w:r>""")
                    }
                    val rId = linkRelMap[run.hyperlinkUrl.trim()]
                    if (rId != null) {
                        bodyXml.append("""<w:hyperlink r:id="$rId" w:history="1">$runXml</w:hyperlink>""")
                    } else {
                        bodyXml.append(runXml)
                    }
                }
                bodyXml.append("</w:p>")
            }

            // Emit reconstructed vector tables for this page
            for (tbl in pg.tables) {
                if (tbl.rows.isEmpty()) continue
                bodyXml.append("""<w:tbl><w:tblPr><w:tblBorders>""")
                for (edge in listOf("top", "left", "bottom", "right", "insideH", "insideV")) {
                    bodyXml.append("""<w:$edge w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""")
                }
                bodyXml.append("""</w:tblBorders></w:tblPr>""")
                for (tRow in tbl.rows) {
                    bodyXml.append("<w:tr>")
                    for (c in 0 until tbl.columnCount) {
                        val cellTxt = tRow.getOrElse(c) { "" }
                        bodyXml.append("""<w:tc><w:p><w:r><w:t>${escapeXmlText(cellTxt)}</w:t></w:r></w:p></w:tc>""")
                    }
                    bodyXml.append("</w:tr>")
                }
                bodyXml.append("</w:tbl>")
            }
        }

        bodyXml.append("""<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>""")

        val docRels = StringBuilder()
        docRels.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
        docRels.append("""<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
        for ((url, rId) in linkRelMap) {
            docRels.append(
                """<Relationship Id="$rId" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" """ +
                    """Target="${escapeXmlText(url)}" TargetMode="External"/>"""
            )
        }
        docRels.append("</Relationships>")

        val contentTypes = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"""

        val rootRels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""

        val bos = ByteArrayOutputStream(16 * 1024)
        ZipOutputStream(bos, StandardCharsets.UTF_8).use { zos ->
            fun putXml(path: String, xml: String) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(xml.toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }
            putXml("[Content_Types].xml", contentTypes)
            putXml("_rels/.rels", rootRels)
            putXml("word/_rels/document.xml.rels", docRels.toString())
            putXml("word/document.xml", bodyXml.toString())
        }
        return bos.toByteArray()
    }

    fun buildXlsxFromNativePdf(
        sheetName: String,
        extracted: NativePdfDocumentExtract
    ): ByteArray {
        val allTables = extracted.pages.flatMap { it.tables }
        val mergedTable = if (allTables.isNotEmpty()) {
            val cols = allTables.maxOf { it.columnCount }.coerceAtLeast(1)
            val rows = allTables.flatMap { tbl ->
                tbl.rows.map { r ->
                    if (r.size >= cols) r.take(cols) else r + List(cols - r.size) { "" }
                }
            }
            RecognizedTable(rows, cols)
        } else {
            val rows = extracted.pages.flatMap { pg ->
                pg.runs.map { listOf("P${pg.pageIndex + 1}", it.text, it.hyperlinkUrl) }
            }.ifEmpty { listOf(listOf("页码", "内容")) }
            RecognizedTable(rows, rows.maxOf { it.size }.coerceAtLeast(1))
        }
        return OfficeOpenXmlExporter.buildXlsx(sheetName.ifBlank { "提取表格" }, mergedTable)
    }

    fun buildPptxFromNativePdf(
        title: String,
        extracted: NativePdfDocumentExtract
    ): ByteArray {
        // Pure-JVM valid .pptx slide deck preserving per-page positioned text boxes, font sizes & colors
        val slides = extracted.pages.ifEmpty {
            listOf(NativePdfExtractedPage(0, 595f, 842f, emptyList(), emptyList(), emptyList()))
        }
        val bos = ByteArrayOutputStream(24 * 1024)
        ZipOutputStream(bos, StandardCharsets.UTF_8).use { zos ->
            fun putXml(path: String, xml: String) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(xml.toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }

            val ctSb = StringBuilder()
            ctSb.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            ctSb.append("""<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">""")
            ctSb.append("""<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>""")
            ctSb.append("""<Default Extension="xml" ContentType="application/xml"/>""")
            ctSb.append("""<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>""")
            for (i in slides.indices) {
                ctSb.append("""<Override PartName="/ppt/slides/slide${i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>""")
            }
            ctSb.append("</Types>")
            putXml("[Content_Types].xml", ctSb.toString())

            putXml(
                "_rels/.rels",
                """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"""
            )

            val presRels = StringBuilder()
            presRels.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            presRels.append("""<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
            for (i in slides.indices) {
                presRels.append("""<Relationship Id="rIdSld${i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide${i + 1}.xml"/>""")
            }
            presRels.append("</Relationships>")
            putXml("ppt/_rels/presentation.xml.rels", presRels.toString())

            val slideWEmus = 12_192_000L
            val slideHEmus = 6_858_000L
            val presSb = StringBuilder()
            presSb.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            presSb.append("""<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">""")
            presSb.append("<p:sldIdLst>")
            for (i in slides.indices) {
                presSb.append("""<p:sldId id="${256 + i}" r:id="rIdSld${i + 1}"/>""")
            }
            presSb.append("</p:sldIdLst>")
            presSb.append("""<p:sldSz cx="$slideWEmus" cy="$slideHEmus"/>""")
            presSb.append("""<p:notesSz cx="$slideHEmus" cy="$slideWEmus"/>""")
            presSb.append("</p:presentation>")
            putXml("ppt/presentation.xml", presSb.toString())

            for ((sIdx, pg) in slides.withIndex()) {
                val sldSb = StringBuilder()
                sldSb.append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
                sldSb.append("""<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">""")
                sldSb.append("""<p:cSld name="${escapeXmlText(title)}-${sIdx + 1}"><p:spTree>""")
                sldSb.append("""<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>""")

                val pw = max(72f, pg.widthPt)
                val ph = max(72f, pg.heightPt)
                for ((rIdx, run) in pg.runs.withIndex()) {
                    val xEmu = ((run.xPt / pw) * slideWEmus).toLong().coerceIn(0L, slideWEmus - 400_000L)
                    val yEmu = (((run.yTopPt - run.fontSizePt) / ph) * slideHEmus).toLong().coerceIn(0L, slideHEmus - 240_000L)
                    val wEmu = (max(120f, run.text.length * run.fontSizePt * 0.8f) / pw * slideWEmus).toLong()
                        .coerceIn(500_000L, slideWEmus - xEmu)
                    val hEmu = (max(22f, run.fontSizePt * 1.8f) / ph * slideHEmus).toLong().coerceIn(240_000L, 1_800_000L)
                    val szHundredths = (run.fontSizePt * 100f).roundToInt().coerceIn(800, 7200)
                    val hexCol = run.colorHex.removePrefix("#").uppercase(Locale.ROOT).takeIf { it.length == 6 } ?: "0F172A"
                    val bAttr = if (run.bold) """ b="1"""" else ""
                    sldSb.append(
                        """<p:sp><p:nvSpPr><p:cNvPr id="${rIdx + 2}" name="Text${rIdx + 1}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>""" +
                            """<p:spPr><a:xfrm><a:off x="$xEmu" y="$yEmu"/><a:ext cx="$wEmu" cy="$hEmu"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>""" +
                            """<p:txBody><a:bodyPr wrap="square"/><a:lstStyle/><a:p><a:r><a:rPr lang="zh-CN" sz="$szHundredths"$bAttr><a:solidFill><a:srgbClr val="$hexCol"/></a:solidFill></a:rPr>""" +
                            """<a:t>${escapeXmlText(run.text)}</a:t></a:r></a:p></p:txBody></p:sp>"""
                    )
                }
                sldSb.append("</p:spTree></p:cSld></p:sld>")
                putXml("ppt/slides/slide${sIdx + 1}.xml", sldSb.toString())
            }
        }
        return bos.toByteArray()
    }
}

// ============================================================================
// 5. Zero-Config Official OneID Personal Cloud Document Vault Client
//    (https://fwpt.cn/auth + https://fwpt.cn/pinshot-api/api/v1/vault/*)
// ============================================================================

data class OneIdVaultSession(
    val sub: String,
    val username: String,
    val email: String,
    val accessToken: String,
    val refreshToken: String,
    val expiresAtMs: Long
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("sub", sub)
        put("username", username)
        put("email", email)
        put("accessToken", accessToken)
        put("refreshToken", refreshToken)
        put("expiresAtMs", expiresAtMs)
    }

    companion object {
        fun fromJson(raw: String): OneIdVaultSession? = runCatching {
            if (raw.isBlank()) return null
            val o = JSONObject(raw)
            val tok = o.optString("accessToken", "").trim()
            if (tok.isEmpty()) return null
            OneIdVaultSession(
                sub = o.optString("sub", ""),
                username = o.optString("username", ""),
                email = o.optString("email", ""),
                accessToken = tok,
                refreshToken = o.optString("refreshToken", ""),
                expiresAtMs = o.optLong("expiresAtMs", 0L)
            )
        }.getOrNull()
    }
}

data class VaultQuotaInfo(
    val usedBytes: Long,
    val quotaBytes: Long,
    val itemCount: Int,
    val trashCount: Int
)

data class VaultCloudItem(
    val id: String,
    val name: String,
    val folderPath: String,
    val isFolder: Boolean,
    val mimeType: String,
    val sizeBytes: Long,
    val sha256: String,
    val updatedAtMs: Long,
    val trashedAtMs: Long
)

data class VaultListResponse(
    val currentFolder: String,
    val folders: List<String>,
    val items: List<VaultCloudItem>
)

object OneIdCloudVaultClient {
    const val DEFAULT_API_BASE = "https://fwpt.cn/pinshot-api"
    const val DEFAULT_ONEID_ISSUER = "https://fwpt.cn/auth"
    const val DEFAULT_ONEID_CLIENT_ID = "pinshot-desktop"
    const val DIRECT_REDIRECT_URI = "http://127.0.0.1:18492/callback"
    const val DEFAULT_ONEID_SCOPE = "openid profile email offline_access"
    private const val CSRF_COOKIE_NAME = "fwpt_auth_csrf"
    private const val SECRET_KEY_SESSION = "oneid_vault_session_v1"

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    fun loadSession(secretStore: SecureSecretStore): OneIdVaultSession? =
        OneIdVaultSession.fromJson(secretStore.getSecret(SECRET_KEY_SESSION))

    fun saveSession(secretStore: SecureSecretStore, session: OneIdVaultSession) {
        secretStore.putSecret(SECRET_KEY_SESSION, session.toJson().toString())
    }

    fun clearSession(secretStore: SecureSecretStore) {
        secretStore.removeSecret(SECRET_KEY_SESSION)
    }

    fun normalizeVaultFolderPath(raw: String): String {
        val unified = raw.replace('\\', '/').trim()
        if (unified.isEmpty() || unified == "/") return "/"
        val parts = unified.split('/')
        val clean = ArrayList<String>()
        for (p in parts) {
            val s = p.trim()
            if (s.isEmpty() || s == ".") continue
            if (s == "..") {
                if (clean.isNotEmpty()) clean.removeAt(clean.size - 1)
                continue
            }
            clean.add(s.replace(Regex("""[<>:"|?*\x00-\x1F]"""), "_"))
        }
        return if (clean.isEmpty()) "/" else "/" + clean.joinToString("/")
    }

    /**
     * Safely parses JSON or plain-text HTTP error responses without swallowing `403/429/5xx`
     * non-JSON bodies into generic parse exceptions.
     */
    fun parseSafeApiJson(statusCode: Int, rawBody: String, actionLabel: String): JSONObject {
        val trimmed = rawBody.trim()
        val parsed = if (trimmed.startsWith("{")) {
            runCatching { JSONObject(trimmed) }.getOrNull()
        } else {
            null
        }
        if (statusCode !in 200..299) {
            val serverMsg = parsed?.optString("error", "")
                ?.ifBlank { parsed.optString("message", "") }
                ?.ifBlank { parsed.optString("error_description", "") }
                .orEmpty()
            val cleanText = if (serverMsg.isNotBlank()) {
                serverMsg
            } else if (trimmed.isNotBlank() && !trimmed.startsWith("<")) {
                trimmed.take(160)
            } else {
                "$actionLabel 失败 (HTTP $statusCode)"
            }
            throw IllegalStateException(cleanText)
        }
        return parsed ?: throw IllegalStateException("$actionLabel 返回了非预期的响应格式 (HTTP $statusCode)")
    }

    fun parseQuotaJson(obj: JSONObject): VaultQuotaInfo = VaultQuotaInfo(
        usedBytes = obj.optLong("usedBytes", 0L).coerceAtLeast(0L),
        quotaBytes = obj.optLong("quotaBytes", 500L * 1024L * 1024L).coerceAtLeast(1L),
        itemCount = obj.optInt("itemCount", 0).coerceAtLeast(0),
        trashCount = obj.optInt("trashCount", 0).coerceAtLeast(0)
    )

    fun parseVaultListJson(obj: JSONObject, requestedFolder: String = "/"): VaultListResponse {
        val curFolder = normalizeVaultFolderPath(obj.optString("folder", obj.optString("currentFolder", requestedFolder)))
        val folders = ArrayList<String>()
        obj.optJSONArray("folders")?.let { arr ->
            for (i in 0 until arr.length()) {
                val elem = arr.opt(i)
                val pathStr = when (elem) {
                    is JSONObject -> elem.optString("folderPath", elem.optString("path", elem.optString("name", "")))
                    is String -> elem
                    else -> ""
                }
                val norm = normalizeVaultFolderPath(pathStr)
                if (norm != "/" && norm != curFolder && norm !in folders) {
                    folders.add(norm)
                }
            }
        }

        val items = ArrayList<VaultCloudItem>()
        obj.optJSONArray("items")?.let { arr ->
            for (i in 0 until arr.length()) {
                val it = arr.optJSONObject(i) ?: continue
                val isDir = it.optBoolean("isFolder", it.optBoolean("isDirectory", false))
                val name = it.optString("name", it.optString("fileName", "未命名文档"))
                val fPath = normalizeVaultFolderPath(it.optString("folderPath", it.optString("folder", curFolder)))
                if (isDir) {
                    val dirFull = normalizeVaultFolderPath("$fPath/$name")
                    if (dirFull !in folders) folders.add(dirFull)
                }
                items.add(
                    VaultCloudItem(
                        id = it.optString("id", it.optString("itemId", "")),
                        name = name,
                        folderPath = fPath,
                        isFolder = isDir,
                        mimeType = it.optString("mimeType", "application/octet-stream"),
                        sizeBytes = it.optLong("sizeBytes", it.optLong("size", 0L)).coerceAtLeast(0L),
                        sha256 = it.optString("sha256", ""),
                        updatedAtMs = it.optLong("updatedAt", it.optLong("updatedAtMs", 0L)),
                        trashedAtMs = it.optLong("trashedAt", it.optLong("trashedAtMs", 0L))
                    )
                )
            }
        }
        return VaultListResponse(curFolder, folders.sorted(), items)
    }

    private fun extractCookieValue(setCookieHeaders: List<String>, cookieName: String): String? {
        val prefix = "$cookieName="
        for (hdr in setCookieHeaders) {
            val firstPart = hdr.substringBefore(';').trim()
            if (firstPart.startsWith(prefix)) {
                val v = firstPart.removePrefix(prefix).trim()
                if (v.isNotEmpty()) return v
            }
        }
        return null
    }

    private fun urlEncode(v: String): String =
        URLEncoder.encode(v, StandardCharsets.UTF_8.name()).replace("+", "%20")

    private fun parseJwtSubFallback(jwt: String): Pair<String, String> {
        val parts = jwt.split('.')
        if (parts.size < 2) return "user" to ""
        return runCatching {
            val payloadJson = String(Base64.getUrlDecoder().decode(parts[1]), StandardCharsets.UTF_8)
            val o = JSONObject(payloadJson)
            val sub = o.optString("sub", "user")
            val name = o.optString("preferred_username", o.optString("name", o.optString("username", "")))
            sub to name
        }.getOrDefault("user" to "")
    }

    /**
     * Zero-Config Direct In-App FWPT OneID 2.0 PKCE Login (no browser launch, no Client ID setup).
     */
    suspend fun loginOneIdDirect(
        account: String,
        password: String,
        authIssuer: String = DEFAULT_ONEID_ISSUER
    ): Result<OneIdVaultSession> = withContext(Dispatchers.IO) {
        runCatching {
            val acc = account.trim()
            require(acc.isNotEmpty()) { "请输入通行证账号、邮箱或手机号" }
            require(password.isNotEmpty()) { "请输入登录密码" }

            val issuer = authIssuer.trimEnd('/')
            val verifier = CloudOAuthPkceEngine.generateCodeVerifier(32)
            val challenge = CloudOAuthPkceEngine.computeCodeChallengeS256(verifier)
            val stateNonce = CloudOAuthPkceEngine.generateStateToken()

            val authzUrl = "$issuer/authorize" +
                "?client_id=${urlEncode(DEFAULT_ONEID_CLIENT_ID)}" +
                "&redirect_uri=${urlEncode(DIRECT_REDIRECT_URI)}" +
                "&response_type=code" +
                "&scope=${urlEncode(DEFAULT_ONEID_SCOPE)}" +
                "&code_challenge=${urlEncode(challenge)}" +
                "&code_challenge_method=S256" +
                "&state=${urlEncode(stateNonce)}" +
                "&prompt=login"

            val csrfToken = httpClient.newCall(Request.Builder().url(authzUrl).get().build()).execute().use { resp ->
                if (!resp.isSuccessful) {
                    error("连接官方认证中心失败 (HTTP ${resp.code})")
                }
                extractCookieValue(resp.headers("Set-Cookie"), CSRF_COOKIE_NAME)
                    ?: error("未能获取安全登录会话令牌，请稍后重试")
            }

            val loginPayload = JSONObject().apply {
                put("account", acc)
                put("password", password)
                put("client_id", DEFAULT_ONEID_CLIENT_ID)
                put("redirect_uri", DIRECT_REDIRECT_URI)
                put("state", stateNonce)
                put("code_challenge", challenge)
                put("scope", DEFAULT_ONEID_SCOPE)
                put("csrf_token", csrfToken)
            }.toString()

            val loginReq = Request.Builder()
                .url("$issuer/login")
                .header("Cookie", "$CSRF_COOKIE_NAME=$csrfToken")
                .post(loginPayload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()

            val authCode = httpClient.newCall(loginReq).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                val json = parseSafeApiJson(resp.code, raw, "通行证登录")
                if (json.optInt("code", -1) != 0) {
                    error(json.optString("message", "账号或密码验证未通过"))
                }
                val redirectTo = json.optString("redirect_to", "").trim()
                CloudOAuthPkceEngine.parseRedirectCallbackOrCode(redirectTo, stateNonce).getOrThrow()
            }

            val tokenPayload = JSONObject().apply {
                put("grant_type", "authorization_code")
                put("code", authCode)
                put("client_id", DEFAULT_ONEID_CLIENT_ID)
                put("redirect_uri", DIRECT_REDIRECT_URI)
                put("code_verifier", verifier)
            }.toString()

            val tokenReq = Request.Builder()
                .url("$issuer/token")
                .post(tokenPayload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()

            httpClient.newCall(tokenReq).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                val json = parseSafeApiJson(resp.code, raw, "换取访问令牌")
                val access = json.optString("access_token", "").trim()
                if (access.isEmpty()) error("认证服务未返回有效访问凭据")
                val refresh = json.optString("refresh_token", "").trim()
                val expiresInSec = json.optLong("expires_in", 900L).coerceAtLeast(60L)
                val userObj = json.optJSONObject("user")
                val (jwtSub, jwtName) = parseJwtSubFallback(access)
                OneIdVaultSession(
                    sub = userObj?.optString("sub", jwtSub)?.ifBlank { jwtSub } ?: jwtSub,
                    username = userObj?.optString("name", jwtName)?.ifBlank { acc } ?: acc,
                    email = userObj?.optString("email", "").orEmpty(),
                    accessToken = access,
                    refreshToken = refresh,
                    expiresAtMs = System.currentTimeMillis() + expiresInSec * 1000L
                )
            }
        }
    }

    suspend fun ensureFreshSession(
        session: OneIdVaultSession,
        secretStore: SecureSecretStore? = null,
        authIssuer: String = DEFAULT_ONEID_ISSUER
    ): Result<OneIdVaultSession> = withContext(Dispatchers.IO) {
        runCatching {
            val now = System.currentTimeMillis()
            if (session.expiresAtMs <= 0L || now + 60_000L < session.expiresAtMs || session.refreshToken.isBlank()) {
                return@runCatching session
            }
            val payload = JSONObject().apply {
                put("grant_type", "refresh_token")
                put("client_id", DEFAULT_ONEID_CLIENT_ID)
                put("refresh_token", session.refreshToken)
            }.toString()
            val req = Request.Builder()
                .url("${authIssuer.trimEnd('/')}/token")
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val refreshed = httpClient.newCall(req).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                val json = parseSafeApiJson(resp.code, raw, "续期通行证会话")
                val access = json.optString("access_token", "").trim()
                if (access.isEmpty()) error("续期响应缺少访问令牌")
                val refresh = json.optString("refresh_token", session.refreshToken).ifBlank { session.refreshToken }
                val expSec = json.optLong("expires_in", 900L).coerceAtLeast(60L)
                session.copy(
                    accessToken = access,
                    refreshToken = refresh,
                    expiresAtMs = System.currentTimeMillis() + expSec * 1000L
                )
            }
            secretStore?.let { saveSession(it, refreshed) }
            refreshed
        }
    }

    suspend fun getQuota(
        accessToken: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultQuotaInfo> = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/quota")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .header("Accept", "application/json")
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                val json = parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "获取个人云空间配额")
                parseQuotaJson(json)
            }
        }
    }

    suspend fun listItems(
        accessToken: String,
        folderPath: String = "/",
        includeTrash: Boolean = false,
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultListResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val norm = normalizeVaultFolderPath(folderPath)
            val baseHttp = "${apiBase.trimEnd('/')}/api/v1/vault/list".toHttpUrlOrNull()
                ?: error("云空间服务地址无效")
            val url = baseHttp.newBuilder()
                .addQueryParameter("folder", norm)
                .addQueryParameter("includeTrash", if (includeTrash) "1" else "0")
                .build()
            val req = Request.Builder()
                .url(url)
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .header("Accept", "application/json")
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                val json = parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "获取个人云空间文件列表")
                parseVaultListJson(json, norm)
            }
        }
    }

    suspend fun mkdir(
        accessToken: String,
        folderPath: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val norm = normalizeVaultFolderPath(folderPath)
            require(norm != "/") { "请输入要新建的文件夹名称" }
            val bodyJson = JSONObject().apply {
                put("folderPath", norm)
                put("folder", norm)
                put("path", norm)
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/mkdir")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(bodyJson.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "创建云端文件夹")
                norm
            }
        }
    }

    suspend fun uploadFile(
        accessToken: String,
        folderPath: String,
        fileName: String,
        mimeType: String,
        bytes: ByteArray,
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultCloudItem> = withContext(Dispatchers.IO) {
        runCatching {
            require(bytes.isNotEmpty()) { "上传文件不能为空" }
            require(bytes.size <= 25 * 1024 * 1024) { "单个云文档体积上限为 25 MB" }
            val normFolder = normalizeVaultFolderPath(folderPath)
            val cleanName = fileName.trim().replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "document.pdf" }
            val b64 = Base64.getEncoder().encodeToString(bytes)
            val bodyJson = JSONObject().apply {
                put("name", cleanName)
                put("fileName", cleanName)
                put("folderPath", normFolder)
                put("folder", normFolder)
                put("mimeType", mimeType.ifBlank { "application/octet-stream" })
                put("dataBase64", b64)
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/upload")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(bodyJson.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                val json = parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "上传文档至个人云空间")
                val itemObj = json.optJSONObject("item") ?: json
                VaultCloudItem(
                    id = itemObj.optString("id", itemObj.optString("itemId", "")),
                    name = itemObj.optString("name", cleanName),
                    folderPath = normalizeVaultFolderPath(itemObj.optString("folderPath", normFolder)),
                    isFolder = false,
                    mimeType = itemObj.optString("mimeType", mimeType),
                    sizeBytes = itemObj.optLong("sizeBytes", bytes.size.toLong()),
                    sha256 = itemObj.optString("sha256", ""),
                    updatedAtMs = itemObj.optLong("updatedAt", System.currentTimeMillis()),
                    trashedAtMs = 0L
                )
            }
        }
    }

    suspend fun downloadFile(
        accessToken: String,
        itemId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanId = itemId.trim()
            require(cleanId.isNotEmpty()) { "无效的云端文档标识" }
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/download/${urlEncode(cleanId)}")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "下载云空间文档")
                }
                val body = resp.body ?: error("云空间返回空文件流")
                val out = ByteArrayOutputStream()
                body.byteStream().use { ins ->
                    val buf = ByteArray(16 * 1024)
                    var total = 0
                    while (true) {
                        val n = ins.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > 32 * 1024 * 1024) error("下载文件超过安全体积上限")
                        out.write(buf, 0, n)
                    }
                }
                out.toByteArray()
            }
        }
    }

    suspend fun trashItem(
        accessToken: String,
        itemId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanId = itemId.trim()
            require(cleanId.isNotEmpty()) { "无效的云端文档标识" }
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/trash/${urlEncode(cleanId)}")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post("{}".toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "移入云空间回收站")
                Unit
            }
        }
    }

    suspend fun restoreItem(
        accessToken: String,
        itemId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanId = itemId.trim()
            require(cleanId.isNotEmpty()) { "无效的云端文档标识" }
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/restore/${urlEncode(cleanId)}")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post("{}".toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "从回收站恢复文档")
                Unit
            }
        }
    }

    suspend fun purgeItem(
        accessToken: String,
        itemId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanId = itemId.trim()
            require(cleanId.isNotEmpty()) { "无效的云端文档标识" }
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/purge/${urlEncode(cleanId)}")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .delete()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseSafeApiJson(resp.code, resp.body?.string().orEmpty(), "彻底清除回收站文档")
                Unit
            }
        }
    }
}
