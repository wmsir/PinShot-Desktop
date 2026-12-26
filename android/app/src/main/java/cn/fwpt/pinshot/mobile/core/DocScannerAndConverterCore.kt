package cn.fwpt.pinshot.mobile.core

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.time.Instant
import java.util.Locale
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

// ============================================================================
// PinShot Document Scanner, High-Precision OCR/Table & Format Conversion Core
// Pure JVM / zero Android SDK dependencies (100% unit-testable on host JVM)
// ============================================================================

data class NormPoint(val x: Float, val y: Float)

data class ScanQuad(
    val tl: NormPoint,
    val tr: NormPoint,
    val br: NormPoint,
    val bl: NormPoint
) {
    companion object {
        val FULL = ScanQuad(
            tl = NormPoint(0f, 0f),
            tr = NormPoint(1f, 0f),
            br = NormPoint(1f, 1f),
            bl = NormPoint(0f, 1f)
        )
    }
}

enum class ScanEnhanceFilter(val label: String) {
    ORIGINAL("原图"),
    AUTO_MAGIC("增亮锐化"),
    DOCUMENT_WHITEN("去阴影增白"),
    BW_CRISP("高清黑白"),
    GRAYSCALE_PRINT("省墨灰度"),
    REMOVE_HANDWRITING("去彩笔笔迹"),
    ERASE_HANDWRITING("试卷去手写"),
    ERASE_BLUE_RED_INK("去蓝红笔迹"),
    BOOK_CURVE_CLEAN("去底纹防眩"),
    INVOICE_RED_KEEP("红章发票")
}

enum class IdCardTemplate(val label: String, val ratioW: Float, val ratioH: Float) {
    ID_CARD_A4("身份证双面 A4", 85.6f, 54.0f),
    PASSPORT_A4("护照内页 A4", 125f, 88f),
    DRIVER_LICENSE_A4("驾驶证正副页 A4", 88f, 60f),
    BANK_CARD_A4("银行卡双面 A4", 85.6f, 54.0f),
    BUSINESS_LICENSE_A4("营业执照 A4", 297f, 210f)
}

data class OcrLineBox(
    val text: String,
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float
)

data class RecognizedTable(
    val rows: List<List<String>>,
    val columnCount: Int,
    val mergedRegions: List<TableMergedRegion> = emptyList()
)

data class StructuredDocField(
    val label: String,
    val value: String,
    val category: String
)

data class OcrStructuredResult(
    val rawText: String,
    val formattedText: String,
    val lines: List<OcrLineBox>,
    val table: RecognizedTable?,
    val extractedFields: List<StructuredDocField>,
    val charCount: Int,
    val formulas: List<RecognizedFormula> = emptyList(),
    val columnLayoutCount: Int = 1
)

data class ScannedPageItem(
    val id: String,
    val originalPath: String,
    val processedPath: String,
    val quad: ScanQuad = ScanQuad.FULL,
    val filter: ScanEnhanceFilter = ScanEnhanceFilter.DOCUMENT_WHITEN,
    val rotationDeg: Int = 0,
    val ocrText: String = ""
)

data class ScannedDocumentRecord(
    val id: String,
    val title: String,
    val folderName: String = "默认文档",
    val pages: List<ScannedPageItem>,
    val createdAtMs: Long,
    val updatedAtMs: Long,
    val watermarkText: String = ""
)

data class ConvertedFileRecord(
    val id: String,
    val title: String,
    val format: String,
    val filePath: String,
    val sizeBytes: Long,
    val createdAtMs: Long,
    val sourceTag: String = "扫描转换"
)

data class CloudDriveDocItem(
    val id: String,
    val sourceId: String,
    val name: String,
    val remotePath: String,
    val isDirectory: Boolean,
    val sizeBytes: Long,
    val modifiedMs: Long,
    val mimeType: String,
    val extension: String,
    val providerFileId: String = ""
)

enum class PptxLayoutMode(val label: String, val summary: String) {
    EDITABLE_OVERLAY("可编辑图文叠加", "保留页面底图并在文字位置叠加原生可编辑文本框"),
    EDITABLE_TEXT_ONLY("纯可编辑文本框", "白底纯原生文本框排版，自由修改字体与版式"),
    IMAGE_ONLY("纯高清图片", "每页嵌入高清页面图像，严格保留原始视觉")
}

enum class CloudDocFilter(val label: String) {
    ALL("全部"),
    PDF("PDF"),
    WORD("Word"),
    EXCEL("Excel"),
    IMAGE("图片"),
    OTHER("其他")
}

object DocScannerAlgorithms {

    // ------------------------------------------------------------------------
    // 1. Automatic Document Boundary Detection (RGBA8 -> Clamped Convex Quad)
    // ------------------------------------------------------------------------
    fun detectDocumentQuadRgba(rgba: ByteArray, width: Int, height: Int): ScanQuad {
        if (width < 8 || height < 8 || rgba.size < width * height * 4) return ScanQuad.FULL

        val maxSide = 160
        val scale = if (max(width, height) > maxSide) maxSide.toDouble() / max(width, height) else 1.0
        val sw = max(8, (width * scale).roundToInt())
        val sh = max(8, (height * scale).roundToInt())
        val total = sw * sh

        val rArr = IntArray(total)
        val gArr = IntArray(total)
        val bArr = IntArray(total)
        val luma = FloatArray(total)
        val sat = FloatArray(total)

        var minL = 255f
        var maxL = 0f
        for (y in 0 until sh) {
            val sy = ((y.toDouble() * (height - 1)) / max(1, sh - 1)).roundToInt().coerceIn(0, height - 1)
            val srcRow = sy * width
            val dstRow = y * sw
            for (x in 0 until sw) {
                val sx = ((x.toDouble() * (width - 1)) / max(1, sw - 1)).roundToInt().coerceIn(0, width - 1)
                val off = (srcRow + sx) * 4
                val r = rgba[off].toInt() and 0xFF
                val g = rgba[off + 1].toInt() and 0xFF
                val b = rgba[off + 2].toInt() and 0xFF
                val idx = dstRow + x
                rArr[idx] = r
                gArr[idx] = g
                bArr[idx] = b
                val l = 0.299f * r + 0.587f * g + 0.114f * b
                luma[idx] = l
                sat[idx] = (maxOf(r, g, b) - minOf(r, g, b)).toFloat()
                if (l < minL) minL = l
                if (l > maxL) maxL = l
            }
        }
        if (maxL - minL < 14f) return ScanQuad.FULL

        // Sample outer border ring as background reference
        var bgRSum = 0L
        var bgGSum = 0L
        var bgBSum = 0L
        var bgLSum = 0.0
        var bgCount = 0
        val ring = max(1, min(sw, sh) / 36)
        for (y in 0 until sh) {
            for (x in 0 until sw) {
                if (x < ring || x >= sw - ring || y < ring || y >= sh - ring) {
                    val idx = y * sw + x
                    bgRSum += rArr[idx]
                    bgGSum += gArr[idx]
                    bgBSum += bArr[idx]
                    bgLSum += luma[idx]
                    bgCount++
                }
            }
        }
        if (bgCount == 0) return ScanQuad.FULL
        val bgR = bgRSum.toFloat() / bgCount
        val bgG = bgGSum.toFloat() / bgCount
        val bgB = bgBSum.toFloat() / bgCount
        val bgL = (bgLSum / bgCount).toFloat()

        // Compute color distance from border background + dynamic threshold
        val dist = FloatArray(total)
        var maxDist = 0f
        var sumDist = 0.0
        for (i in 0 until total) {
            val dr = rArr[i] - bgR
            val dg = gArr[i] - bgG
            val db = bArr[i] - bgB
            val d = sqrt(dr * dr + dg * dg + db * db)
            dist[i] = d
            if (d > maxDist) maxDist = d
            sumDist += d
        }
        val meanDist = (sumDist / total).toFloat()
        if (maxDist < 28f) return ScanQuad.FULL

        val distThresh = max(28f, min(maxDist * 0.45f, meanDist * 0.95f + 16f))
        val rawMask = BooleanArray(total)
        for (i in 0 until total) {
            val isBrightPaperOnDark = bgL < 140f && luma[i] > bgL + 30f && sat[i] < 78f
            rawMask[i] = dist[i] >= distThresh || isBrightPaperOnDark
        }

        // Remove isolated desk specks via 3x3 neighbor majority filter
        val cleanMask = BooleanArray(total)
        for (y in 1 until sh - 1) {
            val row = y * sw
            for (x in 1 until sw - 1) {
                val idx = row + x
                if (!rawMask[idx]) continue
                var cnt = 0
                for (dy in -1..1) {
                    val nRow = (y + dy) * sw
                    for (dx in -1..1) {
                        if (rawMask[nRow + x + dx]) cnt++
                    }
                }
                cleanMask[idx] = cnt >= 4
            }
        }
        // Keep border foreground pixels if supported by inner neighbors
        for (x in 0 until sw) {
            if (rawMask[x] && cleanMask[sw + x]) cleanMask[x] = true
            val bIdx = (sh - 1) * sw + x
            if (rawMask[bIdx] && cleanMask[(sh - 2) * sw + x]) cleanMask[bIdx] = true
        }
        for (y in 1 until sh - 1) {
            val lIdx = y * sw
            if (rawMask[lIdx] && cleanMask[lIdx + 1]) cleanMask[lIdx] = true
            val rIdx = y * sw + sw - 1
            if (rawMask[rIdx] && cleanMask[rIdx - 1]) cleanMask[rIdx] = true
        }

        // Largest connected component via iterative BFS
        val visited = BooleanArray(total)
        val queue = IntArray(total)
        var bestComp: IntArray? = null
        var bestArea = 0

        for (start in 0 until total) {
            if (!cleanMask[start] || visited[start]) continue
            var head = 0
            var tail = 0
            visited[start] = true
            queue[tail++] = start
            while (head < tail) {
                val cur = queue[head++]
                val cx = cur % sw
                val cy = cur / sw
                if (cx > 0) {
                    val nb = cur - 1
                    if (cleanMask[nb] && !visited[nb]) { visited[nb] = true; queue[tail++] = nb }
                }
                if (cx + 1 < sw) {
                    val nb = cur + 1
                    if (cleanMask[nb] && !visited[nb]) { visited[nb] = true; queue[tail++] = nb }
                }
                if (cy > 0) {
                    val nb = cur - sw
                    if (cleanMask[nb] && !visited[nb]) { visited[nb] = true; queue[tail++] = nb }
                }
                if (cy + 1 < sh) {
                    val nb = cur + sw
                    if (cleanMask[nb] && !visited[nb]) { visited[nb] = true; queue[tail++] = nb }
                }
            }
            if (tail > bestArea) {
                bestArea = tail
                bestComp = queue.copyOf(tail)
            }
        }

        val comp = bestComp
        val areaRatio = bestArea.toFloat() / total.toFloat()
        if (comp != null && areaRatio in 0.06f..0.96f) {
            var minSum = Int.MAX_VALUE
            var maxSum = Int.MIN_VALUE
            var maxDiff = Int.MIN_VALUE
            var minDiff = Int.MAX_VALUE
            var tlX = 0; var tlY = 0
            var trX = sw - 1; var trY = 0
            var brX = sw - 1; var brY = sh - 1
            var blX = 0; var blY = sh - 1
            var minX = sw - 1; var maxX = 0; var minY = sh - 1; var maxY = 0

            for (idx in comp) {
                val x = idx % sw
                val y = idx / sw
                if (x < minX) minX = x
                if (x > maxX) maxX = x
                if (y < minY) minY = y
                if (y > maxY) maxY = y
                val s = x + y
                val d = x - y
                if (s < minSum) { minSum = s; tlX = x; tlY = y }
                if (s > maxSum) { maxSum = s; brX = x; brY = y }
                if (d > maxDiff) { maxDiff = d; trX = x; trY = y }
                if (d < minDiff) { minDiff = d; blX = x; blY = y }
            }

            val denomX = max(1f, (sw - 1).toFloat())
            val denomY = max(1f, (sh - 1).toFloat())
            val candidate = ScanQuad(
                tl = NormPoint((tlX / denomX).coerceIn(0f, 1f), (tlY / denomY).coerceIn(0f, 1f)),
                tr = NormPoint((trX / denomX).coerceIn(0f, 1f), (trY / denomY).coerceIn(0f, 1f)),
                br = NormPoint((brX / denomX).coerceIn(0f, 1f), (brY / denomY).coerceIn(0f, 1f)),
                bl = NormPoint((blX / denomX).coerceIn(0f, 1f), (blY / denomY).coerceIn(0f, 1f))
            )
            if (isValidConvexQuad(candidate, minArea = 0.055f)) {
                return candidate
            }
            val bbox = ScanQuad(
                tl = NormPoint((minX / denomX).coerceIn(0f, 1f), (minY / denomY).coerceIn(0f, 1f)),
                tr = NormPoint((maxX / denomX).coerceIn(0f, 1f), (minY / denomY).coerceIn(0f, 1f)),
                br = NormPoint((maxX / denomX).coerceIn(0f, 1f), (maxY / denomY).coerceIn(0f, 1f)),
                bl = NormPoint((minX / denomX).coerceIn(0f, 1f), (maxY / denomY).coerceIn(0f, 1f))
            )
            if (isValidConvexQuad(bbox, minArea = 0.055f)) return bbox
        }

        // Gradient projection fallback (Sobel edge profiles along X and Y)
        val colEnergy = FloatArray(sw)
        val rowEnergy = FloatArray(sh)
        for (y in 1 until sh - 1) {
            for (x in 1 until sw - 1) {
                val gx = -luma[(y - 1) * sw + x - 1] - 2f * luma[y * sw + x - 1] - luma[(y + 1) * sw + x - 1] +
                    luma[(y - 1) * sw + x + 1] + 2f * luma[y * sw + x + 1] + luma[(y + 1) * sw + x + 1]
                val gy = -luma[(y - 1) * sw + x - 1] - 2f * luma[(y - 1) * sw + x] - luma[(y - 1) * sw + x + 1] +
                    luma[(y + 1) * sw + x - 1] + 2f * luma[(y + 1) * sw + x] + luma[(y + 1) * sw + x + 1]
                colEnergy[x] += abs(gx)
                rowEnergy[y] += abs(gy)
            }
        }
        val maxCol = colEnergy.maxOrNull() ?: 0f
        val maxRow = rowEnergy.maxOrNull() ?: 0f
        if (maxCol > 1f && maxRow > 1f) {
            val colCut = maxCol * 0.35f
            val rowCut = maxRow * 0.35f
            var left = 0
            while (left < sw / 2 && colEnergy[left] < colCut) left++
            var right = sw - 1
            while (right > sw / 2 && colEnergy[right] < colCut) right--
            var top = 0
            while (top < sh / 2 && rowEnergy[top] < rowCut) top++
            var bottom = sh - 1
            while (bottom > sh / 2 && rowEnergy[bottom] < rowCut) bottom--
            val denomX = max(1f, (sw - 1).toFloat())
            val denomY = max(1f, (sh - 1).toFloat())
            val fallback = ScanQuad(
                tl = NormPoint((left / denomX).coerceIn(0f, 1f), (top / denomY).coerceIn(0f, 1f)),
                tr = NormPoint((right / denomX).coerceIn(0f, 1f), (top / denomY).coerceIn(0f, 1f)),
                br = NormPoint((right / denomX).coerceIn(0f, 1f), (bottom / denomY).coerceIn(0f, 1f)),
                bl = NormPoint((left / denomX).coerceIn(0f, 1f), (bottom / denomY).coerceIn(0f, 1f))
            )
            if (isValidConvexQuad(fallback, minArea = 0.08f)) return fallback
        }
        return ScanQuad.FULL
    }

    private fun isValidConvexQuad(q: ScanQuad, minArea: Float): Boolean {
        val pts = arrayOf(q.tl, q.tr, q.br, q.bl)
        var area2 = 0f
        var sign = 0
        for (i in 0 until 4) {
            val a = pts[i]
            val b = pts[(i + 1) % 4]
            val c = pts[(i + 2) % 4]
            area2 += a.x * b.y - b.x * a.y
            val cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
            if (abs(cross) < 1e-4f) return false
            val curSign = if (cross > 0f) 1 else -1
            if (sign == 0) sign = curSign else if (sign != curSign) return false
        }
        val area = abs(area2) * 0.5f
        return area >= minArea && area <= 0.999f
    }

    // ------------------------------------------------------------------------
    // 2. Projective 3x3 Homography Solver & Bilinear Perspective Warp
    // ------------------------------------------------------------------------
    fun solveHomography3x3(
        src: List<Pair<Double, Double>>,
        dst: List<Pair<Double, Double>>
    ): DoubleArray? {
        if (src.size != 4 || dst.size != 4) return null
        val a = Array(8) { DoubleArray(9) }
        for (i in 0 until 4) {
            val (x, y) = src[i]
            val (u, v) = dst[i]
            val r0 = i * 2
            a[r0][0] = x; a[r0][1] = y; a[r0][2] = 1.0
            a[r0][6] = -u * x; a[r0][7] = -u * y; a[r0][8] = u
            val r1 = r0 + 1
            a[r1][3] = x; a[r1][4] = y; a[r1][5] = 1.0
            a[r1][6] = -v * x; a[r1][7] = -v * y; a[r1][8] = v
        }

        // Gaussian elimination with partial pivoting
        for (col in 0 until 8) {
            var pivotRow = col
            var maxVal = abs(a[col][col])
            for (r in col + 1 until 8) {
                val v = abs(a[r][col])
                if (v > maxVal) {
                    maxVal = v
                    pivotRow = r
                }
            }
            if (maxVal < 1e-12) return null
            if (pivotRow != col) {
                val tmp = a[col]
                a[col] = a[pivotRow]
                a[pivotRow] = tmp
            }
            val pivot = a[col][col]
            for (j in col until 9) a[col][j] /= pivot
            for (r in 0 until 8) {
                if (r == col) continue
                val factor = a[r][col]
                if (abs(factor) < 1e-15) continue
                for (j in col until 9) {
                    a[r][j] -= factor * a[col][j]
                }
            }
        }
        val h = DoubleArray(9)
        for (i in 0 until 8) {
            if (!a[i][8].isFinite()) return null
            h[i] = a[i][8]
        }
        h[8] = 1.0
        return h
    }

    fun computeTargetDimensions(
        srcWidth: Int,
        srcHeight: Int,
        quad: ScanQuad,
        maxEdge: Int = 1800
    ): Pair<Int, Int> {
        val sw = max(1, srcWidth).toDouble()
        val sh = max(1, srcHeight).toDouble()
        val tlX = quad.tl.x.coerceIn(0f, 1f) * sw
        val tlY = quad.tl.y.coerceIn(0f, 1f) * sh
        val trX = quad.tr.x.coerceIn(0f, 1f) * sw
        val trY = quad.tr.y.coerceIn(0f, 1f) * sh
        val brX = quad.br.x.coerceIn(0f, 1f) * sw
        val brY = quad.br.y.coerceIn(0f, 1f) * sh
        val blX = quad.bl.x.coerceIn(0f, 1f) * sw
        val blY = quad.bl.y.coerceIn(0f, 1f) * sh

        val topW = hypot(trX - tlX, trY - tlY)
        val botW = hypot(brX - blX, brY - blY)
        val leftH = hypot(blX - tlX, blY - tlY)
        val rightH = hypot(brX - trX, brY - trY)

        val rawW = max(topW, botW).coerceAtLeast(16.0)
        val rawH = max(leftH, rightH).coerceAtLeast(16.0)
        val cap = maxEdge.coerceAtLeast(32).toDouble()
        val scale = min(1.0, cap / max(rawW, rawH))
        val outW = (rawW * scale).roundToInt().coerceAtLeast(2)
        val outH = (rawH * scale).roundToInt().coerceAtLeast(2)
        return outW to outH
    }

    fun perspectiveWarpRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        quad: ScanQuad,
        outWidth: Int,
        outHeight: Int
    ): ByteArray {
        if (width <= 0 || height <= 0 || outWidth <= 0 || outHeight <= 0 || rgba.size < width * height * 4) {
            return ByteArray(max(0, outWidth) * max(0, outHeight) * 4)
        }
        val maxSrcX = (width - 1).toDouble()
        val maxSrcY = (height - 1).toDouble()
        val maxDstX = max(1, outWidth - 1).toDouble()
        val maxDstY = max(1, outHeight - 1).toDouble()

        val dstPts = listOf(
            0.0 to 0.0,
            maxDstX to 0.0,
            maxDstX to maxDstY,
            0.0 to maxDstY
        )
        val srcPts = listOf(
            quad.tl.x.coerceIn(0f, 1f) * maxSrcX to quad.tl.y.coerceIn(0f, 1f) * maxSrcY,
            quad.tr.x.coerceIn(0f, 1f) * maxSrcX to quad.tr.y.coerceIn(0f, 1f) * maxSrcY,
            quad.br.x.coerceIn(0f, 1f) * maxSrcX to quad.br.y.coerceIn(0f, 1f) * maxSrcY,
            quad.bl.x.coerceIn(0f, 1f) * maxSrcX to quad.bl.y.coerceIn(0f, 1f) * maxSrcY
        )
        val invH = solveHomography3x3(dstPts, srcPts)
        val out = ByteArray(outWidth * outHeight * 4)

        val h0 = invH?.get(0) ?: (maxSrcX / maxDstX)
        val h1 = invH?.get(1) ?: 0.0
        val h2 = invH?.get(2) ?: 0.0
        val h3 = invH?.get(3) ?: 0.0
        val h4 = invH?.get(4) ?: (maxSrcY / maxDstY)
        val h5 = invH?.get(5) ?: 0.0
        val h6 = invH?.get(6) ?: 0.0
        val h7 = invH?.get(7) ?: 0.0
        val h8 = invH?.get(8) ?: 1.0

        var dstOff = 0
        for (oy in 0 until outHeight) {
            val dy = oy.toDouble()
            val rowNumX = h1 * dy + h2
            val rowNumY = h4 * dy + h5
            val rowDen = h7 * dy + h8
            for (ox in 0 until outWidth) {
                val dx = ox.toDouble()
                val denom = h6 * dx + rowDen
                if (abs(denom) < 1e-9) {
                    out[dstOff++] = 255.toByte()
                    out[dstOff++] = 255.toByte()
                    out[dstOff++] = 255.toByte()
                    out[dstOff++] = 255.toByte()
                    continue
                }
                val sx = ((h0 * dx + rowNumX) / denom).coerceIn(0.0, maxSrcX)
                val sy = ((h3 * dx + rowNumY) / denom).coerceIn(0.0, maxSrcY)
                val x0 = floor(sx).toInt().coerceIn(0, width - 1)
                val y0 = floor(sy).toInt().coerceIn(0, height - 1)
                val x1 = min(width - 1, x0 + 1)
                val y1 = min(height - 1, y0 + 1)
                val fx = sx - x0
                val fy = sy - y0
                val w00 = (1.0 - fx) * (1.0 - fy)
                val w10 = fx * (1.0 - fy)
                val w01 = (1.0 - fx) * fy
                val w11 = fx * fy

                val o00 = (y0 * width + x0) * 4
                val o10 = (y0 * width + x1) * 4
                val o01 = (y1 * width + x0) * 4
                val o11 = (y1 * width + x1) * 4

                for (c in 0 until 4) {
                    val v = (rgba[o00 + c].toInt() and 0xFF) * w00 +
                        (rgba[o10 + c].toInt() and 0xFF) * w10 +
                        (rgba[o01 + c].toInt() and 0xFF) * w01 +
                        (rgba[o11 + c].toInt() and 0xFF) * w11
                    out[dstOff++] = v.roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return out
    }

    // ------------------------------------------------------------------------
    // 3. Eight Genuine Pixel-Level Document Enhancement Filters
    // ------------------------------------------------------------------------
    private fun buildIntegral(values: IntArray, width: Int, height: Int): LongArray {
        val stride = width + 1
        val sat = LongArray((height + 1) * stride)
        for (y in 0 until height) {
            var rowSum = 0L
            val srcRow = y * width
            val prevRow = y * stride
            val curRow = (y + 1) * stride
            for (x in 0 until width) {
                rowSum += values[srcRow + x]
                sat[curRow + x + 1] = sat[prevRow + x + 1] + rowSum
            }
        }
        return sat
    }

    private fun boxMean(sat: LongArray, width: Int, height: Int, x: Int, y: Int, radius: Int): Float {
        val x0 = max(0, x - radius)
        val y0 = max(0, y - radius)
        val x1 = min(width - 1, x + radius)
        val y1 = min(height - 1, y + radius)
        val stride = width + 1
        val sum = sat[(y1 + 1) * stride + (x1 + 1)] -
            sat[y0 * stride + (x1 + 1)] -
            sat[(y1 + 1) * stride + x0] +
            sat[y0 * stride + x0]
        val area = ((x1 - x0 + 1) * (y1 - y0 + 1)).coerceAtLeast(1)
        return sum.toFloat() / area.toFloat()
    }

    /** Estimates smooth local paper background illumination via a coarse high-percentile grid. */
    private fun estimatePaperIlluminationGrid(
        luma: IntArray,
        width: Int,
        height: Int,
        gridCols: Int,
        gridRows: Int,
        percentile: Float = 0.85f
    ): FloatArray {
        val gw = gridCols.coerceIn(2, max(2, width))
        val gh = gridRows.coerceIn(2, max(2, height))
        val grid = FloatArray(gw * gh)
        val hist = IntArray(256)
        for (gy in 0 until gh) {
            val y0 = (gy * height) / gh
            val y1 = max(y0 + 1, ((gy + 1) * height) / gh)
            for (gx in 0 until gw) {
                val x0 = (gx * width) / gw
                val x1 = max(x0 + 1, ((gx + 1) * width) / gw)
                hist.fill(0)
                var cnt = 0
                val stepY = max(1, (y1 - y0) / 24)
                val stepX = max(1, (x1 - x0) / 24)
                var yy = y0
                while (yy < y1) {
                    val row = yy * width
                    var xx = x0
                    while (xx < x1) {
                        hist[luma[row + xx].coerceIn(0, 255)]++
                        cnt++
                        xx += stepX
                    }
                    yy += stepY
                }
                val target = max(1, (cnt * percentile).roundToInt())
                var acc = 0
                var picked = 235
                for (v in 0..255) {
                    acc += hist[v]
                    if (acc >= target) {
                        picked = v
                        break
                    }
                }
                grid[gy * gw + gx] = max(36f, picked.toFloat())
            }
        }

        // Smooth 3x3 grid pass to prevent block seams
        val smoothed = FloatArray(gw * gh)
        for (gy in 0 until gh) {
            for (gx in 0 until gw) {
                var sum = 0f
                var n = 0
                for (dy in -1..1) {
                    val ny = (gy + dy).coerceIn(0, gh - 1)
                    for (dx in -1..1) {
                        val nx = (gx + dx).coerceIn(0, gw - 1)
                        sum += grid[ny * gw + nx]
                        n++
                    }
                }
                smoothed[gy * gw + gx] = sum / n
            }
        }

        // Bilinearly expand to full pixel map
        val bg = FloatArray(width * height)
        for (y in 0 until height) {
            val fy = ((y + 0.5f) / height) * gh - 0.5f
            val gy0 = floor(fy).toInt().coerceIn(0, gh - 1)
            val gy1 = min(gh - 1, gy0 + 1)
            val ty = (fy - gy0).coerceIn(0f, 1f)
            val row = y * width
            for (x in 0 until width) {
                val fx = ((x + 0.5f) / width) * gw - 0.5f
                val gx0 = floor(fx).toInt().coerceIn(0, gw - 1)
                val gx1 = min(gw - 1, gx0 + 1)
                val tx = (fx - gx0).coerceIn(0f, 1f)
                val v00 = smoothed[gy0 * gw + gx0]
                val v10 = smoothed[gy0 * gw + gx1]
                val v01 = smoothed[gy1 * gw + gx0]
                val v11 = smoothed[gy1 * gw + gx1]
                val top = v00 + (v10 - v00) * tx
                val bot = v01 + (v11 - v01) * tx
                bg[row + x] = top + (bot - top) * ty
            }
        }
        return bg
    }

    fun applyScanEnhanceFilterRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        filter: ScanEnhanceFilter
    ): ByteArray {
        val total = width * height
        if (width <= 0 || height <= 0 || rgba.size < total * 4) return rgba.copyOf()
        if (filter == ScanEnhanceFilter.ORIGINAL) return rgba.copyOf()

        val luma = IntArray(total)
        for (i in 0 until total) {
            val o = i * 4
            val r = rgba[o].toInt() and 0xFF
            val g = rgba[o + 1].toInt() and 0xFF
            val b = rgba[o + 2].toInt() and 0xFF
            luma[i] = ((r * 77 + g * 150 + b * 29) ushr 8).coerceIn(0, 255)
        }

        val out = ByteArray(total * 4)

        when (filter) {
            ScanEnhanceFilter.ORIGINAL -> return rgba.copyOf()

            ScanEnhanceFilter.AUTO_MAGIC -> {
                // Auto-levels stretch (2nd..98th percentile) + mild saturation + unsharp mask
                val hist = IntArray(256)
                for (v in luma) hist[v]++
                val loTarget = max(1, (total * 0.02).roundToInt())
                val hiTarget = max(1, (total * 0.98).roundToInt())
                var acc = 0
                var lo = 0
                var hi = 255
                for (v in 0..255) {
                    acc += hist[v]
                    if (acc >= loTarget) { lo = v; break }
                }
                acc = 0
                for (v in 0..255) {
                    acc += hist[v]
                    if (acc >= hiTarget) { hi = v; break }
                }
                val span = max(24, hi - lo).toFloat()
                val sat = buildIntegral(luma, width, height)
                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]

                        val localBlur = boxMean(sat, width, height, x, y, 1)
                        val sharpDelta = (luma[idx] - localBlur) * 0.6f

                        var nr = ((r - lo) * 255f / span) * 1.03f + 4f + sharpDelta
                        var ng = ((g - lo) * 255f / span) * 1.03f + 4f + sharpDelta
                        var nb = ((b - lo) * 255f / span) * 1.03f + 4f + sharpDelta
                        val avg = (nr + ng + nb) / 3f
                        nr = avg + (nr - avg) * 1.12f
                        ng = avg + (ng - avg) * 1.12f
                        nb = avg + (nb - avg) * 1.12f

                        out[o] = nr.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 1] = ng.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 2] = nb.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 3] = a
                    }
                }
            }

            ScanEnhanceFilter.DOCUMENT_WHITEN -> {
                // Local paper illumination removal + pure white background snap + crisp ink deepening
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.86f)
                val sat = buildIntegral(luma, width, height)
                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]
                        val bgEst = max(42f, bg[idx])
                        val gain = 255f / bgEst
                        val sharp = (luma[idx] - boxMean(sat, width, height, x, y, 1)) * 0.45f

                        var nr = r * gain + sharp
                        var ng = g * gain + sharp
                        var nb = b * gain + sharp
                        val nl = 0.299f * nr + 0.587f * ng + 0.114f * nb
                        val chroma = maxOf(nr, ng, nb) - minOf(nr, ng, nb)
                        if (nl > 214f && chroma < 38f) {
                            val t = ((nl - 214f) / 28f).coerceIn(0f, 1f)
                            nr += (255f - nr) * t
                            ng += (255f - ng) * t
                            nb += (255f - nb) * t
                        } else if (nl < 155f) {
                            val darken = 0.86f
                            nr *= darken; ng *= darken; nb *= darken
                        }
                        out[o] = nr.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 1] = ng.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 2] = nb.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 3] = a
                    }
                }
            }

            ScanEnhanceFilter.BW_CRISP -> {
                // Adaptive Bradley-Roth local thresholding with crisp anti-aliased ink edges
                val sat = buildIntegral(luma, width, height)
                val radius = max(6, min(width, height) / 22).coerceAtMost(36)
                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val a = rgba[o + 3]
                        val lv = luma[idx].toFloat()
                        val mean = boxMean(sat, width, height, x, y, radius)
                        val diff = mean - lv
                        val thresh = max(11f, mean * 0.12f)
                        val outVal = when {
                            lv < 55f -> 0
                            diff >= thresh + 6f -> 0
                            diff <= thresh - 6f && lv >= 90f -> 255
                            else -> {
                                val t = ((diff - (thresh - 6f)) / 12f).coerceIn(0f, 1f)
                                ((1f - t) * 255f).roundToInt().coerceIn(0, 255)
                            }
                        }
                        val bVal = outVal.toByte()
                        out[o] = bVal; out[o + 1] = bVal; out[o + 2] = bVal; out[o + 3] = a
                    }
                }
            }

            ScanEnhanceFilter.GRAYSCALE_PRINT -> {
                // Illumination-normalized ink-saving print grayscale (pure white paper = zero toner)
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.85f)
                for (i in 0 until total) {
                    val o = i * 4
                    val a = rgba[o + 3]
                    val norm = (luma[i] * 255f / max(40f, bg[i])).coerceIn(0f, 255f)
                    val mapped = when {
                        norm >= 210f -> 255
                        norm <= 48f -> (norm * 0.72f).roundToInt()
                        else -> {
                            val t = (norm - 48f) / (210f - 48f)
                            (34f + t * t * 221f).roundToInt().coerceIn(0, 255)
                        }
                    }
                    val gv = mapped.toByte()
                    out[o] = gv; out[o + 1] = gv; out[o + 2] = gv; out[o + 3] = a
                }
            }

            ScanEnhanceFilter.REMOVE_HANDWRITING -> {
                // Suppress colored handwritten pen marks (blue/red/purple/green ink) while preserving black printed text
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.86f)
                val inkMask = BooleanArray(total)
                for (i in 0 until total) {
                    val o = i * 4
                    val r = rgba[o].toInt() and 0xFF
                    val g = rgba[o + 1].toInt() and 0xFF
                    val b = rgba[o + 2].toInt() and 0xFF
                    val maxC = maxOf(r, g, b)
                    val minC = minOf(r, g, b)
                    val chroma = maxC - minC
                    val satRatio = if (maxC > 0) chroma.toFloat() / maxC.toFloat() else 0f

                    val isBluePen = b - r >= 20 && b - g >= 6 && chroma >= 22
                    val isRedPen = r - g >= 22 && r - b >= 22 && chroma >= 24
                    val isPurplePen = r - g >= 16 && b - g >= 16 && chroma >= 22
                    val isGreenPen = g - r >= 20 && g - b >= 20 && chroma >= 24
                    val isStrongColor = chroma >= 34 && satRatio >= 0.22f
                    inkMask[i] = isBluePen || isRedPen || isPurplePen || isGreenPen || isStrongColor
                }

                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]

                        val chroma = maxOf(r, g, b) - minOf(r, g, b)
                        var nearColoredInk = false
                        if (!inkMask[idx] && chroma >= 12) {
                            loop@ for (dy in -1..1) {
                                val ny = y + dy
                                if (ny !in 0 until height) continue
                                for (dx in -1..1) {
                                    val nx = x + dx
                                    if (nx !in 0 until width) continue
                                    if (inkMask[ny * width + nx]) {
                                        nearColoredInk = true
                                        break@loop
                                    }
                                }
                            }
                        }

                        if (inkMask[idx] || nearColoredInk) {
                            // Erase handwritten ink cleanly to white paper
                            out[o] = 255.toByte()
                            out[o + 1] = 255.toByte()
                            out[o + 2] = 255.toByte()
                            out[o + 3] = a
                        } else {
                            // Keep neutral printed text crisp on whitened paper
                            val norm = (luma[idx] * 255f / max(40f, bg[idx])).coerceIn(0f, 255f)
                            val clean = when {
                                norm >= 205f -> 255
                                norm <= 115f -> (norm * 0.76f).roundToInt().coerceIn(0, 255)
                                else -> {
                                    val t = (norm - 115f) / 90f
                                    (87f + t * 168f).roundToInt().coerceIn(0, 255)
                                }
                            }.toByte()
                            out[o] = clean; out[o + 1] = clean; out[o + 2] = clean; out[o + 3] = a
                        }
                    }
                }
            }

            ScanEnhanceFilter.ERASE_BLUE_RED_INK -> {
                // Detect chromatic blue/cyan/red/purple/green handwritten strokes (chroma > 28)
                // and erase to clean paper white while keeping neutral black printed text razor sharp
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.86f)
                val inkMask = BooleanArray(total)
                for (i in 0 until total) {
                    val o = i * 4
                    val r = rgba[o].toInt() and 0xFF
                    val g = rgba[o + 1].toInt() and 0xFF
                    val b = rgba[o + 2].toInt() and 0xFF
                    val maxC = maxOf(r, g, b)
                    val minC = minOf(r, g, b)
                    val chroma = maxC - minC
                    val satRatio = if (maxC > 0) chroma.toFloat() / maxC.toFloat() else 0f
                    val isBlueCyan = (b - r >= 18 && b >= g - 12) || (g - r >= 22 && b - r >= 18)
                    val isRedMagenta = r - g >= 22 && r - b >= 20
                    val isPurple = r - g >= 16 && b - g >= 16
                    val isStrongChroma = chroma > 28 && satRatio >= 0.18f
                    inkMask[i] = chroma > 22 && (isBlueCyan || isRedMagenta || isPurple || isStrongChroma)
                }

                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]
                        val chroma = maxOf(r, g, b) - minOf(r, g, b)
                        var nearInk = false
                        if (!inkMask[idx] && chroma >= 12 && luma[idx] > 68) {
                            halo@ for (dy in -1..1) {
                                val ny = y + dy
                                if (ny !in 0 until height) continue
                                for (dx in -1..1) {
                                    val nx = x + dx
                                    if (nx !in 0 until width) continue
                                    if (inkMask[ny * width + nx]) {
                                        nearInk = true
                                        break@halo
                                    }
                                }
                            }
                        }
                        if (inkMask[idx] || nearInk) {
                            out[o] = 255.toByte()
                            out[o + 1] = 255.toByte()
                            out[o + 2] = 255.toByte()
                            out[o + 3] = a
                        } else {
                            val ratio = (luma[idx].toFloat() / max(36f, bg[idx])).coerceIn(0f, 1.5f)
                            val clean = when {
                                ratio >= 0.82f -> 255
                                ratio <= 0.45f -> (ratio * 90f).roundToInt().coerceIn(0, 255)
                                else -> {
                                    val t = ((ratio - 0.45f) / 0.37f).coerceIn(0f, 1f)
                                    (40f + t * t * 215f).roundToInt().coerceIn(0, 255)
                                }
                            }.toByte()
                            out[o] = clean; out[o + 1] = clean; out[o + 2] = clean; out[o + 3] = a
                        }
                    }
                }
            }

            ScanEnhanceFilter.ERASE_HANDWRITING -> {
                // Full exam handwriting eraser: removes BOTH colored pen strokes AND lower-density
                // gray pencil marks via adaptive local background lifting while preserving dark print
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.86f)
                val inkMask = BooleanArray(total)
                for (i in 0 until total) {
                    val o = i * 4
                    val r = rgba[o].toInt() and 0xFF
                    val g = rgba[o + 1].toInt() and 0xFF
                    val b = rgba[o + 2].toInt() and 0xFF
                    val maxC = maxOf(r, g, b)
                    val minC = minOf(r, g, b)
                    val chroma = maxC - minC
                    val satRatio = if (maxC > 0) chroma.toFloat() / maxC.toFloat() else 0f
                    val isBlueCyan = (b - r >= 18 && b >= g - 12) || (g - r >= 22 && b - r >= 18)
                    val isRedMagenta = r - g >= 22 && r - b >= 20
                    val isPurple = r - g >= 16 && b - g >= 16
                    val isStrongChroma = chroma > 28 && satRatio >= 0.18f
                    inkMask[i] = chroma > 22 && (isBlueCyan || isRedMagenta || isPurple || isStrongChroma)
                }

                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]
                        val chroma = maxOf(r, g, b) - minOf(r, g, b)
                        var nearInk = false
                        if (!inkMask[idx] && chroma >= 12 && luma[idx] > 68) {
                            halo@ for (dy in -1..1) {
                                val ny = y + dy
                                if (ny !in 0 until height) continue
                                for (dx in -1..1) {
                                    val nx = x + dx
                                    if (nx !in 0 until width) continue
                                    if (inkMask[ny * width + nx]) {
                                        nearInk = true
                                        break@halo
                                    }
                                }
                            }
                        }
                        if (inkMask[idx] || nearInk) {
                            out[o] = 255.toByte()
                            out[o + 1] = 255.toByte()
                            out[o + 2] = 255.toByte()
                            out[o + 3] = a
                        } else {
                            val ratio = (luma[idx].toFloat() / max(36f, bg[idx])).coerceIn(0f, 1.5f)
                            val clean = when {
                                // Lift pencil/lighter handwriting strokes cleanly to paper white
                                ratio >= 0.58f -> 255
                                ratio <= 0.42f -> ((ratio / 0.42f) * 32f).roundToInt().coerceIn(0, 255)
                                else -> {
                                    val t = ((ratio - 0.42f) / 0.16f).coerceIn(0f, 1f)
                                    (32f + t * t * 223f).roundToInt().coerceIn(0, 255)
                                }
                            }.toByte()
                            out[o] = clean; out[o + 1] = clean; out[o + 2] = clean; out[o + 3] = a
                        }
                    }
                }
            }

            ScanEnhanceFilter.BOOK_CURVE_CLEAN -> {
                // Fine-grid spine-shadow & glare flattening + faint watermark/texture suppression
                val bg = estimatePaperIlluminationGrid(luma, width, height, 16, 16, 0.88f)
                val sat = buildIntegral(luma, width, height)
                val localR = max(5, min(width, height) / 36).coerceAtMost(20)
                for (y in 0 until height) {
                    val row = y * width
                    for (x in 0 until width) {
                        val idx = row + x
                        val o = idx * 4
                        val r = rgba[o].toInt() and 0xFF
                        val g = rgba[o + 1].toInt() and 0xFF
                        val b = rgba[o + 2].toInt() and 0xFF
                        val a = rgba[o + 3]
                        val bgEst = max(36f, bg[idx] * 0.7f + boxMean(sat, width, height, x, y, localR) * 0.3f)
                        val gain = 255f / bgEst
                        var nr = r * gain
                        var ng = g * gain
                        var nb = b * gain
                        val nl = 0.299f * nr + 0.587f * ng + 0.114f * nb
                        val chroma = maxOf(nr, ng, nb) - minOf(nr, ng, nb)
                        // Suppress light paper texture & glare bands
                        if (nl > 202f && chroma < 32f) {
                            nr = 255f; ng = 255f; nb = 255f
                        } else if (nl < 165f) {
                            val boost = (nl - 128f) * 1.18f + 118f
                            val scale = if (nl > 1f) (boost / nl).coerceIn(0.65f, 1.1f) else 1f
                            nr *= scale; ng *= scale; nb *= scale
                        }
                        out[o] = nr.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 1] = ng.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 2] = nb.roundToInt().coerceIn(0, 255).toByte()
                        out[o + 3] = a
                    }
                }
            }

            ScanEnhanceFilter.INVOICE_RED_KEEP -> {
                // Preserve vivid crimson red official stamps & invoice grids while whitening paper & sharpening black text
                val bg = estimatePaperIlluminationGrid(luma, width, height, 10, 12, 0.86f)
                for (i in 0 until total) {
                    val o = i * 4
                    val r = rgba[o].toInt() and 0xFF
                    val g = rgba[o + 1].toInt() and 0xFF
                    val b = rgba[o + 2].toInt() and 0xFF
                    val a = rgba[o + 3]

                    val redLead = r - max(g, b)
                    val isStrongRed = r >= 92 && r - g >= 24 && r - b >= 24
                    val isSoftRed = r >= 115 && redLead >= 16 && (r - g >= 16) && (r - b >= 14)

                    if (isStrongRed || isSoftRed) {
                        val boostR = min(255, (r * 1.08f + 10f).roundToInt())
                        val cleanG = (g * 0.78f).roundToInt().coerceIn(0, 210)
                        val cleanB = (b * 0.78f).roundToInt().coerceIn(0, 210)
                        out[o] = boostR.toByte()
                        out[o + 1] = cleanG.toByte()
                        out[o + 2] = cleanB.toByte()
                        out[o + 3] = a
                    } else {
                        val norm = (luma[i] * 255f / max(40f, bg[i])).coerceIn(0f, 255f)
                        val mapped = when {
                            norm >= 204f -> 255
                            norm <= 108f -> (norm * 0.74f).roundToInt().coerceIn(0, 255)
                            else -> {
                                val t = (norm - 108f) / 96f
                                (80f + t * 175f).roundToInt().coerceIn(0, 255)
                            }
                        }.toByte()
                        out[o] = mapped; out[o + 1] = mapped; out[o + 2] = mapped; out[o + 3] = a
                    }
                }
            }
        }
        return out
    }

    // ------------------------------------------------------------------------
    // 4. Paragraph Reconstruction, CJK Formatting, 2D Table & Structured Fields
    // ------------------------------------------------------------------------
    private fun isHanziOrKana(c: Char): Boolean {
        val code = c.code
        return code in 0x4E00..0x9FFF ||
            code in 0x3400..0x4DBF ||
            code in 0x3040..0x30FF ||
            code in 0xAC00..0xD7AF
    }

    private fun isCjkChar(c: Char): Boolean {
        val code = c.code
        return isHanziOrKana(c) || code in 0x3000..0x303F || code in 0xFF00..0xFFEF
    }

    private fun isAsciiWordChar(c: Char): Boolean =
        c in 'A'..'Z' || c in 'a'..'z' || c in '0'..'9'

    private data class ClusteredRow(
        var avgY: Float,
        var avgH: Float,
        var minTop: Float,
        var maxBottom: Float,
        val boxes: MutableList<OcrLineBox>
    )

    private fun clusterVisualRows(lines: List<OcrLineBox>): List<ClusteredRow> {
        val valid = lines.filter { it.text.isNotBlank() }
            .sortedWith(compareBy<OcrLineBox> { (it.top + it.bottom) * 0.5f }.thenBy { it.left })
        val rows = mutableListOf<ClusteredRow>()
        for (box in valid) {
            val h = max(8f, box.bottom - box.top)
            val cy = (box.top + box.bottom) * 0.5f
            val match = rows.filter { abs(cy - it.avgY) <= max(6f, min(it.avgH, h) * 0.58f) }
                .minByOrNull { abs(cy - it.avgY) }
            if (match != null) {
                val n = match.boxes.size
                match.avgY = (match.avgY * n + cy) / (n + 1)
                match.avgH = (match.avgH * n + h) / (n + 1)
                match.minTop = min(match.minTop, box.top)
                match.maxBottom = max(match.maxBottom, box.bottom)
                match.boxes.add(box)
            } else {
                rows.add(ClusteredRow(cy, h, box.top, box.bottom, mutableListOf(box)))
            }
        }
        rows.sortBy { it.avgY }
        rows.forEach { r -> r.boxes.sortBy { it.left } }
        return rows
    }

    private val LIST_OR_HEADING_PREFIX_RE = Regex(
        """^(?:第[一二三四五六七八九十百千0-9]+[章节条条款项篇]|(?:\d+|[一二三四五六七八九十]+)[.、)）]\s*|[-•·*]\s+|【|#+ )"""
    )

    /**
     * Detects 2-column academic/newspaper layout where body lines partition cleanly into
     * Left and Right prose columns separated by a central vertical whitespace gutter.
     */
    fun detectTwoColumnLayout(lines: List<OcrLineBox>): Boolean {
        val valid = lines.filter { it.text.trim().length >= 4 && it.right > it.left }
        if (valid.size < 6) return false
        val minL = valid.minOf { it.left }
        val maxR = valid.maxOf { it.right }
        val pageSpan = maxR - minL
        if (pageSpan < 120f) return false

        // Search central gutter split X in 42%..58% of page width
        for (pct in 42..58 step 2) {
            val splitX = minL + pageSpan * (pct / 100f)
            val leftCol = valid.filter { it.right <= splitX + pageSpan * 0.02f }
            val rightCol = valid.filter { it.left >= splitX - pageSpan * 0.02f }
            val spanning = valid.filter { it.left < splitX - pageSpan * 0.04f && it.right > splitX + pageSpan * 0.04f }

            val wideLeft = leftCol.count { (it.right - it.left) >= pageSpan * 0.25f }
            val wideRight = rightCol.count { (it.right - it.left) >= pageSpan * 0.25f }
            // Allow at most 2 full-width title/header boxes at top while body is strictly 2-column prose
            if (wideLeft >= 3 && wideRight >= 3 && spanning.size <= max(2, valid.size / 7)) {
                val minTopBody = min(
                    leftCol.minOfOrNull { it.top } ?: Float.MAX_VALUE,
                    rightCol.minOfOrNull { it.top } ?: Float.MAX_VALUE
                )
                val maxBotBody = max(
                    leftCol.maxOfOrNull { it.bottom } ?: 0f,
                    rightCol.maxOfOrNull { it.bottom } ?: 0f
                )
                val overlapV = min(
                    leftCol.maxOf { it.bottom },
                    rightCol.maxOf { it.bottom }
                ) - max(
                    leftCol.minOf { it.top },
                    rightCol.minOf { it.top }
                )
                if (overlapV > (maxBotBody - minTopBody) * 0.45f) {
                    return true
                }
            }
        }
        return false
    }

    fun reconstructParagraphs(lines: List<OcrLineBox>): String {
        if (lines.isEmpty()) return ""
        if (detectTwoColumnLayout(lines)) {
            val valid = lines.filter { it.text.isNotBlank() }
            val minL = valid.minOf { it.left }
            val maxR = valid.maxOf { it.right }
            val pageSpan = max(1f, maxR - minL)
            val midX = minL + pageSpan * 0.5f
            val topSpanning = valid.filter { it.left < midX - pageSpan * 0.08f && it.right > midX + pageSpan * 0.08f }
                .sortedBy { it.top }
            val leftCol = valid.filter { it !in topSpanning && (it.left + it.right) * 0.5f < midX }
            val rightCol = valid.filter { it !in topSpanning && (it.left + it.right) * 0.5f >= midX }
            val parts = listOfNotNull(
                reconstructSingleColumnParagraphs(topSpanning).takeIf { it.isNotBlank() },
                reconstructSingleColumnParagraphs(leftCol).takeIf { it.isNotBlank() },
                reconstructSingleColumnParagraphs(rightCol).takeIf { it.isNotBlank() }
            )
            if (parts.isNotEmpty()) return parts.joinToString("\n")
        }
        return reconstructSingleColumnParagraphs(lines)
    }

    private fun reconstructSingleColumnParagraphs(lines: List<OcrLineBox>): String {
        val rows = clusterVisualRows(lines)
        if (rows.isEmpty()) return ""

        val heights = rows.map { it.avgH }.sorted()
        val medH = heights[heights.size / 2].coerceAtLeast(10f)
        val minLeft = rows.minOf { it.boxes.first().left }
        val maxRight = rows.maxOf { it.boxes.last().right }
        val pageSpan = max(1f, maxRight - minLeft)

        val rowTexts = rows.map { row ->
            val sb = StringBuilder()
            for (i in row.boxes.indices) {
                val cur = row.boxes[i]
                val txt = cur.text.trim()
                if (txt.isEmpty()) continue
                if (sb.isNotEmpty()) {
                    val prev = row.boxes[i - 1]
                    val gap = cur.left - prev.right
                    val lastCh = sb.last()
                    val firstCh = txt.first()
                    when {
                        gap > medH * 1.3f -> sb.append("  ")
                        isCjkChar(lastCh) && isCjkChar(firstCh) && gap < medH * 0.65f -> Unit
                        else -> sb.append(' ')
                    }
                }
                sb.append(txt)
            }
            sb.toString()
        }

        val out = StringBuilder()
        for (i in rows.indices) {
            val text = rowTexts[i]
            if (text.isEmpty()) continue
            if (out.isEmpty()) {
                out.append(text)
                continue
            }
            val prevRow = rows[i - 1]
            val curRow = rows[i]
            val prevText = rowTexts[i - 1]
            val vGap = curRow.minTop - prevRow.maxBottom
            val isLargeGap = vGap > medH * 0.72f
            val isIndented = (curRow.boxes.first().left - minLeft) > medH * 1.25f
            val prevShortLine = pageSpan > medH * 6f && (maxRight - prevRow.boxes.last().right) > medH * 1.8f
            val prevEndsSentence = prevText.isNotEmpty() && prevText.last() in "。！？；：.!?;:"
            val startsListOrHeading = LIST_OR_HEADING_PREFIX_RE.containsMatchIn(text)

            val shouldBreak = isLargeGap ||
                isIndented ||
                startsListOrHeading ||
                (prevEndsSentence && prevShortLine)

            if (shouldBreak) {
                out.append('\n').append(text)
            } else {
                val prevCh = out.last()
                val nextCh = text.first()
                if (prevCh == '-' && nextCh.isLetter()) {
                    // De-hyphenate wrapped English words
                    out.deleteCharAt(out.length - 1)
                } else if (!(isCjkChar(prevCh) && isCjkChar(nextCh))) {
                    out.append(' ')
                }
                out.append(text)
            }
        }
        return out.toString().trim()
    }

    fun cleanAndFormatOcrText(
        raw: String,
        addCjkSpacing: Boolean = true,
        normalizePunctuation: Boolean = true,
        removeBlankLines: Boolean = true
    ): String {
        if (raw.isEmpty()) return ""
        val normalizedNewlines = raw.replace("\r\n", "\n").replace('\r', '\n')
        val rawLines = normalizedNewlines.split('\n')
        val processedLines = mutableListOf<String>()

        for (line in rawLines) {
            var work = line.trim()
            if (work.isEmpty()) {
                if (!removeBlankLines) processedLines.add("")
                continue
            }
            // Collapse runs of horizontal spaces (keep single space)
            work = work.replace(Regex("""[ \t\u00A0]+"""), " ")
            // Remove erroneous OCR spaces between two CJK characters
            val noCjkSpace = StringBuilder(work.length)
            for (i in work.indices) {
                val c = work[i]
                if (c == ' ' && noCjkSpace.isNotEmpty() && i + 1 < work.length &&
                    isHanziOrKana(noCjkSpace.last()) && isHanziOrKana(work[i + 1])
                ) {
                    continue
                }
                noCjkSpace.append(c)
            }
            work = noCjkSpace.toString()

            if (normalizePunctuation) {
                val puncSb = StringBuilder(work.length)
                for (i in work.indices) {
                    val c = work[i]
                    var pIdx = i - 1
                    while (pIdx >= 0 && work[pIdx] == ' ') pIdx--
                    var nIdx = i + 1
                    while (nIdx < work.length && work[nIdx] == ' ') nIdx++
                    val prevNonSpace = if (pIdx >= 0) work[pIdx] else null
                    val nextNonSpace = if (nIdx < work.length) work[nIdx] else null
                    val prevIsHanzi = prevNonSpace != null && isHanziOrKana(prevNonSpace)
                    val nextIsHanzi = nextNonSpace != null && isHanziOrKana(nextNonSpace)
                    val nextChar = if (i + 1 < work.length) work[i + 1] else '\u0000'
                    val betweenDigits = (prevNonSpace != null && prevNonSpace in '0'..'9') &&
                        (nextNonSpace != null && nextNonSpace in '0'..'9')
                    val mapped = when (c) {
                        ',' -> if (!betweenDigits && (prevIsHanzi || nextIsHanzi)) '，' else c
                        ';' -> if (prevIsHanzi || nextIsHanzi) '；' else c
                        '!' -> if (prevIsHanzi || nextIsHanzi) '！' else c
                        '?' -> if (prevIsHanzi || nextIsHanzi) '？' else c
                        ':' -> if (prevIsHanzi && nextChar != '/') '：' else c
                        '(' -> if (prevIsHanzi || nextIsHanzi) '（' else c
                        ')' -> if (prevIsHanzi || nextIsHanzi) '）' else c
                        else -> c
                    }
                    puncSb.append(mapped)
                }
                work = puncSb.toString()
                    .replace(Regex("""\s*([，。；：！？（）])\s*"""), "$1")
            }

            if (addCjkSpacing) {
                val spaced = StringBuilder(work.length + 16)
                for (i in work.indices) {
                    val c = work[i]
                    if (spaced.isNotEmpty()) {
                        val prev = spaced.last()
                        val needSpace = (isHanziOrKana(prev) && isAsciiWordChar(c)) ||
                            (isAsciiWordChar(prev) && isHanziOrKana(c))
                        if (needSpace && prev != ' ') {
                            spaced.append(' ')
                        }
                    }
                    spaced.append(c)
                }
                work = spaced.toString()
            }

            processedLines.add(work)
        }
        return processedLines.joinToString("\n").trim()
    }

    private data class ColumnBucket(
        var minLeft: Float,
        var maxRight: Float,
        var centerSum: Float,
        var count: Int
    ) {
        val center: Float get() = centerSum / max(1, count)
    }

    fun reconstructTableFromBoxes(lines: List<OcrLineBox>): RecognizedTable? {
        val valid = lines.filter { it.text.isNotBlank() }
        if (valid.size < 3) return null

        // Separate normal-height cells from tall multi-row vertically merged cells before row clustering
        val heights = valid.map { max(6f, it.bottom - it.top) }.sorted()
        val medianH = heights[heights.size / 2].coerceAtLeast(10f)
        val tallBoxes = valid.filter { (it.bottom - it.top) > medianH * 1.75f }
        val baseBoxes = valid.filter { (it.bottom - it.top) <= medianH * 1.75f }.ifEmpty { valid }

        val rows = clusterVisualRows(baseBoxes)
        if (rows.size < 2) return null

        // Split any single-box rows that contain explicit tab or multi-space columns
        val expandedRows = rows.map { row ->
            if (row.boxes.size == 1) {
                val b = row.boxes[0]
                val parts = b.text.trim().split(Regex("""\t+| {2,}""")).map { it.trim() }.filter { it.isNotEmpty() }
                if (parts.size >= 2) {
                    val totalW = max(1f, b.right - b.left)
                    val segW = totalW / parts.size
                    parts.mapIndexed { idx, txt ->
                        OcrLineBox(txt, b.left + idx * segW, b.top, b.left + (idx + 1) * segW, b.bottom)
                    }
                } else {
                    row.boxes.toList()
                }
            } else {
                row.boxes.toList()
            }
        }

        val multiColRows = expandedRows.count { it.size >= 2 }
        if (multiColRows < 2) return null

        val avgH = rows.map { it.avgH }.average().toFloat().coerceAtLeast(10f)
        val colSnapTol = max(14f, avgH * 0.9f)
        val buckets = mutableListOf<ColumnBucket>()

        // Step 1: Establish column buckets ONLY from multi-column rows first so spanning banner headers don't merge columns!
        val denseRows = expandedRows.indices.filter { expandedRows[it].size >= 2 }
            .sortedByDescending { expandedRows[it].size }
        for (rIdx in denseRows) {
            val cells = expandedRows[rIdx]
            val usedBuckets = mutableSetOf<ColumnBucket>()
            for (cell in cells) {
                // Skip obvious wide multi-column header cells when seeding initial column widths
                if (buckets.size >= 2) {
                    val coveredExisting = buckets.count { b ->
                        val bSpan = max(1f, b.maxRight - b.minLeft)
                        val ov = min(cell.right, b.maxRight) - max(cell.left, b.minLeft)
                        ov >= bSpan * 0.45f || (cell.left <= b.center && cell.right >= b.center)
                    }
                    if (coveredExisting >= 2) continue
                }
                val cx = (cell.left + cell.right) * 0.5f
                var bestBucket: ColumnBucket? = null
                var bestDist = Float.MAX_VALUE
                for (b in buckets) {
                    if (b in usedBuckets) continue
                    val overlap = min(cell.right, b.maxRight) - max(cell.left, b.minLeft)
                    val leftDist = abs(cell.left - b.minLeft)
                    val centerDist = abs(cx - b.center)
                    val compatible = overlap > 0f || leftDist <= colSnapTol || centerDist <= colSnapTol
                    if (compatible) {
                        val score = if (overlap > 0f) -overlap else min(leftDist, centerDist)
                        if (score < bestDist) {
                            bestDist = score
                            bestBucket = b
                        }
                    }
                }
                val chosen = if (bestBucket != null) {
                    bestBucket.minLeft = min(bestBucket.minLeft, cell.left)
                    bestBucket.maxRight = max(bestBucket.maxRight, cell.right)
                    bestBucket.centerSum += cx
                    bestBucket.count++
                    bestBucket
                } else {
                    ColumnBucket(cell.left, cell.right, cx, 1).also { buckets.add(it) }
                }
                usedBuckets.add(chosen)
            }
        }

        // Also check if tall vertically-merged boxes define an additional leftmost/middle column bucket
        for (tall in tallBoxes) {
            val cx = (tall.left + tall.right) * 0.5f
            val matchesAny = buckets.any { b ->
                val ov = min(tall.right, b.maxRight) - max(tall.left, b.minLeft)
                ov > 0f || abs(cx - b.center) <= colSnapTol
            }
            if (!matchesAny) {
                buckets.add(ColumnBucket(tall.left, tall.right, cx, 1))
            }
        }

        if (buckets.size < 2) return null
        val orderedBuckets = buckets.sortedBy { it.center }
        val colCount = orderedBuckets.size

        fun resolveBucketSpan(box: OcrLineBox): IntRange {
            val covered = orderedBuckets.indices.filter { c ->
                val b = orderedBuckets[c]
                val bSpan = max(1f, b.maxRight - b.minLeft)
                val ov = min(box.right, b.maxRight) - max(box.left, b.minLeft)
                ov >= bSpan * 0.42f || (box.left <= b.center - 2f && box.right >= b.center + 2f)
            }
            if (covered.size >= 2) {
                return covered.first()..covered.last()
            }
            val cx = (box.left + box.right) * 0.5f
            val nearest = orderedBuckets.indices.minByOrNull { c ->
                val b = orderedBuckets[c]
                val ov = min(box.right, b.maxRight) - max(box.left, b.minLeft)
                if (ov > 0f) -ov else min(abs(box.left - b.minLeft), abs(cx - b.center))
            } ?: 0
            return nearest..nearest
        }

        val rawGrid = Array(expandedRows.size) { Array(colCount) { "" } }
        val rawMerges = mutableListOf<TableMergedRegion>()
        val occupied = Array(expandedRows.size) { BooleanArray(colCount) }

        // Place normal row cells & detect horizontal colSpan
        for (rIdx in expandedRows.indices) {
            for (cell in expandedRows[rIdx]) {
                val colRange = resolveBucketSpan(cell)
                val cStart = colRange.first
                val cSpan = colRange.last - colRange.first + 1
                val txt = cell.text.trim()
                rawGrid[rIdx][cStart] = if (rawGrid[rIdx][cStart].isEmpty()) txt else "${rawGrid[rIdx][cStart]} $txt"
                if (cSpan > 1 && (cStart..colRange.last).none { occupied[rIdx][it] }) {
                    rawMerges.add(TableMergedRegion(rIdx, cStart, rowSpan = 1, colSpan = cSpan))
                    for (cc in colRange) occupied[rIdx][cc] = true
                }
            }
        }

        // Place tall vertically-merged cells (rowSpan >= 2)
        for (tall in tallBoxes) {
            val coveredRows = rows.indices.filter { rIdx ->
                val r = rows[rIdx]
                val ov = min(tall.bottom, r.maxBottom) - max(tall.top, r.minTop)
                ov >= r.avgH * 0.35f || (tall.top <= r.avgY && tall.bottom >= r.avgY)
            }
            if (coveredRows.isNotEmpty()) {
                val rStart = coveredRows.first()
                val rSpan = coveredRows.last() - rStart + 1
                val colRange = resolveBucketSpan(tall)
                val cStart = colRange.first
                val cSpan = colRange.last - cStart + 1
                val txt = tall.text.trim()
                if (rawGrid[rStart][cStart].isEmpty()) {
                    rawGrid[rStart][cStart] = txt
                }
                if (rSpan > 1 || cSpan > 1) {
                    val canMerge = (rStart until rStart + rSpan).all { rr ->
                        (cStart until cStart + cSpan).all { cc ->
                            !occupied[rr][cc] && (rr == rStart && cc == cStart || rawGrid[rr][cc].isEmpty())
                        }
                    }
                    if (canMerge) {
                        rawMerges.add(TableMergedRegion(rStart, cStart, rowSpan = rSpan, colSpan = cSpan))
                        for (rr in rStart until rStart + rSpan) {
                            for (cc in cStart until cStart + cSpan) occupied[rr][cc] = true
                        }
                    }
                }
            }
        }

        // Keep non-empty rows (or rows covered by a vertical merge) and remap row indices
        val rowKeepMap = IntArray(rawGrid.size) { -1 }
        val finalRows = mutableListOf<List<String>>()
        for (rIdx in rawGrid.indices) {
            val coveredByVerticalMerge = rawMerges.any { m -> rIdx in m.startRow until m.endRowExclusive }
            if (rawGrid[rIdx].any { it.isNotBlank() } || coveredByVerticalMerge) {
                rowKeepMap[rIdx] = finalRows.size
                finalRows.add(rawGrid[rIdx].toList())
            }
        }

        if (finalRows.size < 2 || colCount < 2) return null

        val remappedMerges = rawMerges.mapNotNull { m ->
            val newStart = rowKeepMap.getOrNull(m.startRow) ?: -1
            if (newStart < 0) return@mapNotNull null
            var newSpan = 0
            for (rr in m.startRow until m.endRowExclusive.coerceAtMost(rawGrid.size)) {
                if (rowKeepMap[rr] >= 0) newSpan++
            }
            val reg = TableMergedRegion(newStart, m.startCol, max(1, newSpan), m.colSpan)
            if (reg.isMultiCell) reg else null
        }

        return RecognizedTable(rows = finalRows, columnCount = colCount, mergedRegions = remappedMerges)
    }

    private val ID_CARD_WEIGHTS = intArrayOf(7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2)
    private val ID_CARD_CHECKSUM = charArrayOf('1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2')

    private fun isValidCnIdCardLocal(cand: String): Boolean {
        if (cand.length != 18) return false
        for (i in 0 until 17) if (cand[i] !in '0'..'9') return false
        val last = cand[17].uppercaseChar()
        if (last !in '0'..'9' && last != 'X') return false
        val y = cand.substring(6, 10).toIntOrNull() ?: return false
        val m = cand.substring(10, 12).toIntOrNull() ?: return false
        val d = cand.substring(12, 14).toIntOrNull() ?: return false
        if (y !in 1900..2099 || m !in 1..12 || d !in 1..31) return false
        var sum = 0
        for (i in 0 until 17) sum += (cand[i] - '0') * ID_CARD_WEIGHTS[i]
        return ID_CARD_CHECKSUM[sum % 11] == last
    }

    private fun isValidLuhnLocal(digits: String): Boolean {
        if (digits.length !in 16..19 || digits.any { it !in '0'..'9' }) return false
        if (digits[0] !in charArrayOf('2', '3', '4', '5', '6')) return false
        if (digits.all { it == digits[0] }) return false
        var sum = 0
        var dbl = false
        for (i in digits.length - 1 downTo 0) {
            var d = digits[i] - '0'
            if (dbl) {
                d *= 2
                if (d > 9) d -= 9
            }
            sum += d
            dbl = !dbl
        }
        return sum % 10 == 0
    }

    fun extractStructuredFields(text: String): List<StructuredDocField> {
        if (text.isBlank()) return emptyList()
        val out = mutableListOf<StructuredDocField>()
        val seen = mutableSetOf<String>()

        fun addField(label: String, rawValue: String, category: String) {
            val v = rawValue.trim()
            if (v.isEmpty()) return
            val key = "$label|$v"
            if (seen.add(key)) {
                out.add(StructuredDocField(label = label, value = v, category = category))
            }
        }

        // 1. VAT Invoice & Financial fields
        Regex("""发票代码[：:\s]*(\d{10,12})""").findAll(text).forEach {
            addField("发票代码", it.groupValues[1], "发票")
        }
        Regex("""发票号码[：:\s]*(\d{8,20})""").findAll(text).forEach {
            addField("发票号码", it.groupValues[1], "发票")
        }
        Regex("""(?:开票日期|发票日期|日期)[：:\s]*(\d{4}[年\-/.]\d{1,2}[月\-/.]\d{1,2}日?)""").findAll(text).forEach {
            addField("开票日期", it.groupValues[1], "发票")
        }
        Regex("""校验码[：:\s]*([0-9 ]{16,25})""").findAll(text).forEach {
            addField("校验码", it.groupValues[1].replace(" ", ""), "发票")
        }
        Regex("""(?:价税合计|合计金额|实付金额|总金额|小写)[：:\s（(小写）)]*[¥￥$]?\s*(\d[\d,]*(?:\.\d{1,2})?)""").findAll(text).forEach {
            addField("价税合计", "¥${it.groupValues[1]}", "财务")
        }
        Regex("""(?:合计税额|税额)[：:\s]*[¥￥$]?\s*(\d[\d,]*(?:\.\d{1,2})?)""").findAll(text).forEach {
            addField("税额", "¥${it.groupValues[1]}", "财务")
        }
        if (out.none { it.label == "价税合计" }) {
            Regex("""[¥￥]\s*(\d[\d,]*(?:\.\d{1,2})?)""").findAll(text).forEach {
                addField("金额", "¥${it.groupValues[1]}", "财务")
            }
        }
        Regex("""(?:纳税人识别号|统一社会信用代码|税号)[：:\s]*([0-9A-HJ-NPQRTUWXY]{15,20})""").findAll(text).forEach {
            addField("纳税人识别号", it.groupValues[1], "发票")
        }
        Regex("""(?<![A-Za-z0-9])(9[1239]\d{6}[0-9A-HJ-NPQRTUWXY]{10})(?![A-Za-z0-9])""").findAll(text).forEach {
            addField("统一社会信用代码", it.groupValues[1], "企业")
        }

        // 2. Contact & Business Card fields
        Regex("""(?<!\d)(1[3-9]\d[\s\-]?\d{4}[\s\-]?\d{4})(?!\d)""").findAll(text).forEach {
            val compact = it.groupValues[1].replace(Regex("""[\s\-]"""), "")
            if (compact.length == 11) addField("手机号", compact, "联系")
        }
        Regex("""[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}""").findAll(text).forEach {
            addField("电子邮箱", it.value, "联系")
        }
        Regex("""https?://[^\s<>"]+""").findAll(text).forEach {
            addField("网址", it.value.trimEnd('.', ',', ';', ')', '）', '。', '，'), "联系")
        }
        Regex("""(?:购买方名称|销售方名称|购买方|销售方|名称|公司|单位)[：:\s]*([\u4e00-\u9fa5A-Za-z0-9（）()]{2,36}?(?:有限责任公司|股份有限公司|有限公司|集团|研究院|事务所))""").findAll(text).forEach {
            addField("公司名称", it.groupValues[1], "企业")
        }
        if (out.none { it.label == "公司名称" }) {
            Regex("""([\u4e00-\u9fa5]{2,26}(?:有限责任公司|股份有限公司|有限公司))""").findAll(text).forEach {
                addField("公司名称", it.groupValues[1], "企业")
            }
        }

        // 3. ID Card, Bank Card & Express Tracking
        Regex("""(?<![A-Za-z0-9])(\d{17}[0-9Xx])(?![A-Za-z0-9])""").findAll(text).forEach {
            val id = it.groupValues[1].uppercase(Locale.ROOT)
            if (isValidCnIdCardLocal(id)) addField("身份证号", id, "证件")
        }
        Regex("""(?<![A-Za-z0-9])(\d(?:[\d \-]{14,22})\d)(?![A-Za-z0-9])""").findAll(text).forEach {
            val digits = it.groupValues[1].filter { ch -> ch in '0'..'9' }
            if (digits.length in 16..19 && isValidLuhnLocal(digits)) {
                addField("银行卡号", digits, "金融")
            }
        }
        Regex("""(?:快递单号|运单号|物流单号)[：:\s]*([A-Za-z]{0,4}\d{10,18})""").findAll(text).forEach {
            addField("快递单号", it.groupValues[1].uppercase(Locale.ROOT), "物流")
        }
        Regex("""(?<![A-Za-z0-9])((?:SF|YT|JT|YD|STO|ZTO)\d{12,15}|JD[A-Z0-9]{11,15})(?![A-Za-z0-9])""").findAll(text).forEach {
            addField("快递单号", it.groupValues[1], "物流")
        }

        return out
    }

    // ------------------------------------------------------------------------
    // 5. CSV (UTF-8 BOM + RFC 4180), Markdown Table, PDF Page Range & Cloud Filter
    // ------------------------------------------------------------------------
    fun tableToCsvBytes(table: RecognizedTable): ByteArray {
        val cols = max(table.columnCount, table.rows.maxOfOrNull { it.size } ?: 0)
        val sb = StringBuilder()
        table.rows.forEachIndexed { rIdx, row ->
            if (rIdx > 0) sb.append("\r\n")
            for (c in 0 until cols) {
                if (c > 0) sb.append(',')
                val cell = row.getOrNull(c).orEmpty()
                val needsQuote = cell.contains(',') || cell.contains('"') || cell.contains('\n') || cell.contains('\r')
                if (needsQuote) {
                    sb.append('"').append(cell.replace("\"", "\"\"")).append('"')
                } else {
                    sb.append(cell)
                }
            }
        }
        val body = sb.toString().toByteArray(StandardCharsets.UTF_8)
        val out = ByteArray(3 + body.size)
        out[0] = 0xEF.toByte()
        out[1] = 0xBB.toByte()
        out[2] = 0xBF.toByte()
        System.arraycopy(body, 0, out, 3, body.size)
        return out
    }

    fun tableToMarkdown(table: RecognizedTable): String {
        if (table.rows.isEmpty()) return ""
        val cols = max(table.columnCount, table.rows.maxOfOrNull { it.size } ?: 0)
        if (cols <= 0) return ""
        fun sanitizeCell(raw: String): String =
            raw.replace("\r\n", " ").replace('\n', ' ').replace("|", "\\|").trim()

        val sb = StringBuilder()
        val header = List(cols) { c -> sanitizeCell(table.rows[0].getOrNull(c).orEmpty()) }
        sb.append("| ").append(header.joinToString(" | ")).append(" |\n")
        sb.append("| ").append(List(cols) { "---" }.joinToString(" | ")).append(" |")
        for (r in 1 until table.rows.size) {
            val cells = List(cols) { c -> sanitizeCell(table.rows[r].getOrNull(c).orEmpty()) }
            sb.append("\n| ").append(cells.joinToString(" | ")).append(" |")
        }
        return sb.toString()
    }

    fun parsePdfPageRange(spec: String, totalPages: Int): List<Int> {
        if (totalPages <= 0) return emptyList()
        val trimmed = spec.trim()
        if (trimmed.isEmpty()) return (0 until totalPages).toList()

        val result = LinkedHashSet<Int>()
        val tokens = trimmed.split(Regex("""[,，;；]+"""))
        for (rawTok in tokens) {
            val tok = rawTok.trim()
            if (tok.isEmpty()) continue
            val dashIdx = tok.indexOfFirst { it == '-' || it == '~' || it == '–' || it == '—' }
            if (dashIdx >= 0) {
                val leftStr = tok.substring(0, dashIdx).trim()
                val rightStr = tok.substring(dashIdx + 1).trim()
                val startPage = if (leftStr.isEmpty()) 1 else leftStr.toIntOrNull() ?: continue
                val endPage = if (rightStr.isEmpty()) totalPages else rightStr.toIntOrNull() ?: continue
                val lo = min(startPage, endPage).coerceIn(1, totalPages)
                val hi = max(startPage, endPage).coerceIn(1, totalPages)
                if (max(startPage, endPage) < 1 || min(startPage, endPage) > totalPages) continue
                for (p in lo..hi) result.add(p - 1)
            } else {
                val p = tok.toIntOrNull() ?: continue
                if (p in 1..totalPages) result.add(p - 1)
            }
        }
        return result.toList()
    }

    private val WORD_EXTS = setOf("doc", "docx", "rtf", "odt", "txt", "md", "wps")
    private val EXCEL_EXTS = setOf("xls", "xlsx", "csv", "ods", "tsv", "et")
    private val IMAGE_EXTS = setOf("jpg", "jpeg", "png", "webp", "bmp", "gif", "heic", "heif", "tif", "tiff")

    fun filterCloudDocs(
        items: List<CloudDriveDocItem>,
        filter: CloudDocFilter,
        query: String
    ): List<CloudDriveDocItem> {
        val q = query.trim().lowercase(Locale.ROOT)
        return items.filter { item ->
            val ext = item.extension.trim().lowercase(Locale.ROOT)
            val categoryOk = when (filter) {
                CloudDocFilter.ALL -> true
                CloudDocFilter.PDF -> !item.isDirectory && ext == "pdf"
                CloudDocFilter.WORD -> !item.isDirectory && ext in WORD_EXTS
                CloudDocFilter.EXCEL -> !item.isDirectory && ext in EXCEL_EXTS
                CloudDocFilter.IMAGE -> !item.isDirectory && ext in IMAGE_EXTS
                CloudDocFilter.OTHER -> !item.isDirectory && ext != "pdf" &&
                    ext !in WORD_EXTS && ext !in EXCEL_EXTS && ext !in IMAGE_EXTS
            }
            val queryOk = q.isEmpty() ||
                item.name.lowercase(Locale.ROOT).contains(q) ||
                ext.contains(q) ||
                item.remotePath.lowercase(Locale.ROOT).contains(q)
            categoryOk && queryOk
        }.sortedWith(
            compareByDescending<CloudDriveDocItem> { it.isDirectory }
                .thenBy { it.name.lowercase(Locale.ROOT) }
        )
    }

    fun normalizeRemoteDir(path: String): String {
        val replaced = path.trim().replace('\\', '/')
        if (replaced.isEmpty() || replaced == "/") return "/"
        val stack = ArrayDeque<String>()
        for (seg in replaced.split('/')) {
            when {
                seg.isEmpty() || seg == "." -> Unit
                seg == ".." -> if (stack.isNotEmpty()) stack.removeLast()
                else -> stack.addLast(seg)
            }
        }
        return if (stack.isEmpty()) "/" else "/" + stack.joinToString("/")
    }

    // ------------------------------------------------------------------------
    // 6. Book Scan, Formula Recognition, Seal Rasterizer & Vertical Pro Tools
    // ------------------------------------------------------------------------
    fun splitBookSpreadRgba(rgba: ByteArray, width: Int, height: Int): BookSpreadSplitResult =
        BookScanEngine.splitBookSpreadRgba(rgba, width, height)

    fun decurveBookPageRgba(rgba: ByteArray, width: Int, height: Int, isLeftPage: Boolean = true): ByteArray =
        BookScanEngine.decurveBookPageRgba(rgba, width, height, isLeftPage)

    fun eraseEdgeFingersRgba(rgba: ByteArray, width: Int, height: Int): ByteArray =
        BookScanEngine.eraseEdgeFingersRgba(rgba, width, height)

    fun recognizeFormulasFromBoxes(lines: List<OcrLineBox>): List<RecognizedFormula> =
        MathChemFormulaEngine.recognizeFormulasFromBoxes(lines)

    fun parseFormulaExpression(rawExpression: String, bounds: OcrLineBox? = null): RecognizedFormula =
        MathChemFormulaEngine.parseFormulaExpression(rawExpression, bounds)

    fun rasterizeOfficialSealRgba(
        config: OfficialSealConfig,
        width: Int = 240,
        height: Int = if (config.shape == OfficialSealShape.OVAL) 168 else 240
    ): ByteArray = PdfVisualEditorEngine.rasterizeOfficialSealRgba(config, width, height)

    fun parseElectronicInvoice(text: String, sourceName: String = "电子发票"): ElectronicInvoiceRecord =
        VerticalProToolsEngine.parseElectronicInvoice(text, sourceName)

    fun auditInvoiceBatch(invoices: List<ElectronicInvoiceRecord>): InvoiceAuditSummary =
        VerticalProToolsEngine.auditInvoiceBatch(invoices)

    fun computeContractAntiTamperDiff(
        originalText: String,
        revisedText: String,
        originalTitle: String = "原版合同",
        revisedTitle: String = "比对版合同"
    ): ContractDiffReport = VerticalProToolsEngine.computeContractAntiTamperDiff(
        originalText, revisedText, originalTitle, revisedTitle
    )

    fun renderContractDiffHtml(report: ContractDiffReport): String =
        VerticalProToolsEngine.renderContractDiffHtml(report)

    fun detectObjectsForCountingRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        preset: ObjectCountPreset = ObjectCountPreset.STEEL_PIPE,
        sensitivity: Float = 0.55f
    ): List<DetectedObjectMarker> =
        VerticalProToolsEngine.detectObjectsForCountingRgba(rgba, width, height, preset, sensitivity)

    fun toggleOrAddObjectMarker(
        existing: List<DetectedObjectMarker>,
        tapXNorm: Float,
        tapYNorm: Float,
        defaultRadiusNorm: Float = 0.030f
    ): List<DetectedObjectMarker> =
        VerticalProToolsEngine.toggleOrAddObjectMarker(existing, tapXNorm, tapYNorm, defaultRadiusNorm)

    fun extractBusinessCardProfile(
        text: String,
        lines: List<OcrLineBox> = emptyList()
    ): BusinessCardProfile = VerticalProToolsEngine.extractBusinessCardProfile(text, lines)

    fun buildVCard30(profile: BusinessCardProfile): String =
        VerticalProToolsEngine.buildVCard30(profile)
}

// ============================================================================
// Pure-JVM Office Open XML (.docx & .xlsx) Archive Exporter
// ============================================================================
object OfficeOpenXmlExporter {

    private fun escapeXml(raw: String): String {
        val sb = StringBuilder(raw.length + 16)
        for (ch in raw) {
            val code = ch.code
            if (code < 0x20 && ch != '\t' && ch != '\n' && ch != '\r') continue
            if (code == 0xFFFE || code == 0xFFFF) continue
            when (ch) {
                '&' -> sb.append("&amp;")
                '<' -> sb.append("&lt;")
                '>' -> sb.append("&gt;")
                '"' -> sb.append("&quot;")
                '\'' -> sb.append("&apos;")
                else -> sb.append(ch)
            }
        }
        return sb.toString()
    }

    fun excelColumnName(colIndex: Int): String {
        var n = colIndex.coerceAtLeast(0)
        val sb = StringBuilder()
        while (true) {
            sb.append(('A'.code + (n % 26)).toChar())
            n = n / 26 - 1
            if (n < 0) break
        }
        return sb.reverse().toString()
    }

    private fun putUtf8Entry(zos: ZipOutputStream, path: String, content: String) {
        zos.putNextEntry(ZipEntry(path))
        zos.write(content.toByteArray(StandardCharsets.UTF_8))
        zos.closeEntry()
    }

    private fun putBinaryEntry(zos: ZipOutputStream, path: String, bytes: ByteArray) {
        zos.putNextEntry(ZipEntry(path))
        zos.write(bytes)
        zos.closeEntry()
    }

    fun buildDocx(
        title: String,
        paragraphs: List<String>,
        tables: List<RecognizedTable> = emptyList(),
        embeddedPageJpegs: List<Triple<ByteArray, Int, Int>> = emptyList(),
        includeImages: Boolean = true,
        formulas: List<RecognizedFormula> = emptyList(),
        twoColumnLayout: Boolean = false
    ): ByteArray {
        val validImages = if (includeImages) embeddedPageJpegs.filter { it.first.isNotEmpty() } else emptyList()

        val contentTypesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="jpg" ContentType="image/jpeg"/>
  <Default Extension="jpeg" ContentType="image/jpeg"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"""

        val rootRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""

        val docRelsXml = buildString {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
            appendLine("""  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>""")
            validImages.forEachIndexed { idx, _ ->
                val imgNum = idx + 1
                appendLine("""  <Relationship Id="rIdImg$imgNum" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image$imgNum.jpg"/>""")
            }
            append("</Relationships>")
        }

        val stylesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Microsoft YaHei"/>
        <w:sz w:val="22"/>
        <w:szCs w:val="22"/>
      </w:rPr>
    </w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:pPr><w:spacing w:after="120" w:line="320" w:lineRule="auto"/></w:pPr>
  </w:style>
</w:styles>"""

        val docXml = buildString(4096) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine(
                """<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" """ +
                    """xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" """ +
                    """xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" """ +
                    """xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" """ +
                    """xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" """ +
                    """xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">"""
            )
            appendLine("  <w:body>")

            val cleanTitle = title.trim()
            if (cleanTitle.isNotEmpty()) {
                appendLine("    <w:p>")
                appendLine("""      <w:pPr><w:spacing w:before="60" w:after="200"/></w:pPr>""")
                appendLine("""      <w:r><w:rPr><w:b/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr><w:t xml:space="preserve">${escapeXml(cleanTitle)}</w:t></w:r>""")
                appendLine("    </w:p>")
            }

            for (para in paragraphs) {
                val trimmed = para.trim()
                val isBlockLatex = trimmed.length >= 5 && trimmed.startsWith("$$") && trimmed.endsWith("$$")
                val headingLevel = when {
                    trimmed.startsWith("### ") -> 3
                    trimmed.startsWith("## ") -> 2
                    trimmed.startsWith("# ") -> 1
                    else -> 0
                }
                val isPageMarker = trimmed.startsWith("--- ") && trimmed.endsWith(" ---")
                if (isBlockLatex) {
                    val parsedF = MathChemFormulaEngine.parseFormulaExpression(trimmed)
                    appendLine("    <w:p>")
                    appendLine("""      <w:pPr><w:spacing w:before="80" w:after="120"/></w:pPr>""")
                    appendLine("      ${parsedF.ommlXml}")
                    appendLine("    </w:p>")
                } else if (headingLevel > 0) {
                    val headingText = trimmed.substring(headingLevel + 1).trim()
                    val halfPts = when (headingLevel) {
                        1 -> 32
                        2 -> 28
                        else -> 24
                    }
                    appendLine("    <w:p>")
                    appendLine("""      <w:pPr><w:spacing w:before="180" w:after="100"/></w:pPr>""")
                    appendLine("""      <w:r><w:rPr><w:b/><w:color w:val="0F172A"/><w:sz w:val="$halfPts"/><w:szCs w:val="$halfPts"/></w:rPr><w:t xml:space="preserve">${escapeXml(headingText)}</w:t></w:r>""")
                    appendLine("    </w:p>")
                } else if (isPageMarker) {
                    appendLine("    <w:p>")
                    appendLine("""      <w:pPr><w:spacing w:before="160" w:after="80"/></w:pPr>""")
                    appendLine("""      <w:r><w:rPr><w:b/><w:color w:val="2563EB"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr><w:t xml:space="preserve">${escapeXml(trimmed)}</w:t></w:r>""")
                    appendLine("    </w:p>")
                } else {
                    val lines = para.replace("\r\n", "\n").replace('\r', '\n').split('\n')
                    appendLine("    <w:p>")
                    appendLine("""      <w:pPr><w:spacing w:after="120" w:line="320" w:lineRule="auto"/></w:pPr>""")
                    lines.forEachIndexed { lIdx, seg ->
                        if (lIdx > 0) appendLine("      <w:r><w:br/></w:r>")
                        appendLine("""      <w:r><w:t xml:space="preserve">${escapeXml(seg)}</w:t></w:r>""")
                    }
                    appendLine("    </w:p>")
                }
            }

            if (formulas.isNotEmpty()) {
                for (f in formulas) {
                    if (f.ommlXml.isBlank()) continue
                    appendLine("    <w:p>")
                    appendLine("""      <w:pPr><w:spacing w:before="80" w:after="120"/></w:pPr>""")
                    appendLine("      ${f.ommlXml}")
                    appendLine("    </w:p>")
                }
            }

            for (tbl in tables) {
                if (tbl.rows.isEmpty()) continue
                val cols = max(tbl.columnCount, tbl.rows.maxOfOrNull { it.size } ?: 0).coerceAtLeast(1)
                val rowCount = tbl.rows.size
                val cellWidthDxa = (9638 / cols).coerceAtLeast(400)

                val validMerges = tbl.mergedRegions.filter { m ->
                    m.isMultiCell &&
                        m.startRow in 0 until rowCount &&
                        m.startCol in 0 until cols &&
                        m.endRowExclusive <= rowCount &&
                        m.endColExclusive <= cols
                }

                appendLine("    <w:tbl>")
                appendLine(
                    """      <w:tblPr>""" +
                        """<w:tblW w:w="9638" w:type="dxa"/>""" +
                        """<w:tblBorders>""" +
                        """<w:top w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/>""" +
                        """<w:left w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/>""" +
                        """<w:bottom w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/>""" +
                        """<w:right w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/>""" +
                        """<w:insideH w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:insideV w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """</w:tblBorders>""" +
                        """<w:tblCellMar>""" +
                        """<w:top w:w="80" w:type="dxa"/>""" +
                        """<w:left w:w="120" w:type="dxa"/>""" +
                        """<w:bottom w:w="80" w:type="dxa"/>""" +
                        """<w:right w:w="120" w:type="dxa"/>""" +
                        """</w:tblCellMar>""" +
                        """</w:tblPr>"""
                )
                append("      <w:tblGrid>")
                for (c in 0 until cols) {
                    append("""<w:gridCol w:w="$cellWidthDxa"/>""")
                }
                appendLine("</w:tblGrid>")
                tbl.rows.forEachIndexed { rIdx, row ->
                    appendLine("      <w:tr>")
                    if (rIdx == 0) {
                        appendLine("        <w:trPr><w:tblHeader/></w:trPr>")
                    }
                    var c = 0
                    while (c < cols) {
                        val merge = validMerges.firstOrNull { m ->
                            rIdx in m.startRow until m.endRowExclusive &&
                                c in m.startCol until m.endColExclusive
                        }
                        if (merge != null && c > merge.startCol) {
                            c++
                            continue
                        }
                        val cSpan = merge?.colSpan ?: 1
                        val isVMergeRestart = merge != null && merge.rowSpan > 1 && rIdx == merge.startRow
                        val isVMergeContinue = merge != null && merge.rowSpan > 1 && rIdx > merge.startRow
                        val tcWidth = cellWidthDxa * cSpan
                        val gridSpanXml = if (cSpan > 1) """<w:gridSpan w:val="$cSpan"/>""" else ""
                        val vMergeXml = when {
                            isVMergeRestart -> """<w:vMerge w:val="restart"/>"""
                            isVMergeContinue -> """<w:vMerge/>"""
                            else -> ""
                        }
                        val cellText = if (isVMergeContinue) "" else row.getOrNull(c).orEmpty()
                        appendLine("        <w:tc>")
                        if (rIdx == 0) {
                            appendLine("""          <w:tcPr><w:tcW w:w="$tcWidth" w:type="dxa"/>$gridSpanXml$vMergeXml<w:shd w:val="clear" w:color="auto" w:fill="EFF6FF"/></w:tcPr>""")
                            if (isVMergeContinue) {
                                appendLine("          <w:p/>")
                            } else {
                                appendLine("""          <w:p><w:pPr><w:spacing w:before="40" w:after="40"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="0F172A"/></w:rPr><w:t xml:space="preserve">${escapeXml(cellText)}</w:t></w:r></w:p>""")
                            }
                        } else {
                            val altFill = if (rIdx % 2 == 0) """<w:shd w:val="clear" w:color="auto" w:fill="F8FAFC"/>""" else ""
                            appendLine("""          <w:tcPr><w:tcW w:w="$tcWidth" w:type="dxa"/>$gridSpanXml$vMergeXml$altFill</w:tcPr>""")
                            if (isVMergeContinue) {
                                appendLine("          <w:p/>")
                            } else {
                                appendLine("""          <w:p><w:pPr><w:spacing w:before="30" w:after="30"/></w:pPr><w:r><w:t xml:space="preserve">${escapeXml(cellText)}</w:t></w:r></w:p>""")
                            }
                        }
                        appendLine("        </w:tc>")
                        c += cSpan
                    }
                    appendLine("      </w:tr>")
                }
                appendLine("    </w:tbl>")
                appendLine("    <w:p/>")
            }

            val maxEmuW = 5_733_000L // ~6.27 in (A4 usable width)
            val maxEmuH = 8_229_000L // ~9.0 in (A4 usable height)
            validImages.forEachIndexed { idx, (_, rawW, rawH) ->
                val imgNum = idx + 1
                val wPx = max(1, rawW).toDouble()
                val hPx = max(1, rawH).toDouble()
                val scale = min(maxEmuW / wPx, maxEmuH / hPx)
                val cx = max(914_400L, (wPx * scale).toLong())
                val cy = max(914_400L, (hPx * scale).toLong())
                appendLine(
                    """    <w:p><w:r><w:drawing>""" +
                        """<wp:inline distT="0" distB="0" distL="0" distR="0">""" +
                        """<wp:extent cx="$cx" cy="$cy"/>""" +
                        """<wp:docPr id="$imgNum" name="Page$imgNum"/>""" +
                        """<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" noChangeAspect="1"/></wp:cNvGraphicFramePr>""" +
                        """<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">""" +
                        """<pic:pic>""" +
                        """<pic:nvPicPr><pic:cNvPr id="$imgNum" name="image$imgNum.jpg"/><pic:cNvPicPr/></pic:nvPicPr>""" +
                        """<pic:blipFill><a:blip r:embed="rIdImg$imgNum"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>""" +
                        """<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="$cx" cy="$cy"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>""" +
                        """</pic:pic></a:graphicData></a:graphic>""" +
                        """</wp:inline></w:drawing></w:r></w:p>"""
                )
            }

            val colsXml = if (twoColumnLayout) """<w:cols w:num="2" w:space="425"/>""" else ""
            appendLine("""    <w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/>$colsXml</w:sectPr>""")
            appendLine("  </w:body>")
            append("</w:document>")
        }

        val baos = ByteArrayOutputStream(8192)
        ZipOutputStream(baos).use { zos ->
            putUtf8Entry(zos, "[Content_Types].xml", contentTypesXml)
            putUtf8Entry(zos, "_rels/.rels", rootRelsXml)
            putUtf8Entry(zos, "word/_rels/document.xml.rels", docRelsXml)
            putUtf8Entry(zos, "word/styles.xml", stylesXml)
            putUtf8Entry(zos, "word/document.xml", docXml)
            validImages.forEachIndexed { idx, (bytes, _, _) ->
                putBinaryEntry(zos, "word/media/image${idx + 1}.jpg", bytes)
            }
        }
        return baos.toByteArray()
    }

    private fun parseExcelNumberOrNull(raw: String): String? {
        val t = raw.trim()
        if (t.isEmpty() || t.length > 15) return null
        val clean = t.removePrefix("¥").removePrefix("￥").removePrefix("$").replace(",", "").trim()
        if (!Regex("""^-?\d+(?:\.\d+)?$""").matches(clean)) return null
        val unsigned = clean.removePrefix("-")
        // Keep leading-zero IDs (e.g. "00123") and 11+ digit phone/card/invoice codes as text
        if (unsigned.length > 1 && unsigned.startsWith('0') && !unsigned.startsWith("0.")) return null
        if (!unsigned.contains('.') && unsigned.length >= 11) return null
        val parsed = clean.toDoubleOrNull() ?: return null
        return if (parsed.isFinite()) clean else null
    }

    fun buildXlsx(sheetName: String, table: RecognizedTable): ByteArray {
        val safeSheet = sheetName.trim()
            .replace(Regex("""[\\/*?:\[\]]"""), "_")
            .take(31)
            .ifEmpty { "识别表格" }

        val cols = max(table.columnCount, table.rows.maxOfOrNull { it.size } ?: 0).coerceAtLeast(1)
        val rows = table.rows

        val sharedStrings = mutableListOf<String>()
        val sharedMap = LinkedHashMap<String, Int>()
        var totalStringRefs = 0
        fun internString(s: String): Int {
            totalStringRefs++
            return sharedMap.getOrPut(s) {
                val idx = sharedStrings.size
                sharedStrings.add(s)
                idx
            }
        }

        val colMaxChars = IntArray(cols) { 10 }
        val sheetDataXml = buildString(4096) {
            rows.forEachIndexed { rIdx, row ->
                val rowNum = rIdx + 1
                val styleIdx = if (rIdx == 0) 1 else 0
                append("""    <row r="$rowNum">""")
                for (c in 0 until cols) {
                    val cellVal = row.getOrNull(c).orEmpty()
                    var displayLen = 0
                    for (ch in cellVal) {
                        displayLen += if (ch.code > 127) 2 else 1
                    }
                    if (displayLen + 3 > colMaxChars[c]) {
                        colMaxChars[c] = min(48, displayLen + 3)
                    }
                    val ref = "${excelColumnName(c)}$rowNum"
                    val numeric = if (rIdx > 0) parseExcelNumberOrNull(cellVal) else null
                    if (numeric != null) {
                        append("""<c r="$ref" s="$styleIdx"><v>$numeric</v></c>""")
                    } else if (cellVal.isNotEmpty()) {
                        val ssIdx = internString(cellVal)
                        append("""<c r="$ref" t="s" s="$styleIdx"><v>$ssIdx</v></c>""")
                    } else {
                        append("""<c r="$ref" s="$styleIdx"/>""")
                    }
                }
                appendLine("</row>")
            }
        }

        val dimensionRef = if (rows.isEmpty()) "A1" else "A1:${excelColumnName(cols - 1)}${rows.size}"

        val colsXml = buildString {
            appendLine("  <cols>")
            for (c in 0 until cols) {
                val widthVal = colMaxChars[c].coerceIn(10, 48)
                appendLine("""    <col min="${c + 1}" max="${c + 1}" width="$widthVal" customWidth="1"/>""")
            }
            append("  </cols>")
        }

        val validExcelMerges = table.mergedRegions.filter { m ->
            m.isMultiCell &&
                m.startRow in 0 until rows.size &&
                m.startCol in 0 until cols &&
                m.endRowExclusive <= rows.size &&
                m.endColExclusive <= cols
        }
        val mergeCellsXml = if (validExcelMerges.isEmpty()) {
            ""
        } else {
            buildString {
                appendLine("""  <mergeCells count="${validExcelMerges.size}">""")
                for (m in validExcelMerges) {
                    val ref = "${excelColumnName(m.startCol)}${m.startRow + 1}:${excelColumnName(m.endColExclusive - 1)}${m.endRowExclusive}"
                    appendLine("""    <mergeCell ref="$ref"/>""")
                }
                append("  </mergeCells>\n")
            }
        }

        val worksheetXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <dimension ref="$dimensionRef"/>
  <sheetViews><sheetView workbookViewId="0"/></sheetViews>
  <sheetFormatPr defaultRowHeight="20"/>
$colsXml
  <sheetData>
$sheetDataXml  </sheetData>
$mergeCellsXml</worksheet>"""

        val sharedStringsXml = buildString(2048) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="$totalStringRefs" uniqueCount="${sharedStrings.size}">""")
            for (s in sharedStrings) {
                appendLine("""  <si><t xml:space="preserve">${escapeXml(s)}</t></si>""")
            }
            append("</sst>")
        }

        val stylesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="2">
    <font><sz val="11"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><name val="Calibri"/></font>
  </fonts>
  <fills count="3">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEFF6FF"/><bgColor indexed="64"/></patternFill></fill>
  </fills>
  <borders count="2">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
      <diagonal/>
    </border>
  </borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="2">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>
    <xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>
  </cellXfs>
</styleSheet>"""

        val workbookXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="${escapeXml(safeSheet)}" sheetId="1" r:id="rId1"/>
  </sheets>
</workbook>"""

        val workbookRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"""

        val rootRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"""

        val contentTypesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
</Types>"""

        val baos = ByteArrayOutputStream(8192)
        ZipOutputStream(baos).use { zos ->
            putUtf8Entry(zos, "[Content_Types].xml", contentTypesXml)
            putUtf8Entry(zos, "_rels/.rels", rootRelsXml)
            putUtf8Entry(zos, "xl/workbook.xml", workbookXml)
            putUtf8Entry(zos, "xl/_rels/workbook.xml.rels", workbookRelsXml)
            putUtf8Entry(zos, "xl/styles.xml", stylesXml)
            putUtf8Entry(zos, "xl/sharedStrings.xml", sharedStringsXml)
            putUtf8Entry(zos, "xl/worksheets/sheet1.xml", worksheetXml)
        }
        return baos.toByteArray()
    }

    /**
     * Exports a formatted Financial Reimbursement Summary Excel (.xlsx) with merged title banner,
     * per-invoice tax-math verification, duplicate invoice warnings, and deduplicated totals row.
     */
    fun buildInvoiceReimbursementXlsx(
        audit: InvoiceAuditSummary,
        sheetTitle: String = "财务报销汇总表"
    ): ByteArray {
        val rows = mutableListOf<List<String>>()
        val colCount = 12
        rows.add(listOf("财务报销电子发票智能核验汇总表") + List(colCount - 1) { "" })
        rows.add(
            listOf(
                "序号", "核验结论", "发票号码", "发票代码", "开票日期",
                "销售方名称", "报销项目摘要", "不含税金额", "税额", "价税合计",
                "税额勾稽", "重复报销预警"
            )
        )
        audit.records.forEachIndexed { idx, rec ->
            val status = when {
                rec.isDuplicate -> "重复预警"
                !rec.taxMathValid -> "税额异常"
                else -> "核验通过"
            }
            rows.add(
                listOf(
                    (idx + 1).toString(),
                    status,
                    rec.invoiceNumber.ifBlank { "待补录" },
                    rec.invoiceCode,
                    rec.issueDate,
                    rec.sellerName,
                    rec.itemSummary,
                    String.format(Locale.ROOT, "%.2f", rec.amountExclTax),
                    String.format(Locale.ROOT, "%.2f", rec.taxAmount),
                    String.format(Locale.ROOT, "%.2f", rec.totalWithTax),
                    if (rec.taxMathValid) "金额+税额=价税合计" else "勾稽不符",
                    if (rec.isDuplicate) "发现重复发票号" else "正常"
                )
            )
        }
        rows.add(
            listOf(
                "合计",
                "有效 ${audit.validCount} 张",
                "共 ${audit.records.size} 张",
                "",
                "",
                "",
                "已自动剔除重复发票金额",
                String.format(Locale.ROOT, "%.2f", audit.totalAmountExclTax),
                String.format(Locale.ROOT, "%.2f", audit.totalTaxAmount),
                String.format(Locale.ROOT, "%.2f", audit.totalAmountWithTax),
                if (audit.mathMismatchCount == 0) "全部通过" else "${audit.mathMismatchCount} 张异常",
                if (audit.duplicateCount == 0) "0 重复" else "${audit.duplicateCount} 张重复"
            )
        )
        val merges = listOf(TableMergedRegion(startRow = 0, startCol = 0, rowSpan = 1, colSpan = colCount))
        return buildXlsx(sheetTitle, RecognizedTable(rows = rows, columnCount = colCount, mergedRegions = merges))
    }

    /**
     * Exports a formatted side-by-side Contract Anti-Tamper Diff Word (.docx) report
     * with Red (removed), Green (added), and Amber (modified) clause highlighting.
     */
    fun buildContractDiffDocx(report: ContractDiffReport): ByteArray {
        val contentTypesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"""
        val rootRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""
        val docRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"""
        val stylesXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Microsoft YaHei"/><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr></w:rPrDefault></w:docDefaults>
</w:styles>"""

        fun appendSegRuns(sb: StringBuilder, segs: List<ContractDiffSegment>) {
            if (segs.isEmpty()) {
                sb.append("""<w:r><w:rPr><w:color w:val="94A3B8"/></w:rPr><w:t>（无）</w:t></w:r>""")
                return
            }
            for (seg in segs) {
                val rPr = when (seg.kind) {
                    ContractDiffKind.REMOVED -> """<w:rPr><w:b/><w:strike/><w:color w:val="B91C1C"/><w:shd w:val="clear" w:color="auto" w:fill="FEE2E2"/></w:rPr>"""
                    ContractDiffKind.ADDED -> """<w:rPr><w:b/><w:color w:val="15803D"/><w:shd w:val="clear" w:color="auto" w:fill="DCFCE7"/></w:rPr>"""
                    ContractDiffKind.MODIFIED -> """<w:rPr><w:b/><w:color w:val="B45309"/><w:shd w:val="clear" w:color="auto" w:fill="FEF3C7"/></w:rPr>"""
                    ContractDiffKind.UNCHANGED -> ""
                }
                sb.append("""<w:r>$rPr<w:t xml:space="preserve">${escapeXml(seg.text)}</w:t></w:r>""")
            }
        }

        val docXml = buildString(8192) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>""")
            appendLine("""  <w:p><w:r><w:rPr><w:b/><w:sz w:val="34"/><w:szCs w:val="34"/></w:rPr><w:t>合同防篡改逐字比对报告</w:t></w:r></w:p>""")
            val summary = "基准版：${report.originalTitle} | 比对版：${report.revisedTitle} | 一致性：${report.similarityPct}% | 修改段落：${report.modifiedClauseCount} | 删除 -${report.removedCharCount} 字 | 新增 +${report.addedCharCount} 字"
            appendLine("""  <w:p><w:r><w:rPr><w:color w:val="334155"/></w:rPr><w:t xml:space="preserve">${escapeXml(summary)}</w:t></w:r></w:p>""")
            for (alert in report.highRiskAlerts) {
                appendLine("""  <w:p><w:r><w:rPr><w:b/><w:color w:val="B45309"/></w:rPr><w:t xml:space="preserve">【高风险预警】${escapeXml(alert)}</w:t></w:r></w:p>""")
            }
            appendLine("""  <w:tbl><w:tblPr><w:tblW w:w="9638" w:type="dxa"/><w:tblBorders><w:top w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/><w:left w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/><w:bottom w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/><w:right w:val="single" w:sz="6" w:space="0" w:color="94A3B8"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/></w:tblBorders></w:tblPr>""")
            appendLine("""    <w:tblGrid><w:gridCol w:w="838"/><w:gridCol w:w="4400"/><w:gridCol w:w="4400"/></w:tblGrid>""")
            appendLine("""    <w:tr><w:trPr><w:tblHeader/></w:trPr>""")
            appendLine("""      <w:tc><w:tcPr><w:tcW w:w="838" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="EFF6FF"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>段落</w:t></w:r></w:p></w:tc>""")
            appendLine("""      <w:tc><w:tcPr><w:tcW w:w="4400" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="EFF6FF"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">${escapeXml(report.originalTitle)}</w:t></w:r></w:p></w:tc>""")
            appendLine("""      <w:tc><w:tcPr><w:tcW w:w="4400" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="EFF6FF"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">${escapeXml(report.revisedTitle)}</w:t></w:r></w:p></w:tc>""")
            appendLine("""    </w:tr>""")
            for (row in report.rows) {
                val rowFill = when (row.kind) {
                    ContractDiffKind.REMOVED -> "FEF2F2"
                    ContractDiffKind.ADDED -> "F0FDF4"
                    ContractDiffKind.MODIFIED -> "FFFBEB"
                    ContractDiffKind.UNCHANGED -> "FFFFFF"
                }
                appendLine("    <w:tr>")
                appendLine("""      <w:tc><w:tcPr><w:tcW w:w="838" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="$rowFill"/></w:tcPr><w:p><w:r><w:t>#${row.clauseIndex}</w:t></w:r></w:p></w:tc>""")
                append("""      <w:tc><w:tcPr><w:tcW w:w="4400" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="$rowFill"/></w:tcPr><w:p>""")
                appendSegRuns(this, row.originalSegments)
                appendLine("</w:p></w:tc>")
                append("""      <w:tc><w:tcPr><w:tcW w:w="4400" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="$rowFill"/></w:tcPr><w:p>""")
                appendSegRuns(this, row.revisedSegments)
                appendLine("</w:p></w:tc>")
                appendLine("    </w:tr>")
            }
            appendLine("""  </w:tbl><w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="850" w:right="850" w:bottom="850" w:left="850"/></w:sectPr></w:body></w:document>""")
        }

        val baos = ByteArrayOutputStream(8192)
        ZipOutputStream(baos).use { zos ->
            putUtf8Entry(zos, "[Content_Types].xml", contentTypesXml)
            putUtf8Entry(zos, "_rels/.rels", rootRelsXml)
            putUtf8Entry(zos, "word/_rels/document.xml.rels", docRelsXml)
            putUtf8Entry(zos, "word/styles.xml", stylesXml)
            putUtf8Entry(zos, "word/document.xml", docXml)
        }
        return baos.toByteArray()
    }

    private const val PPTX_SLIDE_CX_EMU = 12_192_000L
    private const val PPTX_SLIDE_CY_EMU = 6_858_000L

    private const val PPTX_THEME_XML = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="PinShot Theme">
  <a:themeElements>
    <a:clrScheme name="PinShot">
      <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
      <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1E293B"/></a:dk2>
      <a:lt2><a:srgbClr val="F8FAFC"/></a:lt2>
      <a:accent1><a:srgbClr val="004CCD"/></a:accent1>
      <a:accent2><a:srgbClr val="0F62FE"/></a:accent2>
      <a:accent3><a:srgbClr val="059669"/></a:accent3>
      <a:accent4><a:srgbClr val="D97706"/></a:accent4>
      <a:accent5><a:srgbClr val="7C3AED"/></a:accent5>
      <a:accent6><a:srgbClr val="DC2626"/></a:accent6>
      <a:hlink><a:srgbClr val="004CCD"/></a:hlink>
      <a:folHlink><a:srgbClr val="4F46E5"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="PinShot">
      <a:majorFont><a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="PinShot">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"""

    private const val PPTX_SLIDE_MASTER_XML = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"""

    private const val PPTX_SLIDE_MASTER_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"""

    private const val PPTX_SLIDE_LAYOUT_XML = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"""

    private const val PPTX_SLIDE_LAYOUT_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"""

    private data class PptxSlideEntry(
        val originalIndex: Int,
        val jpegBytes: ByteArray,
        val widthPx: Int,
        val heightPx: Int
    )

    private fun appendPptxTextBoxXml(
        sb: StringBuilder,
        shapeId: Int,
        boxName: String,
        offX: Long,
        offY: Long,
        cx: Long,
        cy: Long,
        text: String,
        fontSzHundredthsPt: Int,
        overlayBackdrop: Boolean
    ) {
        val fillXml = if (overlayBackdrop) {
            """<a:solidFill><a:srgbClr val="FFFFFF"><a:alpha val="90000"/></a:srgbClr></a:solidFill>"""
        } else {
            "<a:noFill/>"
        }
        val lines = text.replace("\r\n", "\n").replace('\r', '\n').split('\n')
        sb.appendLine("      <p:sp>")
        sb.appendLine("        <p:nvSpPr>")
        sb.appendLine("""          <p:cNvPr id="$shapeId" name="${escapeXml(boxName)}"/>""")
        sb.appendLine("""          <p:cNvSpPr txBox="1"/>""")
        sb.appendLine("          <p:nvPr/>")
        sb.appendLine("        </p:nvSpPr>")
        sb.appendLine("        <p:spPr>")
        sb.appendLine("""          <a:xfrm><a:off x="$offX" y="$offY"/><a:ext cx="$cx" cy="$cy"/></a:xfrm>""")
        sb.appendLine("""          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>""")
        sb.appendLine("          $fillXml")
        sb.appendLine("          <a:ln><a:noFill/></a:ln>")
        sb.appendLine("        </p:spPr>")
        sb.appendLine("        <p:txBody>")
        sb.appendLine("""          <a:bodyPr wrap="square" lIns="18288" tIns="9144" rIns="18288" bIns="9144" anchor="ctr"><a:normAutofit/></a:bodyPr>""")
        sb.appendLine("          <a:lstStyle/>")
        for (line in lines) {
            sb.appendLine("          <a:p>")
            sb.appendLine(
                """            <a:r><a:rPr lang="zh-CN" sz="$fontSzHundredthsPt" dirty="0">""" +
                    """<a:solidFill><a:srgbClr val="0F172A"/></a:solidFill>""" +
                    """<a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/>""" +
                    """</a:rPr><a:t>${escapeXml(line)}</a:t></a:r>"""
            )
            sb.appendLine("""            <a:endParaRPr lang="zh-CN" sz="$fontSzHundredthsPt"/>""")
            sb.appendLine("          </a:p>")
        }
        sb.appendLine("        </p:txBody>")
        sb.appendLine("      </p:sp>")
    }

    fun buildPptx(
        title: String,
        slideJpegs: List<Triple<ByteArray, Int, Int>>,
        pageOcrBoxes: List<List<OcrLineBox>> = emptyList(),
        layoutMode: PptxLayoutMode = PptxLayoutMode.EDITABLE_OVERLAY
    ): ByteArray {
        val validSlides = slideJpegs.mapIndexedNotNull { idx, (jpgBytes, wPx, hPx) ->
            val imageReady = layoutMode == PptxLayoutMode.EDITABLE_TEXT_ONLY || jpgBytes.isNotEmpty()
            if (imageReady && wPx > 0 && hPx > 0) PptxSlideEntry(idx, jpgBytes, wPx, hPx) else null
        }
        require(validSlides.isNotEmpty()) { "导出演示文稿需要至少 1 张有效图片" }

        val safeTitle = escapeXml(title.trim().ifEmpty { "演示文稿" })

        val contentTypesXml = buildString(1024) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">""")
            appendLine("""  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>""")
            appendLine("""  <Default Extension="xml" ContentType="application/xml"/>""")
            appendLine("""  <Default Extension="jpg" ContentType="image/jpeg"/>""")
            appendLine("""  <Default Extension="jpeg" ContentType="image/jpeg"/>""")
            appendLine("""  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>""")
            appendLine("""  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>""")
            appendLine("""  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>""")
            appendLine("""  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>""")
            appendLine("""  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>""")
            appendLine("""  <Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>""")
            for (idx in 1..validSlides.size) {
                appendLine("""  <Override PartName="/ppt/slides/slide$idx.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>""")
            }
            append("</Types>")
        }

        val rootRelsXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
</Relationships>"""

        val coreXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>$safeTitle</dc:title>
  <dc:creator>PinShot</dc:creator>
</cp:coreProperties>"""

        val appXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">
  <Application>PinShot</Application>
  <Slides>${validSlides.size}</Slides>
</Properties>"""

        val presXml = buildString(1024) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">""")
            appendLine("""  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster1"/></p:sldMasterIdLst>""")
            appendLine("  <p:sldIdLst>")
            for (idx in 1..validSlides.size) {
                val sldId = 255 + idx
                appendLine("""    <p:sldId id="$sldId" r:id="rIdSlide$idx"/>""")
            }
            appendLine("  </p:sldIdLst>")
            appendLine("""  <p:sldSz cx="$PPTX_SLIDE_CX_EMU" cy="$PPTX_SLIDE_CY_EMU"/>""")
            appendLine("""  <p:notesSz cx="$PPTX_SLIDE_CY_EMU" cy="9144000"/>""")
            append("</p:presentation>")
        }

        val presRelsXml = buildString(1024) {
            appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
            appendLine("""<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
            appendLine("""  <Relationship Id="rIdMaster1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>""")
            for (idx in 1..validSlides.size) {
                appendLine("""  <Relationship Id="rIdSlide$idx" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide$idx.xml"/>""")
            }
            append("</Relationships>")
        }

        val marginEmu = 180_000.0
        val availW = PPTX_SLIDE_CX_EMU.toDouble() - marginEmu * 2.0
        val availH = PPTX_SLIDE_CY_EMU.toDouble() - marginEmu * 2.0

        val baos = ByteArrayOutputStream(16_384)
        ZipOutputStream(baos).use { zos ->
            putUtf8Entry(zos, "[Content_Types].xml", contentTypesXml)
            putUtf8Entry(zos, "_rels/.rels", rootRelsXml)
            putUtf8Entry(zos, "docProps/core.xml", coreXml)
            putUtf8Entry(zos, "docProps/app.xml", appXml)
            putUtf8Entry(zos, "ppt/presentation.xml", presXml)
            putUtf8Entry(zos, "ppt/_rels/presentation.xml.rels", presRelsXml)
            putUtf8Entry(zos, "ppt/slideMasters/slideMaster1.xml", PPTX_SLIDE_MASTER_XML)
            putUtf8Entry(zos, "ppt/slideMasters/_rels/slideMaster1.xml.rels", PPTX_SLIDE_MASTER_RELS)
            putUtf8Entry(zos, "ppt/slideLayouts/slideLayout1.xml", PPTX_SLIDE_LAYOUT_XML)
            putUtf8Entry(zos, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", PPTX_SLIDE_LAYOUT_RELS)
            putUtf8Entry(zos, "ppt/theme/theme1.xml", PPTX_THEME_XML)

            validSlides.forEachIndexed { idx, slide ->
                val num = idx + 1
                val pw = max(1, slide.widthPx).toDouble()
                val ph = max(1, slide.heightPx).toDouble()
                val scale = min(availW / pw, availH / ph)
                val cx = (pw * scale).toLong().coerceIn(914_400L, PPTX_SLIDE_CX_EMU)
                val cy = (ph * scale).toLong().coerceIn(914_400L, PPTX_SLIDE_CY_EMU)
                val offX = (PPTX_SLIDE_CX_EMU - cx) / 2L
                val offY = (PPTX_SLIDE_CY_EMU - cy) / 2L

                val includeImage = layoutMode != PptxLayoutMode.EDITABLE_TEXT_ONLY && slide.jpegBytes.isNotEmpty()
                val boxes = if (layoutMode == PptxLayoutMode.IMAGE_ONLY) {
                    emptyList()
                } else {
                    pageOcrBoxes.getOrNull(slide.originalIndex)
                        .orEmpty()
                        .filter { it.text.isNotBlank() }
                }
                val boxesNormalized = boxes.isNotEmpty() &&
                    boxes.all {
                        it.left in -0.05f..1.05f && it.right in 0f..1.05f &&
                            it.top in -0.05f..1.05f && it.bottom in 0f..1.05f
                    } &&
                    boxes.any { it.right > 0f && it.bottom > 0f } &&
                    (slide.widthPx > 2 || slide.heightPx > 2)

                val slideXml = buildString(4096) {
                    appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
                    appendLine("""<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">""")
                    appendLine("  <p:cSld>")
                    appendLine("    <p:spTree>")
                    appendLine("""      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>""")
                    appendLine("""      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>""")

                    var nextShapeId = 2
                    if (includeImage) {
                        appendLine("      <p:pic>")
                        appendLine("        <p:nvPicPr>")
                        appendLine("""          <p:cNvPr id="$nextShapeId" name="SlideImage$num"/>""")
                        appendLine("""          <p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>""")
                        appendLine("          <p:nvPr/>")
                        appendLine("        </p:nvPicPr>")
                        appendLine("        <p:blipFill>")
                        appendLine("""          <a:blip r:embed="rIdImg1"/>""")
                        appendLine("          <a:stretch><a:fillRect/></a:stretch>")
                        appendLine("        </p:blipFill>")
                        appendLine("        <p:spPr>")
                        appendLine("""          <a:xfrm><a:off x="$offX" y="$offY"/><a:ext cx="$cx" cy="$cy"/></a:xfrm>""")
                        appendLine("""          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>""")
                        appendLine("        </p:spPr>")
                        appendLine("      </p:pic>")
                        nextShapeId++
                    }

                    if (boxes.isNotEmpty()) {
                        val useBackdrop = layoutMode == PptxLayoutMode.EDITABLE_OVERLAY && includeImage
                        boxes.forEachIndexed { bIdx, box ->
                            val nl = (if (boxesNormalized) box.left else box.left / pw.toFloat()).coerceIn(0f, 0.98f)
                            val nt = (if (boxesNormalized) box.top else box.top / ph.toFloat()).coerceIn(0f, 0.98f)
                            val nr = (if (boxesNormalized) box.right else box.right / pw.toFloat()).coerceIn(nl + 0.02f, 1f)
                            val nb = (if (boxesNormalized) box.bottom else box.bottom / ph.toFloat()).coerceIn(nt + 0.015f, 1f)
                            val boxOffX = (offX + (nl * cx).toLong()).coerceIn(0L, PPTX_SLIDE_CX_EMU - 360_000L)
                            val boxOffY = (offY + (nt * cy).toLong()).coerceIn(0L, PPTX_SLIDE_CY_EMU - 180_000L)
                            val boxCx = ((nr - nl) * cx).toLong().coerceIn(360_000L, PPTX_SLIDE_CX_EMU - boxOffX)
                            val boxCy = ((nb - nt) * cy).toLong().coerceIn(180_000L, PPTX_SLIDE_CY_EMU - boxOffY)
                            val fontSz = ((boxCy / 12_700.0) * 0.72 * 100.0).roundToInt().coerceIn(900, 4800)
                            appendPptxTextBoxXml(
                                sb = this,
                                shapeId = nextShapeId++,
                                boxName = "TextBox${bIdx + 1}",
                                offX = boxOffX,
                                offY = boxOffY,
                                cx = boxCx,
                                cy = boxCy,
                                text = box.text.trim(),
                                fontSzHundredthsPt = fontSz,
                                overlayBackdrop = useBackdrop
                            )
                        }
                    } else if (layoutMode == PptxLayoutMode.EDITABLE_TEXT_ONLY) {
                        appendPptxTextBoxXml(
                            sb = this,
                            shapeId = nextShapeId++,
                            boxName = "EmptySlideNotice",
                            offX = offX,
                            offY = offY + cy / 3L,
                            cx = cx.coerceAtLeast(1_800_000L),
                            cy = 600_000L,
                            text = "（第 $num 页未检测到可编辑文字）",
                            fontSzHundredthsPt = 1800,
                            overlayBackdrop = false
                        )
                    }

                    appendLine("    </p:spTree>")
                    appendLine("  </p:cSld>")
                    appendLine("  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>")
                    append("</p:sld>")
                }

                val slideRelsXml = buildString {
                    appendLine("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
                    appendLine("""<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
                    appendLine("""  <Relationship Id="rIdLayout" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>""")
                    if (includeImage) {
                        appendLine("""  <Relationship Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image$num.jpg"/>""")
                    }
                    append("</Relationships>")
                }

                putUtf8Entry(zos, "ppt/slides/slide$num.xml", slideXml)
                putUtf8Entry(zos, "ppt/slides/_rels/slide$num.xml.rels", slideRelsXml)
                if (includeImage) {
                    putBinaryEntry(zos, "ppt/media/image$num.jpg", slide.jpegBytes)
                }
            }
        }
        return baos.toByteArray()
    }
}

// ============================================================================
// Live Edge Stability Tracker (Auto-Shutter Lock After Consecutive Steady Frames)
// ============================================================================
data class LiveEdgeStabilityState(
    val isDocumentDetected: Boolean,
    val stabilityScore: Float,
    val steadyFrameCount: Int,
    val requiredSteadyFrames: Int,
    val shouldAutoCapture: Boolean,
    val lockedQuad: ScanQuad
)

class LiveEdgeStabilityTracker(
    private val requiredSteadyFrames: Int = 3,
    private val minIouThreshold: Float = 0.90f,
    private val maxCornerDrift: Float = 0.035f,
    private val autoCaptureCooldownMs: Long = 2200L
) {
    private var lastQuad: ScanQuad? = null
    private var steadyCount: Int = 0
    private var lastAutoCaptureMs: Long = Long.MIN_VALUE

    @Synchronized
    fun reset() {
        lastQuad = null
        steadyCount = 0
        lastAutoCaptureMs = Long.MIN_VALUE
    }

    @Synchronized
    fun markAutoCaptured(nowMs: Long) {
        lastAutoCaptureMs = nowMs
        steadyCount = 0
    }

    @Synchronized
    fun isInCooldown(nowMs: Long): Boolean {
        if (lastAutoCaptureMs == Long.MIN_VALUE || nowMs == Long.MIN_VALUE) return false
        val elapsed = nowMs - lastAutoCaptureMs
        return elapsed in 0L until autoCaptureCooldownMs
    }

    @Synchronized
    fun cooldownRemainingMs(nowMs: Long): Long {
        if (!isInCooldown(nowMs)) return 0L
        return (autoCaptureCooldownMs - (nowMs - lastAutoCaptureMs)).coerceAtLeast(0L)
    }

    @Synchronized
    fun update(
        quad: ScanQuad,
        isValidDocument: Boolean = true,
        nowMs: Long = Long.MIN_VALUE
    ): LiveEdgeStabilityState {
        val reqFrames = requiredSteadyFrames.coerceAtLeast(1)
        val area = polygonArea(quadToPoints(quad))
        if (!isValidDocument || area < 0.06f) {
            lastQuad = null
            steadyCount = 0
            return LiveEdgeStabilityState(
                isDocumentDetected = false,
                stabilityScore = 0f,
                steadyFrameCount = 0,
                requiredSteadyFrames = reqFrames,
                shouldAutoCapture = false,
                lockedQuad = ScanQuad.FULL
            )
        }

        if (isInCooldown(nowMs)) {
            val prev = lastQuad
            val smoothed = if (prev != null && quadIoU(prev, quad) >= minIouThreshold) {
                blendQuad(prev, quad, 0.35f)
            } else {
                quad
            }
            lastQuad = smoothed
            steadyCount = 0
            return LiveEdgeStabilityState(
                isDocumentDetected = true,
                stabilityScore = 0f,
                steadyFrameCount = 0,
                requiredSteadyFrames = reqFrames,
                shouldAutoCapture = false,
                lockedQuad = smoothed
            )
        }

        val prev = lastQuad
        if (prev == null) {
            lastQuad = quad
            steadyCount = 1
            val score = (1f / reqFrames.toFloat()).coerceIn(0f, 1f)
            return LiveEdgeStabilityState(
                isDocumentDetected = true,
                stabilityScore = score,
                steadyFrameCount = steadyCount,
                requiredSteadyFrames = reqFrames,
                shouldAutoCapture = steadyCount >= reqFrames,
                lockedQuad = quad
            )
        }

        val iou = quadIoU(prev, quad)
        val drift = maxCornerDistance(prev, quad)
        val isSteady = iou >= minIouThreshold && drift <= maxCornerDrift
        if (isSteady) {
            steadyCount += 1
            val blended = blendQuad(prev, quad, 0.35f)
            lastQuad = blended
            val progress = (steadyCount.toFloat() / reqFrames.toFloat()).coerceIn(0f, 1f)
            val score = (progress * 0.65f + iou * 0.35f).coerceIn(0f, 1f)
            return LiveEdgeStabilityState(
                isDocumentDetected = true,
                stabilityScore = score,
                steadyFrameCount = steadyCount,
                requiredSteadyFrames = reqFrames,
                shouldAutoCapture = steadyCount >= reqFrames,
                lockedQuad = blended
            )
        } else {
            lastQuad = quad
            steadyCount = 1
            return LiveEdgeStabilityState(
                isDocumentDetected = true,
                stabilityScore = (iou * 0.45f).coerceIn(0f, 0.5f),
                steadyFrameCount = 1,
                requiredSteadyFrames = reqFrames,
                shouldAutoCapture = false,
                lockedQuad = quad
            )
        }
    }

    companion object {
        private fun quadToPoints(q: ScanQuad): List<NormPoint> = listOf(q.tl, q.tr, q.br, q.bl)

        fun polygonArea(pts: List<NormPoint>): Float {
            if (pts.size < 3) return 0f
            var sum = 0.0
            for (i in pts.indices) {
                val a = pts[i]
                val b = pts[(i + 1) % pts.size]
                sum += a.x.toDouble() * b.y.toDouble() - b.x.toDouble() * a.y.toDouble()
            }
            return (abs(sum) * 0.5).toFloat()
        }

        fun maxCornerDistance(a: ScanQuad, b: ScanQuad): Float {
            val d0 = hypot((a.tl.x - b.tl.x).toDouble(), (a.tl.y - b.tl.y).toDouble())
            val d1 = hypot((a.tr.x - b.tr.x).toDouble(), (a.tr.y - b.tr.y).toDouble())
            val d2 = hypot((a.br.x - b.br.x).toDouble(), (a.br.y - b.br.y).toDouble())
            val d3 = hypot((a.bl.x - b.bl.x).toDouble(), (a.bl.y - b.bl.y).toDouble())
            return maxOf(d0, d1, d2, d3).toFloat()
        }

        private fun ensureCcw(pts: List<NormPoint>): List<NormPoint> {
            var signed = 0.0
            for (i in pts.indices) {
                val a = pts[i]
                val b = pts[(i + 1) % pts.size]
                signed += a.x.toDouble() * b.y.toDouble() - b.x.toDouble() * a.y.toDouble()
            }
            return if (signed < 0.0) pts.reversed() else pts
        }

        private fun clipPolygonByEdge(
            poly: List<NormPoint>,
            edgeStart: NormPoint,
            edgeEnd: NormPoint
        ): List<NormPoint> {
            if (poly.isEmpty()) return emptyList()
            fun isInside(p: NormPoint): Boolean {
                val cross = (edgeEnd.x - edgeStart.x) * (p.y - edgeStart.y) -
                    (edgeEnd.y - edgeStart.y) * (p.x - edgeStart.x)
                return cross >= -1e-6f
            }
            fun intersect(a: NormPoint, b: NormPoint): NormPoint {
                val ax = a.x.toDouble(); val ay = a.y.toDouble()
                val bx = b.x.toDouble(); val by = b.y.toDouble()
                val cx = edgeStart.x.toDouble(); val cy = edgeStart.y.toDouble()
                val dx = edgeEnd.x.toDouble(); val dy = edgeEnd.y.toDouble()
                val denom = (ax - bx) * (cy - dy) - (ay - by) * (cx - dx)
                if (abs(denom) < 1e-12) return a
                val t = ((ax - cx) * (cy - dy) - (ay - cy) * (cx - dx)) / denom
                val tc = t.coerceIn(0.0, 1.0)
                return NormPoint((ax + tc * (bx - ax)).toFloat(), (ay + tc * (by - ay)).toFloat())
            }

            val output = mutableListOf<NormPoint>()
            var prev = poly.last()
            var prevIn = isInside(prev)
            for (cur in poly) {
                val curIn = isInside(cur)
                if (curIn) {
                    if (!prevIn) output.add(intersect(prev, cur))
                    output.add(cur)
                } else if (prevIn) {
                    output.add(intersect(prev, cur))
                }
                prev = cur
                prevIn = curIn
            }
            return output
        }

        fun quadIoU(a: ScanQuad, b: ScanQuad): Float {
            val polyA = ensureCcw(quadToPoints(a))
            val polyB = ensureCcw(quadToPoints(b))
            val areaA = polygonArea(polyA)
            val areaB = polygonArea(polyB)
            if (areaA <= 1e-5f || areaB <= 1e-5f) return 0f
            var clipped = polyA
            for (i in polyB.indices) {
                clipped = clipPolygonByEdge(clipped, polyB[i], polyB[(i + 1) % polyB.size])
                if (clipped.size < 3) return 0f
            }
            val inter = polygonArea(clipped)
            val union = areaA + areaB - inter
            return if (union <= 1e-6f) 0f else (inter / union).coerceIn(0f, 1f)
        }

        private fun blendQuad(a: ScanQuad, b: ScanQuad, alpha: Float): ScanQuad {
            val inv = 1f - alpha
            fun mix(p: NormPoint, q: NormPoint) = NormPoint(p.x * inv + q.x * alpha, p.y * inv + q.y * alpha)
            return ScanQuad(mix(a.tl, b.tl), mix(a.tr, b.tr), mix(a.br, b.br), mix(a.bl, b.bl))
        }
    }
}

// ============================================================================
// Pure-JVM Standard PDF 1.4 Password Encryption & Unlock Engine
// ============================================================================
object PdfSecurityEngine {

    private val PADDING: ByteArray = byteArrayOf(
        0x28, 0xBF.toByte(), 0x4E, 0x5E, 0x4E, 0x75, 0x8A.toByte(), 0x41,
        0x64, 0x00, 0x4E, 0x56, 0xFF.toByte(), 0xFA.toByte(), 0x01, 0x08,
        0x2E, 0x2E, 0x00, 0xB6.toByte(), 0xD0.toByte(), 0x68, 0x3E, 0x80.toByte(),
        0x2F, 0x0C, 0xA9.toByte(), 0xFE.toByte(), 0x64, 0x53, 0x69, 0x7A
    )

    private fun md5(data: ByteArray): ByteArray =
        MessageDigest.getInstance("MD5").digest(data)

    private fun streamCipher(key: ByteArray, data: ByteArray): ByteArray {
        val s = IntArray(256) { it }
        val kLen = max(1, key.size)
        var j = 0
        for (i in 0 until 256) {
            j = (j + s[i] + (key[i % kLen].toInt() and 0xFF)) and 0xFF
            val tmp = s[i]
            s[i] = s[j]
            s[j] = tmp
        }
        val out = ByteArray(data.size)
        var i = 0
        var k = 0
        for (idx in data.indices) {
            i = (i + 1) and 0xFF
            k = (k + s[i]) and 0xFF
            val tmp = s[i]
            s[i] = s[k]
            s[k] = tmp
            val ks = s[(s[i] + s[k]) and 0xFF]
            out[idx] = ((data[idx].toInt() and 0xFF) xor ks).toByte()
        }
        return out
    }

    private fun padPassword(pwd: ByteArray): ByteArray {
        val out = ByteArray(32)
        val take = min(32, pwd.size)
        System.arraycopy(pwd, 0, out, 0, take)
        if (take < 32) {
            System.arraycopy(PADDING, 0, out, take, 32 - take)
        }
        return out
    }

    private fun int32Le(v: Int): ByteArray = byteArrayOf(
        (v and 0xFF).toByte(),
        ((v ushr 8) and 0xFF).toByte(),
        ((v ushr 16) and 0xFF).toByte(),
        ((v ushr 24) and 0xFF).toByte()
    )

    private fun toHexUpper(bytes: ByteArray): String {
        val chars = "0123456789ABCDEF"
        val sb = StringBuilder(bytes.size * 2)
        for (b in bytes) {
            val v = b.toInt() and 0xFF
            sb.append(chars[v ushr 4])
            sb.append(chars[v and 0x0F])
        }
        return sb.toString()
    }

    private fun fromHex(hex: String): ByteArray {
        val clean = hex.trim().replace(Regex("""\s+"""), "")
        val len = clean.length / 2
        val out = ByteArray(len)
        for (i in 0 until len) {
            val hi = Character.digit(clean[i * 2], 16)
            val lo = Character.digit(clean[i * 2 + 1], 16)
            if (hi < 0 || lo < 0) return ByteArray(0)
            out[i] = ((hi shl 4) or lo).toByte()
        }
        return out
    }

    private fun deriveFileKey(
        password: String,
        oEntry: ByteArray,
        permissions: Int,
        fileId: ByteArray,
        revision: Int,
        keyLenBytes: Int
    ): ByteArray {
        val padded = padPassword(password.toByteArray(StandardCharsets.ISO_8859_1))
        val buf = ByteArrayOutputStream(32 + oEntry.size + 4 + fileId.size)
        buf.write(padded)
        buf.write(oEntry)
        buf.write(int32Le(permissions))
        buf.write(fileId)
        var hash = md5(buf.toByteArray())
        if (revision >= 3) {
            for (round in 0 until 50) {
                hash = md5(hash.copyOf(keyLenBytes))
            }
        }
        return hash.copyOf(keyLenBytes)
    }

    private fun objectKey(fileKey: ByteArray, objNum: Int): ByteArray {
        val seed = ByteArray(fileKey.size + 5)
        System.arraycopy(fileKey, 0, seed, 0, fileKey.size)
        seed[fileKey.size] = (objNum and 0xFF).toByte()
        seed[fileKey.size + 1] = ((objNum ushr 8) and 0xFF).toByte()
        seed[fileKey.size + 2] = ((objNum ushr 16) and 0xFF).toByte()
        seed[fileKey.size + 3] = 0
        seed[fileKey.size + 4] = 0
        val outLen = min(16, fileKey.size + 5)
        return md5(seed).copyOf(outLen)
    }

    fun buildEncryptedPdfFromJpegs(
        pages: List<PdfPageInput>,
        userPassword: String,
        ownerPassword: String = userPassword,
        mode: PdfPageSizeMode = PdfPageSizeMode.FIT_IMAGE,
        marginPt: Double = 24.0
    ): Result<ByteArray> = runCatching {
        val cleanPwd = userPassword.trim()
        if (cleanPwd.isEmpty()) {
            return@runCatching Pdf14Exporter.buildPdfFromJpegs(pages, mode, marginPt).getOrThrow()
        }
        if (pages.isEmpty()) error("PDF 导出需要至少 1 张图片")
        if (pages.size > Pdf14Exporter.MAX_PDF_PAGES) error("单次最多支持导出 ${Pdf14Exporter.MAX_PDF_PAGES} 页 PDF")

        val seedOut = ByteArrayOutputStream(96)
        seedOut.write("PinShotPdfSec14:".toByteArray(StandardCharsets.ISO_8859_1))
        seedOut.write(int32Le(pages.size))
        var estimatedBytes = 2048
        pages.forEachIndexed { idx, p ->
            if (p.widthPx <= 0 || p.heightPx <= 0) error("第 ${idx + 1} 页图片尺寸无效")
            if (p.jpegBytes.size < 4 || (p.jpegBytes[0].toInt() and 0xFF) != 0xFF || (p.jpegBytes[1].toInt() and 0xFF) != 0xD8) {
                error("第 ${idx + 1} 页不是有效的 JPEG 图像数据")
            }
            estimatedBytes += p.jpegBytes.size + 512
            if (idx == 0) seedOut.write(p.jpegBytes, 0, min(32, p.jpegBytes.size))
            seedOut.write(int32Le(p.widthPx))
            seedOut.write(int32Le(p.heightPx))
        }

        val fileId = md5(seedOut.toByteArray())
        val permissions = -4
        val userPadded = padPassword(cleanPwd.toByteArray(StandardCharsets.ISO_8859_1))
        val ownerPadded = padPassword(ownerPassword.trim().ifEmpty { cleanPwd }.toByteArray(StandardCharsets.ISO_8859_1))

        // Algorithm 3.3 -> /O (32 bytes, R=3 128-bit)
        var oHash = md5(ownerPadded)
        for (r in 0 until 50) oHash = md5(oHash)
        var oVal = streamCipher(oHash, userPadded)
        for (round in 1..19) {
            val rKey = ByteArray(16) { k -> ((oHash[k].toInt() and 0xFF) xor round).toByte() }
            oVal = streamCipher(rKey, oVal)
        }

        // Algorithm 3.2 -> file encryption key (16 bytes)
        val fileKey = deriveFileKey(cleanPwd, oVal, permissions, fileId, revision = 3, keyLenBytes = 16)

        // Algorithm 3.5 -> /U (32 bytes, R=3 128-bit)
        val uSeed = ByteArray(48)
        System.arraycopy(PADDING, 0, uSeed, 0, 32)
        System.arraycopy(fileId, 0, uSeed, 32, 16)
        var uEnc = streamCipher(fileKey, md5(uSeed))
        for (round in 1..19) {
            val rKey = ByteArray(16) { k -> ((fileKey[k].toInt() and 0xFF) xor round).toByte() }
            uEnc = streamCipher(rKey, uEnc)
        }
        val uVal = ByteArray(32)
        System.arraycopy(uEnc, 0, uVal, 0, 16)
        System.arraycopy(PADDING, 0, uVal, 16, 16)

        val baseObjects = 2 + pages.size * 3
        val encryptId = baseObjects + 1
        val totalObjects = encryptId
        val offsets = IntArray(totalObjects + 1)
        val out = ByteArrayOutputStream(estimatedBytes)
        fun writeAscii(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))

        out.write(byteArrayOf('%'.code.toByte(), 'P'.code.toByte(), 'D'.code.toByte(), 'F'.code.toByte(), '-'.code.toByte(), '1'.code.toByte(), '.'.code.toByte(), '4'.code.toByte(), '\n'.code.toByte(), '%'.code.toByte(), 0xE2.toByte(), 0xE3.toByte(), 0xCF.toByte(), 0xD3.toByte(), '\n'.code.toByte()))
        offsets[1] = out.size()
        writeAscii("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")

        offsets[2] = out.size()
        val kids = (pages.indices).joinToString(" ") { "${3 + it * 3} 0 R" }
        writeAscii("2 0 obj\n<< /Type /Pages /Kids [$kids] /Count ${pages.size} >>\nendobj\n")

        pages.forEachIndexed { idx, p ->
            val pageId = 3 + idx * 3
            val imgId = pageId + 1
            val contentId = pageId + 2
            val g = Pdf14Exporter.computePageGeometry(p.widthPx, p.heightPx, mode, marginPt)

            offsets[pageId] = out.size()
            writeAscii(
                String.format(
                    Locale.ROOT,
                    "%d 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.2f %.2f] /Resources << /XObject << /Im0 %d 0 R >> /ProcSet [/PDF /ImageC] >> /Contents %d 0 R >>\nendobj\n",
                    pageId, g.pageWidthPt, g.pageHeightPt, imgId, contentId
                )
            )

            val encImg = streamCipher(objectKey(fileKey, imgId), p.jpegBytes)
            offsets[imgId] = out.size()
            writeAscii("$imgId 0 obj\n<< /Type /XObject /Subtype /Image /Width ${p.widthPx} /Height ${p.heightPx} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${encImg.size} >>\nstream\n")
            out.write(encImg)
            writeAscii("\nendstream\nendobj\n")

            val rawContent = String.format(
                Locale.ROOT,
                "q\n%.2f 0 0 %.2f %.2f %.2f cm\n/Im0 Do\nQ\n",
                g.drawWidthPt, g.drawHeightPt, g.drawXPt, g.drawYPt
            ).toByteArray(StandardCharsets.ISO_8859_1)
            val encContent = streamCipher(objectKey(fileKey, contentId), rawContent)
            offsets[contentId] = out.size()
            writeAscii("$contentId 0 obj\n<< /Length ${encContent.size} >>\nstream\n")
            out.write(encContent)
            writeAscii("\nendstream\nendobj\n")
        }

        offsets[encryptId] = out.size()
        writeAscii("$encryptId 0 obj\n<< /Filter /Standard /V 2 /R 3 /Length 128 /P $permissions /O <${toHexUpper(oVal)}> /U <${toHexUpper(uVal)}> >>\nendobj\n")

        val xrefOffset = out.size()
        writeAscii("xref\n0 ${totalObjects + 1}\n")
        writeAscii("0000000000 65535 f \n")
        for (i in 1..totalObjects) {
            writeAscii(String.format(Locale.ROOT, "%010d 00000 n \n", offsets[i]))
        }
        val idHex = toHexUpper(fileId)
        writeAscii("trailer\n<< /Size ${totalObjects + 1} /Root 1 0 R /Encrypt $encryptId 0 R /ID [<$idHex> <$idHex>] >>\nstartxref\n$xrefOffset\n%%EOF\n")
        out.toByteArray()
    }

    private data class ParsedEncryptMeta(
        val revision: Int,
        val keyLenBytes: Int,
        val permissions: Int,
        val oEntry: ByteArray,
        val uEntry: ByteArray,
        val fileId: ByteArray
    )

    private fun parseEncryptMeta(pdfBytes: ByteArray): ParsedEncryptMeta? {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        if (!latin.contains("/Encrypt")) return null
        val encryptDict = Regex("""\d+\s+0\s+obj\b(?:(?!\bendobj\b)[\s\S])*?/Filter\s*/Standard(?:(?!\bendobj\b)[\s\S])*?\bendobj\b""")
            .find(latin)?.value ?: return null
        val rVal = Regex("""/R\s+(\d+)""").find(encryptDict)?.groupValues?.get(1)?.toIntOrNull() ?: return null
        val lenBits = Regex("""/Length\s+(\d+)""").find(encryptDict)?.groupValues?.get(1)?.toIntOrNull() ?: if (rVal >= 3) 128 else 40
        val pVal = Regex("""/P\s+(-?\d+)""").find(encryptDict)?.groupValues?.get(1)?.toIntOrNull() ?: return null
        val oHex = Regex("""/O\s*<([0-9A-Fa-f\s]+)>""").find(encryptDict)?.groupValues?.get(1) ?: return null
        val uHex = Regex("""/U\s*<([0-9A-Fa-f\s]+)>""").find(encryptDict)?.groupValues?.get(1) ?: return null
        val idHex = Regex("""/ID\s*\[\s*<([0-9A-Fa-f\s]+)>""").find(latin)?.groupValues?.get(1) ?: return null
        val oBytes = fromHex(oHex)
        val uBytes = fromHex(uHex)
        val idBytes = fromHex(idHex)
        if (oBytes.size != 32 || uBytes.size != 32 || idBytes.isEmpty()) return null
        return ParsedEncryptMeta(
            revision = rVal,
            keyLenBytes = (lenBits / 8).coerceIn(5, 16),
            permissions = pVal,
            oEntry = oBytes,
            uEntry = uBytes,
            fileId = idBytes
        )
    }

    fun verifyPdfUserPassword(pdfBytes: ByteArray, password: String): Boolean {
        val meta = parseEncryptMeta(pdfBytes)
        if (meta == null) {
            return DocUltimateV18Engine.verifyModernPdfPassword(pdfBytes, password)
        }
        val fileKey = deriveFileKey(password, meta.oEntry, meta.permissions, meta.fileId, meta.revision, meta.keyLenBytes)
        return if (meta.revision >= 3) {
            val uSeed = ByteArray(32 + meta.fileId.size)
            System.arraycopy(PADDING, 0, uSeed, 0, 32)
            System.arraycopy(meta.fileId, 0, uSeed, 32, meta.fileId.size)
            var uCheck = streamCipher(fileKey, md5(uSeed))
            for (round in 1..19) {
                val rKey = ByteArray(fileKey.size) { k -> ((fileKey[k].toInt() and 0xFF) xor round).toByte() }
                uCheck = streamCipher(rKey, uCheck)
            }
            (0 until 16).all { i -> uCheck[i] == meta.uEntry[i] }
        } else {
            val uCheck = streamCipher(fileKey, PADDING)
            uCheck.contentEquals(meta.uEntry)
        }
    }

    /**
     * Unlocks PDF 1.4 (RC4 40/128-bit), PDF 1.6 (V=4, R=4 AES-128-CBC / RC4-128),
     * PDF 1.7 Ext3 (V=5, R=5 AES-256-CBC), and PDF 2.0 (V=5, R=6 Algorithm 2.B AES-256-CBC)
     * including inline `/Encrypt << ... >>` dictionaries.
     */
    fun decryptStandardPdf14Streams(pdfBytes: ByteArray, password: String): Result<ByteArray> = runCatching {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        if (!latin.contains("/Encrypt")) {
            return@runCatching pdfBytes
        }
        val modern = DocUltimateV18Engine.parseModernEncryptDict(pdfBytes)
        if (modern != null && (modern.version >= 4 || modern.revision >= 4 || modern.isInlineTrailerDict)) {
            return@runCatching DocUltimateV18Engine.decryptModernPdfStreams(pdfBytes, password).getOrThrow()
        }
        val meta = parseEncryptMeta(pdfBytes)
            ?: return@runCatching DocUltimateV18Engine.decryptModernPdfStreams(pdfBytes, password).getOrThrow()
        if (!verifyPdfUserPassword(pdfBytes, password)) {
            error("PDF 打开密码不正确，请检查后重试")
        }
        val fileKey = deriveFileKey(password, meta.oEntry, meta.permissions, meta.fileId, meta.revision, meta.keyLenBytes)

        // Extract and decrypt every image XObject stream (/Subtype /Image ... /Filter /DCTDecode)
        // Guard against crossing `endobj` so non-stream objects (1 0 obj, 2 0 obj, etc.) are never spanned.
        val objRegex = Regex("""(\d+)\s+0\s+obj\s*<<((?:(?!\bendobj\b)[\s\S])*?)>>\s*stream\r?\n""")
        val recoveredPages = mutableListOf<PdfPageInput>()
        for (match in objRegex.findAll(latin)) {
            val objNum = match.groupValues[1].toIntOrNull() ?: continue
            val dict = match.groupValues[2]
            if (!dict.contains("/DCTDecode")) continue
            val w = Regex("""/Width\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
            val h = Regex("""/Height\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
            val len = Regex("""/Length\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
            val streamStart = match.range.last + 1
            if (streamStart < 0 || streamStart + len > pdfBytes.size) continue
            val encryptedSlice = pdfBytes.copyOfRange(streamStart, streamStart + len)
            val plainJpeg = streamCipher(objectKey(fileKey, objNum), encryptedSlice)
            if (plainJpeg.size >= 4 && (plainJpeg[0].toInt() and 0xFF) == 0xFF && (plainJpeg[1].toInt() and 0xFF) == 0xD8) {
                recoveredPages.add(PdfPageInput(w, h, plainJpeg))
            }
        }
        if (recoveredPages.isEmpty()) {
            return@runCatching DocUltimateV18Engine.decryptModernPdfStreams(pdfBytes, password).getOrThrow()
        }
        Pdf14Exporter.buildPdfFromJpegs(recoveredPages, PdfPageSizeMode.FIT_IMAGE, marginPt = 0.0).getOrThrow()
    }
}

// ============================================================================
// Pure-JVM Cloud Drive OpenAPI JSON Parsers (Aliyun Drive & Baidu Netdisk)
// ============================================================================
data class AliyunDriveInfo(
    val userId: String,
    val defaultDriveId: String,
    val resourceDriveId: String,
    val backupDriveId: String
) {
    val preferredDriveId: String
        get() = resourceDriveId.ifBlank { defaultDriveId.ifBlank { backupDriveId } }
}

data class AliyunUploadPart(
    val partNumber: Int,
    val uploadUrl: String
)

data class AliyunUploadSession(
    val fileId: String,
    val uploadId: String,
    val rapidUpload: Boolean,
    val parts: List<AliyunUploadPart>
)

data class CloudDrivePageResult(
    val items: List<CloudDriveDocItem>,
    val nextCursor: String = ""
)

data class BaiduPrecreateResult(
    val errno: Int,
    val uploadId: String,
    val returnType: Int,
    val blockIndices: List<Int>,
    val path: String
)

object CloudDriveOpenApiParser {
    const val ALIYUN_OPENAPI_BASE = "https://openapi.alipan.com"
    const val BAIDU_XPAN_BASE = "https://pan.baidu.com"
    const val BAIDU_PCS_BASE = "https://d.pcs.baidu.com"

    fun isAliyunOpenApiEndpoint(endpoint: String): Boolean {
        val t = endpoint.trim().lowercase(Locale.ROOT)
        if (t.isEmpty()) return true
        return t.contains("alipan.com") || t.contains("aliyundrive.com")
    }

    fun isBaiduOpenApiEndpoint(endpoint: String): Boolean {
        val t = endpoint.trim().lowercase(Locale.ROOT)
        if (t.isEmpty()) return true
        return t.contains("pan.baidu.com") || t.contains("pcs.baidu.com") || t.contains("openapi.baidu.com")
    }

    fun guessDocMimeType(ext: String, isDirectory: Boolean): String {
        if (isDirectory) return "inode/directory"
        return when (ext.lowercase(Locale.ROOT).trimStart('.')) {
            "pdf" -> "application/pdf"
            "docx" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            "doc" -> "application/msword"
            "xlsx" -> "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            "xls" -> "application/vnd.ms-excel"
            "pptx" -> "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            "ppt" -> "application/vnd.ms-powerpoint"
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

    private fun parseIso8601Ms(raw: String?): Long {
        val s = raw?.trim().orEmpty()
        if (s.isEmpty()) return 0L
        return runCatching { Instant.parse(s).toEpochMilli() }.getOrDefault(0L)
    }

    private fun extractAliyunErrorMessage(obj: JSONObject): String? {
        val code = obj.optString("code", "").trim()
        if (code.isEmpty()) return null
        val msg = obj.optString("message", "").trim()
        return when {
            code.contains("AccessTokenInvalid", ignoreCase = true) ||
                code.contains("AccessTokenExpired", ignoreCase = true) ->
                "阿里云盘访问令牌已失效或过期，请重新更新 Access Token"
            code.contains("NotFound", ignoreCase = true) ->
                "阿里云盘指定目录或文件不存在"
            msg.isNotEmpty() -> "阿里云盘接口错误 ($code)：$msg"
            else -> "阿里云盘接口错误 ($code)"
        }
    }

    fun parseAliyunDriveInfoJson(json: String): Result<AliyunDriveInfo> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        extractAliyunErrorMessage(obj)?.let { error(it) }
        val info = AliyunDriveInfo(
            userId = obj.optString("user_id", "").trim(),
            defaultDriveId = obj.optString("default_drive_id", "").trim(),
            resourceDriveId = obj.optString("resource_drive_id", "").trim(),
            backupDriveId = obj.optString("backup_drive_id", "").trim()
        )
        if (info.preferredDriveId.isEmpty()) {
            error("未能获取阿里云盘空间 ID，请核对 Access Token 权限")
        }
        info
    }

    fun parseAliyunFileListJson(
        json: String,
        sourceId: String,
        currentDir: String
    ): Result<CloudDrivePageResult> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        extractAliyunErrorMessage(obj)?.let { error(it) }
        val arr = obj.optJSONArray("items") ?: JSONArray()
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: continue
            val fileId = item.optString("file_id", "").trim()
            val name = item.optString("name", "").trim()
            if (fileId.isEmpty() || name.isEmpty()) continue
            val type = item.optString("type", "file").lowercase(Locale.ROOT)
            val isDir = type == "folder"
            val childPath = if (normDir == "/") "/$name" else "$normDir/$name"
            val ext = if (isDir) {
                ""
            } else {
                item.optString("file_extension", "")
                    .ifBlank { name.substringAfterLast('.', "") }
                    .lowercase(Locale.ROOT)
            }
            val size = if (isDir) 0L else item.optLong("size", 0L).coerceAtLeast(0L)
            val modMs = parseIso8601Ms(item.optString("updated_at", item.optString("created_at", "")))
            val mime = item.optString("mime_type", "").trim()
                .ifEmpty { guessDocMimeType(ext, isDir) }
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_ali_$fileId",
                    sourceId = sourceId,
                    name = name,
                    remotePath = childPath,
                    isDirectory = isDir,
                    sizeBytes = size,
                    modifiedMs = modMs,
                    mimeType = mime,
                    extension = ext,
                    providerFileId = fileId
                )
            )
        }
        val sorted = out.sortedWith(
            compareByDescending<CloudDriveDocItem> { it.isDirectory }
                .thenBy { it.name.lowercase(Locale.ROOT) }
        )
        CloudDrivePageResult(
            items = sorted,
            nextCursor = obj.optString("next_marker", "").trim()
        )
    }

    fun parseAliyunDownloadUrlJson(json: String): Result<String> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        extractAliyunErrorMessage(obj)?.let { error(it) }
        val url = obj.optString("url", "").trim()
        if (!url.startsWith("https://", ignoreCase = true) && !url.startsWith("http://", ignoreCase = true)) {
            error("阿里云盘未返回有效文件下载地址")
        }
        url
    }

    fun parseAliyunCreateUploadJson(json: String): Result<AliyunUploadSession> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        extractAliyunErrorMessage(obj)?.let { error(it) }
        val fileId = obj.optString("file_id", "").trim()
        val uploadId = obj.optString("upload_id", "").trim()
        val rapid = obj.optBoolean("rapid_upload", false)
        val partsArr = obj.optJSONArray("part_info_list") ?: JSONArray()
        val parts = mutableListOf<AliyunUploadPart>()
        for (i in 0 until partsArr.length()) {
            val po = partsArr.optJSONObject(i) ?: continue
            val pNum = po.optInt("part_number", i + 1)
            val uUrl = po.optString("upload_url", "").trim()
            if (uUrl.isNotEmpty()) {
                parts.add(AliyunUploadPart(partNumber = pNum, uploadUrl = uUrl))
            }
        }
        if (fileId.isEmpty()) error("阿里云盘创建上传任务失败：缺少文件 ID")
        AliyunUploadSession(
            fileId = fileId,
            uploadId = uploadId,
            rapidUpload = rapid,
            parts = parts
        )
    }

    fun baiduErrnoMessage(errno: Int): String = when (errno) {
        0 -> "成功"
        -6 -> "百度网盘访问令牌无效或已过期，请更新 Access Token"
        -7 -> "文件名包含非法字符，请修改后重试"
        -8 -> "百度网盘目标位置已存在同名文件"
        -9 -> "百度网盘目标目录不存在，请检查起始路径（默认 /apps/PinShot）"
        2 -> "百度网盘请求参数有误，请核对路径与授权范围"
        111 -> "百度网盘访问令牌已过期，请重新授权"
        31034 -> "百度网盘接口触发频控，请稍后再试"
        31066 -> "百度网盘文件不存在或已被移动"
        else -> "百度网盘接口返回错误码 $errno"
    }

    fun parseBaiduFileListJson(
        json: String,
        sourceId: String,
        rootPrefix: String = "/"
    ): Result<List<CloudDriveDocItem>> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val errno = obj.optInt("errno", 0)
        if (errno != 0) error(baiduErrnoMessage(errno))
        val normRoot = DocScannerAlgorithms.normalizeRemoteDir(rootPrefix)
        val arr = obj.optJSONArray("list") ?: JSONArray()
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: continue
            val fsId = item.optLong("fs_id", 0L)
            val fullPath = DocScannerAlgorithms.normalizeRemoteDir(item.optString("path", ""))
            val name = item.optString("server_filename", "").trim()
                .ifEmpty { fullPath.substringAfterLast('/') }
            if (name.isEmpty()) continue
            val isDir = item.optInt("isdir", 0) == 1
            val logicalPath = when {
                normRoot == "/" -> fullPath
                fullPath.equals(normRoot, ignoreCase = true) -> "/"
                fullPath.startsWith("$normRoot/", ignoreCase = true) ->
                    DocScannerAlgorithms.normalizeRemoteDir(fullPath.substring(normRoot.length))
                else -> fullPath
            }
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val size = if (isDir) 0L else item.optLong("size", 0L).coerceAtLeast(0L)
            val modSec = item.optLong("server_mtime", item.optLong("local_mtime", 0L))
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_bd_${if (fsId != 0L) fsId.toString() else fullPath.hashCode().toString()}",
                    sourceId = sourceId,
                    name = name,
                    remotePath = logicalPath,
                    isDirectory = isDir,
                    sizeBytes = size,
                    modifiedMs = if (modSec > 0L) modSec * 1000L else 0L,
                    mimeType = guessDocMimeType(ext, isDir),
                    extension = ext,
                    providerFileId = if (fsId != 0L) fsId.toString() else ""
                )
            )
        }
        out.sortedWith(
            compareByDescending<CloudDriveDocItem> { it.isDirectory }
                .thenBy { it.name.lowercase(Locale.ROOT) }
        )
    }

    fun parseBaiduFileMetasDownloadUrlJson(json: String): Result<String> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val errno = obj.optInt("errno", 0)
        if (errno != 0) error(baiduErrnoMessage(errno))
        val arr = obj.optJSONArray("list") ?: JSONArray()
        if (arr.length() == 0) error("百度网盘未返回该文件的下载元信息")
        val first = arr.getJSONObject(0)
        val dlink = first.optString("dlink", "").trim()
        if (!dlink.startsWith("https://", ignoreCase = true) && !dlink.startsWith("http://", ignoreCase = true)) {
            error("百度网盘未返回有效文件下载链接（请确认授权含基础读取权限）")
        }
        dlink
    }

    fun parseBaiduPrecreateJson(json: String): Result<BaiduPrecreateResult> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val errno = obj.optInt("errno", 0)
        if (errno != 0) error(baiduErrnoMessage(errno))
        val blockArr = obj.optJSONArray("block_list") ?: JSONArray()
        val blocks = buildList {
            for (i in 0 until blockArr.length()) {
                add(blockArr.optInt(i, i))
            }
        }
        BaiduPrecreateResult(
            errno = errno,
            uploadId = obj.optString("uploadid", "").trim(),
            returnType = obj.optInt("return_type", 1),
            blockIndices = blocks,
            path = obj.optString("path", "").trim()
        )
    }

    fun parseBaiduCreateResultJson(json: String): Result<String> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val errno = obj.optInt("errno", 0)
        if (errno != 0) error(baiduErrnoMessage(errno))
        obj.optString("path", "").trim().ifEmpty { "/" }
    }

    private fun toHex(bytes: ByteArray, upper: Boolean): String {
        val alphabet = if (upper) "0123456789ABCDEF" else "0123456789abcdef"
        val sb = StringBuilder(bytes.size * 2)
        for (b in bytes) {
            val v = b.toInt() and 0xFF
            sb.append(alphabet[v ushr 4])
            sb.append(alphabet[v and 0x0F])
        }
        return sb.toString()
    }

    fun sha1HexUpper(bytes: ByteArray): String =
        toHex(MessageDigest.getInstance("SHA-1").digest(bytes), upper = true)

    fun computeBaiduBlockMd5List(bytes: ByteArray, chunkSize: Int = 4 * 1024 * 1024): List<String> {
        val step = chunkSize.coerceAtLeast(1024)
        if (bytes.isEmpty()) {
            return listOf(toHex(MessageDigest.getInstance("MD5").digest(ByteArray(0)), upper = false))
        }
        val out = mutableListOf<String>()
        var offset = 0
        while (offset < bytes.size) {
            val len = min(step, bytes.size - offset)
            val md = MessageDigest.getInstance("MD5")
            md.update(bytes, offset, len)
            out.add(toHex(md.digest(), upper = false))
            offset += len
        }
        return out
    }
}
