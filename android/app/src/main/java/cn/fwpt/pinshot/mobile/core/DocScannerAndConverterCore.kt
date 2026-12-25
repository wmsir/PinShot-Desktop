package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets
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
    REMOVE_HANDWRITING("试卷去手写"),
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
    val columnCount: Int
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
    val charCount: Int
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
    val extension: String
)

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

    fun reconstructParagraphs(lines: List<OcrLineBox>): String {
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
        val rows = clusterVisualRows(lines)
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

        // Establish column grid starting from the rows with the most cells
        val rowIndicesByDensity = expandedRows.indices.sortedByDescending { expandedRows[it].size }
        val rowAssignments = Array(expandedRows.size) { mutableListOf<Pair<ColumnBucket, String>>() }

        for (rIdx in rowIndicesByDensity) {
            val cells = expandedRows[rIdx]
            val usedBuckets = mutableSetOf<ColumnBucket>()
            for (cell in cells) {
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
                rowAssignments[rIdx].add(chosen to cell.text.trim())
            }
        }

        if (buckets.size < 2) return null
        val orderedBuckets = buckets.sortedBy { it.center }
        val bucketIndex = orderedBuckets.withIndex().associate { (i, b) -> b to i }
        val colCount = orderedBuckets.size

        val grid = expandedRows.indices.map { rIdx ->
            val arr = Array(colCount) { "" }
            for ((bucket, txt) in rowAssignments[rIdx]) {
                val c = bucketIndex[bucket] ?: continue
                arr[c] = if (arr[c].isEmpty()) txt else "${arr[c]} $txt"
            }
            arr.toList()
        }.filter { row -> row.any { it.isNotBlank() } }

        if (grid.size < 2 || colCount < 2) return null
        return RecognizedTable(rows = grid, columnCount = colCount)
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
        embeddedPageJpegs: List<Triple<ByteArray, Int, Int>> = emptyList()
    ): ByteArray {
        val validImages = embeddedPageJpegs.filter { it.first.isNotEmpty() }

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
                val lines = para.replace("\r\n", "\n").replace('\r', '\n').split('\n')
                appendLine("    <w:p>")
                appendLine("""      <w:pPr><w:spacing w:after="120" w:line="320" w:lineRule="auto"/></w:pPr>""")
                lines.forEachIndexed { lIdx, seg ->
                    if (lIdx > 0) appendLine("      <w:r><w:br/></w:r>")
                    appendLine("""      <w:r><w:t xml:space="preserve">${escapeXml(seg)}</w:t></w:r>""")
                }
                appendLine("    </w:p>")
            }

            for (tbl in tables) {
                if (tbl.rows.isEmpty()) continue
                val cols = max(tbl.columnCount, tbl.rows.maxOfOrNull { it.size } ?: 0).coerceAtLeast(1)
                appendLine("    <w:tbl>")
                appendLine(
                    """      <w:tblPr>""" +
                        """<w:tblW w:w="9638" w:type="dxa"/>""" +
                        """<w:tblBorders>""" +
                        """<w:top w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:left w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:bottom w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:right w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:insideH w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """<w:insideV w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>""" +
                        """</w:tblBorders>""" +
                        """</w:tblPr>"""
                )
                val cellWidthDxa = (9638 / cols).coerceAtLeast(400)
                tbl.rows.forEachIndexed { rIdx, row ->
                    appendLine("      <w:tr>")
                    for (c in 0 until cols) {
                        val cellText = row.getOrNull(c).orEmpty()
                        appendLine("        <w:tc>")
                        if (rIdx == 0) {
                            appendLine("""          <w:tcPr><w:tcW w:w="$cellWidthDxa" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="F1F5F9"/></w:tcPr>""")
                            appendLine("""          <w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">${escapeXml(cellText)}</w:t></w:r></w:p>""")
                        } else {
                            appendLine("""          <w:tcPr><w:tcW w:w="$cellWidthDxa" w:type="dxa"/></w:tcPr>""")
                            appendLine("""          <w:p><w:r><w:t xml:space="preserve">${escapeXml(cellText)}</w:t></w:r></w:p>""")
                        }
                        appendLine("        </w:tc>")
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

            appendLine("""    <w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>""")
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

        val worksheetXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <dimension ref="$dimensionRef"/>
  <sheetViews><sheetView workbookViewId="0"/></sheetViews>
  <sheetFormatPr defaultRowHeight="20"/>
$colsXml
  <sheetData>
$sheetDataXml  </sheetData>
</worksheet>"""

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
}
