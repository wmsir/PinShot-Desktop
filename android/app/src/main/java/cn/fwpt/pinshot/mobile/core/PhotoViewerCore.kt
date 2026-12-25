package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayOutputStream
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

enum class ViewerBackdropMode(val label: String, val bgHex: Long) {
    OBSIDIAN("暗夜护眼", 0xFF0E1117L),
    NEUTRAL("中性影灰", 0xFF2B303BL),
    LIGHT("纯净亮白", 0xFFF3F5F8L),
    CHECKER("透明棋盘", 0xFF1F2937L)
}

enum class ViewerSortField(val label: String) {
    NAME("文件名"),
    MODIFIED("修改时间"),
    SIZE("文件大小"),
    FORMAT("格式")
}

enum class CollageTemplateId(val label: String, val cellCount: Int) {
    GRID_2_H("2图左右", 2),
    GRID_2_V("2图上下", 2),
    GRID_3_COLS("3图三联", 3),
    GRID_1_PLUS_2("1大+2小", 3),
    GRID_2X2("4宫格", 4),
    VERTICAL_STRIP("竖向长条", 4),
    GRID_3X2("6宫格", 6),
    GRID_3X3("9宫格", 9)
}

enum class IdPhotoPreset(val label: String, val widthPx: Int, val heightPx: Int, val desc: String) {
    ONE_INCH("标准1寸", 295, 413, "25×35mm"),
    SMALL_ONE_INCH("小1寸", 260, 378, "22×32mm"),
    TWO_INCH("标准2寸", 413, 579, "35×49mm"),
    SMALL_TWO_INCH("小2寸", 413, 531, "35×45mm"),
    VISA_SQUARE("美签51×51", 600, 600, "51×51mm")
}

enum class CutoutBackdropPreset(val label: String, val rgb: IntArray?) {
    TRANSPARENT("透明PNG", null),
    WHITE("证件纯白", intArrayOf(255, 255, 255)),
    ID_BLUE("经典证件蓝", intArrayOf(67, 142, 219)),
    ID_RED("标准证件红", intArrayOf(217, 45, 32)),
    BUSINESS_GRAY("高级灰", intArrayOf(148, 163, 184))
}

data class PhotoViewerAlbumItem(
    val id: String,
    val uriString: String,
    val displayName: String,
    val bucketName: String = "相册",
    val formatLabel: String = "JPG",
    val sizeBytes: Long = 0L,
    val modifiedSec: Long = 0L,
    val width: Int = 0,
    val height: Int = 0,
    val isPdf: Boolean = false
)

data class PhotoExifInfo(
    val hasExif: Boolean = false,
    val cameraMake: String = "",
    val cameraModel: String = "",
    val dateTaken: String = "",
    val exposureTime: String = "",
    val fNumber: String = "",
    val iso: String = "",
    val focalLength: String = "",
    val flash: String = "",
    val whiteBalance: String = "",
    val gpsLat: Double? = null,
    val gpsLon: Double? = null
)

data class PhotoHistogram(
    val r: IntArray,
    val g: IntArray,
    val b: IntArray,
    val luma: IntArray,
    val maxCount: Int
)

data class MinimapViewport(
    val visible: Boolean,
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float
)

data class CollageSlotRect(
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float
)

data class DuplicateProbe(
    val id: String,
    val uriString: String,
    val displayName: String,
    val width: Int,
    val height: Int,
    val sizeBytes: Long,
    val sha256: String,
    val dhash: Long
)

data class DuplicateCluster(
    val groupId: String,
    val exactMatch: Boolean,
    val similarityPct: Int,
    val items: List<DuplicateProbe>
)

data class BatchRenamePreview(
    val before: String,
    val after: String
)

data class GifFrameMetadata(
    val index: Int,
    val delayMs: Int,
    val left: Int,
    val top: Int,
    val width: Int,
    val height: Int,
    val disposalMethod: Int
)

/**
 * Pure-Kotlin high-speed Photo Viewer & Studio algorithms (100% JVM unit-testable without Robolectric).
 */
object PhotoViewerAlgorithms {

    fun compareNaturalNames(a: String, b: String): Int {
        var i = 0
        var j = 0
        while (i < a.length && j < b.length) {
            val ca = a[i]
            val cb = b[j]
            if (ca.isDigit() && cb.isDigit()) {
                var ai = i
                while (ai < a.length && a[ai] == '0') ai++
                var aj = j
                while (aj < b.length && b[aj] == '0') aj++
                var ae = ai
                while (ae < a.length && a[ae].isDigit()) ae++
                var be = aj
                while (be < b.length && b[be].isDigit()) be++
                val alen = ae - ai
                val blen = be - aj
                if (alen != blen) return alen.compareTo(blen)
                for (k in 0 until alen) {
                    val cmp = a[ai + k].compareTo(b[aj + k])
                    if (cmp != 0) return cmp
                }
                val rawCmp = (ae - i).compareTo(be - j)
                if (rawCmp != 0) return rawCmp
                i = ae
                j = be
            } else {
                val la = ca.lowercaseChar()
                val lb = cb.lowercaseChar()
                if (la != lb) return la.compareTo(lb)
                i++
                j++
            }
        }
        return a.length.compareTo(b.length)
    }

    fun sortAndFilterAlbum(
        items: List<PhotoViewerAlbumItem>,
        sortField: ViewerSortField,
        ascending: Boolean,
        query: String = "",
        bucketFilter: String = "",
        favoritesOnly: Boolean = false,
        favoriteUris: Set<String> = emptySet()
    ): List<PhotoViewerAlbumItem> {
        val q = query.trim().lowercase()
        val filtered = items.filter { item ->
            val bucketOk = bucketFilter.isEmpty() || bucketFilter == "全部" || item.bucketName == bucketFilter
            val favOk = !favoritesOnly || item.uriString in favoriteUris
            val queryOk = q.isEmpty() ||
                item.displayName.lowercase().contains(q) ||
                item.formatLabel.lowercase().contains(q) ||
                item.bucketName.lowercase().contains(q)
            bucketOk && favOk && queryOk
        }
        val dir = if (ascending) 1 else -1
        return filtered.sortedWith { a, b ->
            val primary = when (sortField) {
                ViewerSortField.NAME -> compareNaturalNames(a.displayName, b.displayName)
                ViewerSortField.MODIFIED -> a.modifiedSec.compareTo(b.modifiedSec)
                ViewerSortField.SIZE -> a.sizeBytes.compareTo(b.sizeBytes)
                ViewerSortField.FORMAT -> a.formatLabel.compareTo(b.formatLabel, ignoreCase = true)
            }
            val finalCmp = if (primary != 0) primary else compareNaturalNames(a.displayName, b.displayName)
            finalCmp * dir
        }
    }

    /** Computes 64-bit 9×8 perceptual difference hash (dHash) from RGBA8 bytes. */
    fun computeRgbaDhash(rgba: ByteArray, width: Int, height: Int): Long {
        if (width <= 0 || height <= 0 || rgba.size < width * height * 4) return 0L
        val cols = 9
        val rows = 8
        val luma = IntArray(cols * rows)
        for (row in 0 until rows) {
            val sy = ((row * height) / rows).coerceIn(0, height - 1)
            for (col in 0 until cols) {
                val sx = ((col * width) / cols).coerceIn(0, width - 1)
                val off = (sy * width + sx) * 4
                val r = rgba[off].toInt() and 0xFF
                val g = rgba[off + 1].toInt() and 0xFF
                val b = rgba[off + 2].toInt() and 0xFF
                luma[row * cols + col] = (r * 77 + g * 150 + b * 29) ushr 8
            }
        }
        var hash = 0L
        var bit = 0
        for (row in 0 until rows) {
            for (col in 0 until 8) {
                if (luma[row * cols + col] > luma[row * cols + col + 1]) {
                    hash = hash or (1L shl bit)
                }
                bit++
            }
        }
        return hash
    }

    fun dhashHammingDistance(a: Long, b: Long): Int = java.lang.Long.bitCount(a xor b)

    fun groupDuplicatesByHash(probes: List<DuplicateProbe>, maxHamming: Int = 6): List<DuplicateCluster> {
        val threshold = maxHamming.coerceIn(0, 14)
        val n = probes.size
        val visited = BooleanArray(n)
        val clusters = mutableListOf<DuplicateCluster>()
        for (i in 0 until n) {
            if (visited[i]) continue
            val group = mutableListOf(i)
            var allExact = true
            var maxDist = 0
            for (j in (i + 1) until n) {
                if (visited[j]) continue
                val exact = probes[i].sha256.isNotEmpty() && probes[i].sha256 == probes[j].sha256
                val dist = if (exact) 0 else dhashHammingDistance(probes[i].dhash, probes[j].dhash)
                if (exact || dist <= threshold) {
                    visited[j] = true
                    group.add(j)
                    if (!exact) {
                        allExact = false
                        maxDist = max(maxDist, dist)
                    }
                }
            }
            if (group.size >= 2) {
                visited[i] = true
                val sortedItems = group.map { probes[it] }.sortedWith(
                    compareByDescending<DuplicateProbe> { it.width.toLong() * it.height.toLong() }
                        .thenByDescending { it.sizeBytes }
                )
                val sim = if (allExact) 100 else (((64 - maxDist) * 100) / 64).coerceIn(70, 99)
                clusters.add(
                    DuplicateCluster(
                        groupId = "dup_${clusters.size + 1}",
                        exactMatch = allExact,
                        similarityPct = sim,
                        items = sortedItems
                    )
                )
            }
        }
        return clusters
    }

    fun computeHistogramFromRgba(rgba: ByteArray, width: Int, height: Int): PhotoHistogram {
        val r = IntArray(256)
        val g = IntArray(256)
        val b = IntArray(256)
        val luma = IntArray(256)
        val totalPx = min(width * height, rgba.size / 4).coerceAtLeast(0)
        val stride = max(1, totalPx / 40_000)
        var px = 0
        while (px < totalPx) {
            val off = px * 4
            if ((rgba[off + 3].toInt() and 0xFF) > 0) {
                val rv = rgba[off].toInt() and 0xFF
                val gv = rgba[off + 1].toInt() and 0xFF
                val bv = rgba[off + 2].toInt() and 0xFF
                val lv = ((rv * 77 + gv * 150 + bv * 29) ushr 8).coerceIn(0, 255)
                r[rv]++
                g[gv]++
                b[bv]++
                luma[lv]++
            }
            px += stride
        }
        var maxCount = 1
        for (i in 1 until 255) {
            if (r[i] > maxCount) maxCount = r[i]
            if (g[i] > maxCount) maxCount = g[i]
            if (b[i] > maxCount) maxCount = b[i]
            if (luma[i] > maxCount) maxCount = luma[i]
        }
        if (maxCount <= 1) {
            maxCount = maxOf(1, r[0], r[255], g[0], g[255], b[0], b[255], luma[0], luma[255])
        }
        return PhotoHistogram(r, g, b, luma, maxCount)
    }

    fun computeMinimapViewport(
        scale: Float,
        offsetX: Float,
        offsetY: Float,
        stageW: Float,
        stageH: Float
    ): MinimapViewport {
        if (scale <= 1.15f || stageW <= 1f || stageH <= 1f) {
            return MinimapViewport(false, 0f, 0f, 1f, 1f)
        }
        val contentW = stageW * scale
        val contentH = stageH * scale
        val imgLeft = stageW / 2f + offsetX - contentW / 2f
        val imgTop = stageH / 2f + offsetY - contentH / 2f
        val rawX = (0f - imgLeft) / contentW
        val rawY = (0f - imgTop) / contentH
        val rawW = stageW / contentW
        val rawH = stageH / contentH
        val x = rawX.coerceIn(0f, 1f)
        val y = rawY.coerceIn(0f, 1f)
        val x2 = (rawX + rawW).coerceIn(x, 1f)
        val y2 = (rawY + rawH).coerceIn(y, 1f)
        return MinimapViewport(true, x, y, max(0.06f, x2 - x), max(0.06f, y2 - y))
    }

    /** Border-seeded BFS foreground cutout + soft alpha feathering + optional ID photo backdrop replacement. */
    fun applySmartCutoutRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        tolerance: Int = 42,
        feather: Int = 18,
        replaceRgb: IntArray? = null
    ): ByteArray {
        val total = width * height
        if (width < 2 || height < 2 || rgba.size < total * 4) return rgba.copyOf()
        var sumR = 0L; var sumG = 0L; var sumB = 0L; var count = 0L
        val stepX = max(1, width / 24)
        val stepY = max(1, height / 24)
        var x = 0
        while (x < width) {
            val oT = x * 4
            val oB = ((height - 1) * width + x) * 4
            sumR += (rgba[oT].toInt() and 0xFF) + (rgba[oB].toInt() and 0xFF)
            sumG += (rgba[oT + 1].toInt() and 0xFF) + (rgba[oB + 1].toInt() and 0xFF)
            sumB += (rgba[oT + 2].toInt() and 0xFF) + (rgba[oB + 2].toInt() and 0xFF)
            count += 2
            x += stepX
        }
        var y = 0
        while (y < height) {
            val oL = y * width * 4
            val oR = (y * width + width - 1) * 4
            sumR += (rgba[oL].toInt() and 0xFF) + (rgba[oR].toInt() and 0xFF)
            sumG += (rgba[oL + 1].toInt() and 0xFF) + (rgba[oR + 1].toInt() and 0xFF)
            sumB += (rgba[oL + 2].toInt() and 0xFF) + (rgba[oR + 2].toInt() and 0xFF)
            count += 2
            y += stepY
        }
        val bgR = (sumR / max(1L, count)).toDouble()
        val bgG = (sumG / max(1L, count)).toDouble()
        val bgB = (sumB / max(1L, count)).toDouble()

        val tol = tolerance.coerceIn(5, 160).toDouble()
        val fea = feather.coerceIn(0, 80).toDouble()
        val hardCut = tol + fea
        val hardCutSq = hardCut * hardCut
        val expandSq = (tol + fea * 0.65) * (tol + fea * 0.65)

        val visited = BooleanArray(total)
        val keepAlpha = FloatArray(total) { 1f }
        val queue = IntArray(total)
        var head = 0
        var tail = 0

        fun distSq(idx: Int): Double {
            val o = idx * 4
            val dr = (rgba[o].toInt() and 0xFF) - bgR
            val dg = (rgba[o + 1].toInt() and 0xFF) - bgG
            val db = (rgba[o + 2].toInt() and 0xFF) - bgB
            return dr * dr + dg * dg + db * db
        }

        fun enqueue(idx: Int) {
            if (!visited[idx] && distSq(idx) <= hardCutSq) {
                visited[idx] = true
                queue[tail++] = idx
            }
        }

        for (px in 0 until width) {
            enqueue(px)
            enqueue((height - 1) * width + px)
        }
        for (py in 1 until height - 1) {
            enqueue(py * width)
            enqueue(py * width + width - 1)
        }

        while (head < tail) {
            val idx = queue[head++]
            val dSq = distSq(idx)
            val d = sqrt(dSq)
            if (d <= tol) {
                keepAlpha[idx] = 0f
            } else if (fea > 0.5 && d < hardCut) {
                keepAlpha[idx] = ((d - tol) / fea).toFloat().coerceIn(0f, 1f)
            }
            if (dSq <= expandSq) {
                val px = idx % width
                val py = idx / width
                if (px > 0) enqueue(idx - 1)
                if (px + 1 < width) enqueue(idx + 1)
                if (py > 0) enqueue(idx - width)
                if (py + 1 < height) enqueue(idx + width)
            }
        }

        val out = rgba.copyOf()
        for (idx in 0 until total) {
            val o = idx * 4
            val origA = (out[o + 3].toInt() and 0xFF) / 255f
            val finalA = (origA * keepAlpha[idx]).coerceIn(0f, 1f)
            if (replaceRgb != null && replaceRgb.size >= 3) {
                val inv = 1f - finalA
                out[o] = ((out[o].toInt() and 0xFF) * finalA + replaceRgb[0] * inv).roundToInt().coerceIn(0, 255).toByte()
                out[o + 1] = ((out[o + 1].toInt() and 0xFF) * finalA + replaceRgb[1] * inv).roundToInt().coerceIn(0, 255).toByte()
                out[o + 2] = ((out[o + 2].toInt() and 0xFF) * finalA + replaceRgb[2] * inv).roundToInt().coerceIn(0, 255).toByte()
                out[o + 3] = 255.toByte()
            } else {
                out[o + 3] = (finalA * 255f).roundToInt().coerceIn(0, 255).toByte()
            }
        }
        return out
    }

    /** Directional boundary-interpolated + harmonic diffusion Magic Eraser (watermark/object removal). */
    fun applyMagicEraserRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        rx: Int,
        ry: Int,
        rw: Int,
        rh: Int
    ): ByteArray {
        val out = rgba.copyOf()
        if (width <= 2 || height <= 2 || rgba.size < width * height * 4) return out
        val x0 = rx.coerceIn(0, width - 1)
        val y0 = ry.coerceIn(0, height - 1)
        val x1 = (rx + rw).coerceIn(x0 + 1, width)
        val y1 = (ry + rh).coerceIn(y0 + 1, height)
        val w = x1 - x0
        val h = y1 - y0
        val topY = if (y0 > 0) y0 - 1 else y0
        val botY = if (y1 < height) y1 else y1 - 1
        val leftX = if (x0 > 0) x0 - 1 else x0
        val rightX = if (x1 < width) x1 else x1 - 1
        val hasTop = y0 > 0
        val hasBot = y1 < height
        val hasLeft = x0 > 0
        val hasRight = x1 < width

        val buf = FloatArray(w * h * 3)
        for (ly in 0 until h) {
            val py = y0 + ly
            val wTop = if (hasTop) 1f / ((ly + 1) * (ly + 1)) else 0f
            val wBot = if (hasBot) 1f / ((h - ly) * (h - ly)) else 0f
            val leftOff = (py * width + leftX) * 4
            val rightOff = (py * width + rightX) * 4
            for (lx in 0 until w) {
                val px = x0 + lx
                val wLeft = if (hasLeft) 1f / ((lx + 1) * (lx + 1)) else 0f
                val wRight = if (hasRight) 1f / ((w - lx) * (w - lx)) else 0f
                val wSum = wTop + wBot + wLeft + wRight
                val bIdx = (ly * w + lx) * 3
                val topOff = (topY * width + px) * 4
                val botOff = (botY * width + px) * 4
                if (wSum > 0f) {
                    for (c in 0..2) {
                        val v = (rgba[topOff + c].toInt() and 0xFF) * wTop +
                            (rgba[botOff + c].toInt() and 0xFF) * wBot +
                            (rgba[leftOff + c].toInt() and 0xFF) * wLeft +
                            (rgba[rightOff + c].toInt() and 0xFF) * wRight
                        buf[bIdx + c] = v / wSum
                    }
                } else {
                    buf[bIdx] = 255f; buf[bIdx + 1] = 255f; buf[bIdx + 2] = 255f
                }
            }
        }

        if (w >= 3 && h >= 3 && w * h <= 220_000) {
            val tmp = FloatArray(buf.size)
            repeat(4) {
                buf.copyInto(tmp)
                for (ly in 1 until h - 1) {
                    for (lx in 1 until w - 1) {
                        val i = (ly * w + lx) * 3
                        val up = ((ly - 1) * w + lx) * 3
                        val dn = ((ly + 1) * w + lx) * 3
                        val lt = (ly * w + lx - 1) * 3
                        val rt = (ly * w + lx + 1) * 3
                        for (c in 0..2) {
                            buf[i + c] = (tmp[up + c] + tmp[dn + c] + tmp[lt + c] + tmp[rt + c]) * 0.25f
                        }
                    }
                }
            }
        }

        for (ly in 0 until h) {
            for (lx in 0 until w) {
                val off = ((y0 + ly) * width + (x0 + lx)) * 4
                val bIdx = (ly * w + lx) * 3
                out[off] = buf[bIdx].roundToInt().coerceIn(0, 255).toByte()
                out[off + 1] = buf[bIdx + 1].roundToInt().coerceIn(0, 255).toByte()
                out[off + 2] = buf[bIdx + 2].roundToInt().coerceIn(0, 255).toByte()
                out[off + 3] = 255.toByte()
            }
        }
        return out
    }

    fun computeCollageCells(template: CollageTemplateId): Pair<List<CollageSlotRect>, Float> = when (template) {
        CollageTemplateId.GRID_2_H -> listOf(
            CollageSlotRect(0f, 0f, 0.5f, 1f),
            CollageSlotRect(0.5f, 0f, 0.5f, 1f)
        ) to 1.6f
        CollageTemplateId.GRID_2_V -> listOf(
            CollageSlotRect(0f, 0f, 1f, 0.5f),
            CollageSlotRect(0f, 0.5f, 1f, 0.5f)
        ) to 0.75f
        CollageTemplateId.GRID_3_COLS -> listOf(
            CollageSlotRect(0f, 0f, 1f / 3f, 1f),
            CollageSlotRect(1f / 3f, 0f, 1f / 3f, 1f),
            CollageSlotRect(2f / 3f, 0f, 1f / 3f, 1f)
        ) to 1.8f
        CollageTemplateId.GRID_1_PLUS_2 -> listOf(
            CollageSlotRect(0f, 0f, 0.58f, 1f),
            CollageSlotRect(0.58f, 0f, 0.42f, 0.5f),
            CollageSlotRect(0.58f, 0.5f, 0.42f, 0.5f)
        ) to 1.45f
        CollageTemplateId.GRID_2X2 -> listOf(
            CollageSlotRect(0f, 0f, 0.5f, 0.5f),
            CollageSlotRect(0.5f, 0f, 0.5f, 0.5f),
            CollageSlotRect(0f, 0.5f, 0.5f, 0.5f),
            CollageSlotRect(0.5f, 0.5f, 0.5f, 0.5f)
        ) to 1.0f
        CollageTemplateId.VERTICAL_STRIP -> listOf(
            CollageSlotRect(0f, 0f, 1f, 0.25f),
            CollageSlotRect(0f, 0.25f, 1f, 0.25f),
            CollageSlotRect(0f, 0.5f, 1f, 0.25f),
            CollageSlotRect(0f, 0.75f, 1f, 0.25f)
        ) to 0.42f
        CollageTemplateId.GRID_3X2 -> listOf(
            CollageSlotRect(0f, 0f, 1f / 3f, 0.5f),
            CollageSlotRect(1f / 3f, 0f, 1f / 3f, 0.5f),
            CollageSlotRect(2f / 3f, 0f, 1f / 3f, 0.5f),
            CollageSlotRect(0f, 0.5f, 1f / 3f, 0.5f),
            CollageSlotRect(1f / 3f, 0.5f, 1f / 3f, 0.5f),
            CollageSlotRect(2f / 3f, 0.5f, 1f / 3f, 0.5f)
        ) to 1.5f
        CollageTemplateId.GRID_3X3 -> {
            val cells = buildList {
                for (r in 0..2) {
                    for (c in 0..2) {
                        add(CollageSlotRect(c / 3f, r / 3f, 1f / 3f, 1f / 3f))
                    }
                }
            }
            cells to 1.0f
        }
    }

    fun previewBatchRename(
        fileNames: List<String>,
        enabled: Boolean,
        prefix: String,
        startIndex: Int,
        padDigits: Int,
        ext: String
    ): List<BatchRenamePreview> {
        val cleanPrefix = prefix.trim().ifEmpty { "Photo" }.replace(Regex("[<>:\"/\\\\|?*]+"), "_")
        val pad = padDigits.coerceIn(1, 6)
        val start = startIndex.coerceAtLeast(0)
        return fileNames.mapIndexed { idx, name ->
            val dot = name.lastIndexOf('.')
            val stem = if (dot > 0) name.substring(0, dot) else name
            val targetStem = if (enabled) {
                "${cleanPrefix}_${(start + idx).toString().padStart(pad, '0')}"
            } else {
                stem
            }
            BatchRenamePreview(name, "$targetStem.$ext")
        }
    }

    fun formatFileSize(bytes: Long): String {
        if (bytes < 1024L) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024.0) return String.format(java.util.Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        return String.format(java.util.Locale.US, "%.2f MB", mb)
    }

    fun formatExifSummary(item: PhotoViewerAlbumItem, exif: PhotoExifInfo): String {
        val lines = mutableListOf(
            "文件名：${item.displayName}",
            "格式：${item.formatLabel}",
            "分辨率：${item.width} × ${item.height} px",
            "大小：${formatFileSize(item.sizeBytes)}"
        )
        if (exif.hasExif) {
            val cam = listOf(exif.cameraMake, exif.cameraModel).filter { it.isNotBlank() }.joinToString(" ")
            if (cam.isNotBlank()) lines.add("拍摄设备：$cam")
            if (exif.dateTaken.isNotBlank()) lines.add("拍摄时间：${exif.dateTaken}")
            val shot = listOf(exif.focalLength, exif.fNumber, exif.exposureTime, exif.iso.takeIf { it.isNotBlank() }?.let { "ISO $it" })
                .filterNotNull()
                .filter { it.isNotBlank() }
                .joinToString(" · ")
            if (shot.isNotBlank()) lines.add("曝光参数：$shot")
            if (exif.gpsLat != null && exif.gpsLon != null) {
                lines.add(String.format(java.util.Locale.US, "GPS：%.5f, %.5f", exif.gpsLat, exif.gpsLon))
            }
        }
        return lines.joinToString("\n")
    }

    /** Computes total reclaimable storage bytes across duplicate clusters (excluding each group's recommended keep). */
    fun computeDuplicateReclaimableBytes(clusters: List<DuplicateCluster>): Long {
        var total = 0L
        for (cluster in clusters) {
            if (cluster.items.size <= 1) continue
            for (idx in 1 until cluster.items.size) {
                val sz = cluster.items[idx].sizeBytes
                if (sz > 0L) total += sz
            }
        }
        return total
    }

    /** Pure-Kotlin GIF87a/GIF89a binary frame index & per-frame delay inspector. */
    fun inspectGifFrames(bytes: ByteArray): List<GifFrameMetadata> {
        if (bytes.size < 14) return emptyList()
        val isGif = bytes[0] == 'G'.code.toByte() &&
            bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte() &&
            bytes[3] == '8'.code.toByte() &&
            (bytes[4] == '7'.code.toByte() || bytes[4] == '9'.code.toByte()) &&
            bytes[5] == 'a'.code.toByte()
        if (!isGif) return emptyList()

        val lsdPacked = bytes[10].toInt() and 0xFF
        var pos = 13
        if ((lsdPacked and 0x80) != 0) {
            val gctEntries = 1 shl ((lsdPacked and 0x07) + 1)
            pos += gctEntries * 3
        }
        if (pos >= bytes.size) return emptyList()

        val frames = mutableListOf<GifFrameMetadata>()
        var pendingDelayMs = 100
        var pendingDisposal = 0

        fun skipSubBlocks(startPos: Int): Int {
            var p = startPos
            while (p < bytes.size) {
                val len = bytes[p].toInt() and 0xFF
                p++
                if (len == 0) break
                p += len
            }
            return p.coerceAtMost(bytes.size)
        }

        while (pos < bytes.size) {
            val intro = bytes[pos].toInt() and 0xFF
            pos++
            when (intro) {
                0x3B -> break // GIF Trailer
                0x21 -> {
                    if (pos >= bytes.size) break
                    val label = bytes[pos].toInt() and 0xFF
                    pos++
                    if (label == 0xF9 && pos + 5 <= bytes.size) {
                        val blockSize = bytes[pos].toInt() and 0xFF
                        if (blockSize == 4 && pos + 5 < bytes.size) {
                            val gcePacked = bytes[pos + 1].toInt() and 0xFF
                            pendingDisposal = (gcePacked ushr 2) and 0x07
                            val delayCs = (bytes[pos + 2].toInt() and 0xFF) or
                                ((bytes[pos + 3].toInt() and 0xFF) shl 8)
                            pendingDelayMs = if (delayCs <= 0) 100 else (delayCs * 10).coerceIn(20, 10_000)
                        }
                        pos = skipSubBlocks(pos)
                    } else {
                        pos = skipSubBlocks(pos)
                    }
                }
                0x2C -> {
                    if (pos + 9 > bytes.size) break
                    val left = (bytes[pos].toInt() and 0xFF) or ((bytes[pos + 1].toInt() and 0xFF) shl 8)
                    val top = (bytes[pos + 2].toInt() and 0xFF) or ((bytes[pos + 3].toInt() and 0xFF) shl 8)
                    val fw = (bytes[pos + 4].toInt() and 0xFF) or ((bytes[pos + 5].toInt() and 0xFF) shl 8)
                    val fh = (bytes[pos + 6].toInt() and 0xFF) or ((bytes[pos + 7].toInt() and 0xFF) shl 8)
                    val imgPacked = bytes[pos + 8].toInt() and 0xFF
                    pos += 9
                    if ((imgPacked and 0x80) != 0) {
                        val lctEntries = 1 shl ((imgPacked and 0x07) + 1)
                        pos += lctEntries * 3
                    }
                    if (pos >= bytes.size) break
                    pos++ // LZW minimum code size
                    pos = skipSubBlocks(pos)
                    frames.add(
                        GifFrameMetadata(
                            index = frames.size,
                            delayMs = pendingDelayMs,
                            left = left,
                            top = top,
                            width = fw,
                            height = fh,
                            disposalMethod = pendingDisposal
                        )
                    )
                    pendingDelayMs = 100
                    pendingDisposal = 0
                }
                else -> break
            }
        }
        return frames
    }

    /** Detects whether raw bytes represent a multi-frame animated WebP container (`RIFF/WEBP` + `VP8X` anim flag or `ANIM` chunk). */
    fun isAnimatedWebp(bytes: ByteArray): Boolean {
        if (bytes.size < 20) return false
        val isRiff = bytes[0] == 'R'.code.toByte() &&
            bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte() &&
            bytes[3] == 'F'.code.toByte()
        val isWebp = bytes[8] == 'W'.code.toByte() &&
            bytes[9] == 'E'.code.toByte() &&
            bytes[10] == 'B'.code.toByte() &&
            bytes[11] == 'P'.code.toByte()
        if (!isRiff || !isWebp) return false

        var pos = 12
        while (pos + 8 <= bytes.size) {
            val c0 = bytes[pos].toInt().toChar()
            val c1 = bytes[pos + 1].toInt().toChar()
            val c2 = bytes[pos + 2].toInt().toChar()
            val c3 = bytes[pos + 3].toInt().toChar()
            val chunkSize = (bytes[pos + 4].toInt() and 0xFF) or
                ((bytes[pos + 5].toInt() and 0xFF) shl 8) or
                ((bytes[pos + 6].toInt() and 0xFF) shl 16) or
                ((bytes[pos + 7].toInt() and 0xFF) shl 24)
            if (chunkSize < 0) break
            val payloadStart = pos + 8
            if (c0 == 'A' && c1 == 'N' && c2 == 'I' && c3 == 'M') return true
            if (c0 == 'A' && c1 == 'N' && c2 == 'M' && c3 == 'F') return true
            if (c0 == 'V' && c1 == 'P' && c2 == '8' && c3 == 'X' && payloadStart < bytes.size) {
                val flags = bytes[payloadStart].toInt() and 0xFF
                if ((flags and 0x02) != 0) return true
            }
            val padded = chunkSize + (chunkSize and 1)
            val next = payloadStart + padded
            if (next <= pos || next > bytes.size) break
            pos = next
        }
        return false
    }

    private fun isIccProfilePayload(bytes: ByteArray, offset: Int, length: Int): Boolean {
        if (length < 12 || offset + 12 > bytes.size) return false
        val sig = "ICC_PROFILE"
        for (i in sig.indices) {
            if (bytes[offset + i] != sig[i].code.toByte()) return false
        }
        return bytes[offset + 11] == 0.toByte()
    }

    /** Returns true when a JPEG stream contains privacy-sensitive EXIF/XMP/IPTC/Comment segments. */
    fun hasJpegExifOrMetadata(jpegBytes: ByteArray): Boolean {
        if (jpegBytes.size < 4) return false
        if ((jpegBytes[0].toInt() and 0xFF) != 0xFF || (jpegBytes[1].toInt() and 0xFF) != 0xD8) {
            return false
        }
        var pos = 2
        while (pos + 1 < jpegBytes.size) {
            if ((jpegBytes[pos].toInt() and 0xFF) != 0xFF) break
            while (pos < jpegBytes.size && (jpegBytes[pos].toInt() and 0xFF) == 0xFF) pos++
            if (pos >= jpegBytes.size) break
            val marker = jpegBytes[pos].toInt() and 0xFF
            pos++
            if (marker == 0xDA || marker == 0xD9) break
            if (marker in 0xD0..0xD8 || marker == 0x01) continue
            if (pos + 2 > jpegBytes.size) break
            val segLen = ((jpegBytes[pos].toInt() and 0xFF) shl 8) or (jpegBytes[pos + 1].toInt() and 0xFF)
            if (segLen < 2 || pos + segLen > jpegBytes.size) break
            val payloadOff = pos + 2
            val payloadLen = segLen - 2
            if (marker == 0xE1 || marker == 0xED || marker == 0xFE) return true
            if (marker == 0xE2 && !isIccProfilePayload(jpegBytes, payloadOff, payloadLen)) return true
            pos += segLen
        }
        return false
    }

    /**
     * Lossless JPEG EXIF / GPS / XMP / IPTC / Comment marker filter.
     * Copies SOI, JFIF, ICC_PROFILE, quantization/Huffman tables, and entropy-coded SOS..EOI scan
     * data verbatim with zero pixel recompression. Non-JPEG inputs are returned unchanged.
     */
    fun stripJpegExifLossless(jpegBytes: ByteArray): ByteArray {
        if (jpegBytes.size < 4) return jpegBytes.copyOf()
        if ((jpegBytes[0].toInt() and 0xFF) != 0xFF || (jpegBytes[1].toInt() and 0xFF) != 0xD8) {
            return jpegBytes.copyOf()
        }

        val out = ByteArrayOutputStream(jpegBytes.size)
        out.write(0xFF)
        out.write(0xD8)

        var pos = 2
        while (pos < jpegBytes.size) {
            if ((jpegBytes[pos].toInt() and 0xFF) != 0xFF) {
                out.write(jpegBytes, pos, jpegBytes.size - pos)
                break
            }
            while (pos < jpegBytes.size && (jpegBytes[pos].toInt() and 0xFF) == 0xFF) pos++
            if (pos >= jpegBytes.size) break
            val marker = jpegBytes[pos].toInt() and 0xFF
            pos++

            if (marker == 0xDA) {
                // Start of Scan: copy marker + entire remaining entropy-coded image stream verbatim
                out.write(0xFF)
                out.write(0xDA)
                if (pos < jpegBytes.size) {
                    out.write(jpegBytes, pos, jpegBytes.size - pos)
                }
                break
            }
            if (marker == 0xD9) {
                out.write(0xFF)
                out.write(0xD9)
                break
            }
            if (marker in 0xD0..0xD8 || marker == 0x01) {
                out.write(0xFF)
                out.write(marker)
                continue
            }
            if (pos + 2 > jpegBytes.size) {
                out.write(0xFF)
                out.write(marker)
                out.write(jpegBytes, pos, jpegBytes.size - pos)
                break
            }
            val segLen = ((jpegBytes[pos].toInt() and 0xFF) shl 8) or (jpegBytes[pos + 1].toInt() and 0xFF)
            if (segLen < 2 || pos + segLen > jpegBytes.size) {
                out.write(0xFF)
                out.write(marker)
                out.write(jpegBytes, pos, jpegBytes.size - pos)
                break
            }

            val payloadOff = pos + 2
            val payloadLen = segLen - 2
            val shouldStrip = marker == 0xE1 ||
                marker == 0xED ||
                marker == 0xFE ||
                (marker == 0xE2 && !isIccProfilePayload(jpegBytes, payloadOff, payloadLen))

            if (!shouldStrip) {
                out.write(0xFF)
                out.write(marker)
                out.write(jpegBytes, pos, segLen)
            }
            pos += segLen
        }
        return out.toByteArray()
    }

    /**
     * Pure-Kotlin LZW GIF89a multi-frame encoder using a 256-entry 6×6×6 RGB + 40-step grayscale
     * global palette and NETSCAPE2.0 looping extension.
     */
    fun encodeAnimatedGif89a(
        framesRgba: List<ByteArray>,
        width: Int,
        height: Int,
        delayMs: Int = 250,
        loopCount: Int = 0
    ): ByteArray {
        require(framesRgba.isNotEmpty()) { "GIF encoding requires at least 1 frame" }
        require(width in 1..4096 && height in 1..4096) { "Invalid GIF dimensions: ${width}x${height}" }
        val expectedBytes = width * height * 4

        val out = ByteArrayOutputStream(max(1024, width * height))
        // Header: GIF89a
        out.write(byteArrayOf('G'.code.toByte(), 'I'.code.toByte(), 'F'.code.toByte(), '8'.code.toByte(), '9'.code.toByte(), 'a'.code.toByte()))
        // Logical Screen Descriptor
        out.write(width and 0xFF); out.write((width ushr 8) and 0xFF)
        out.write(height and 0xFF); out.write((height ushr 8) and 0xFF)
        out.write(0xF7) // Global Color Table flag=1, color res=7, sort=0, size=7 (256 entries)
        out.write(0x00) // Background color index
        out.write(0x00) // Pixel aspect ratio

        // Global Color Table: 6x6x6 RGB cube (0..215) + 40-step grayscale ramp (216..255)
        val palR = IntArray(256)
        val palG = IntArray(256)
        val palB = IntArray(256)
        var pIdx = 0
        for (ri in 0..5) {
            val rv = ri * 51
            for (gi in 0..5) {
                val gv = gi * 51
                for (bi in 0..5) {
                    val bv = bi * 51
                    palR[pIdx] = rv; palG[pIdx] = gv; palB[pIdx] = bv
                    out.write(rv); out.write(gv); out.write(bv)
                    pIdx++
                }
            }
        }
        for (gi in 0 until 40) {
            val v = ((gi * 255) / 39).coerceIn(0, 255)
            palR[pIdx] = v; palG[pIdx] = v; palB[pIdx] = v
            out.write(v); out.write(v); out.write(v)
            pIdx++
        }

        // NETSCAPE2.0 looping application extension
        val safeLoops = loopCount.coerceIn(0, 65535)
        out.write(0x21); out.write(0xFF); out.write(0x0B)
        out.write("NETSCAPE2.0".toByteArray(Charsets.US_ASCII))
        out.write(0x03); out.write(0x01)
        out.write(safeLoops and 0xFF); out.write((safeLoops ushr 8) and 0xFF)
        out.write(0x00)

        val delayCs = (delayMs / 10).coerceIn(2, 65535)
        val pixelCount = width * height
        val indices = ByteArray(pixelCount)

        for (rgba in framesRgba) {
            require(rgba.size >= expectedBytes) { "Frame RGBA buffer too small: ${rgba.size} < $expectedBytes" }

            // Graphic Control Extension
            out.write(0x21); out.write(0xF9); out.write(0x04)
            out.write(0x04) // disposal=1 (do not dispose), no transparent index
            out.write(delayCs and 0xFF); out.write((delayCs ushr 8) and 0xFF)
            out.write(0x00); out.write(0x00)

            // Image Descriptor
            out.write(0x2C)
            out.write(0x00); out.write(0x00) // left
            out.write(0x00); out.write(0x00) // top
            out.write(width and 0xFF); out.write((width ushr 8) and 0xFF)
            out.write(height and 0xFF); out.write((height ushr 8) and 0xFF)
            out.write(0x00) // no local color table

            // Quantize RGBA to 256-entry palette
            for (i in 0 until pixelCount) {
                val off = i * 4
                val r = rgba[off].toInt() and 0xFF
                val g = rgba[off + 1].toInt() and 0xFF
                val b = rgba[off + 2].toInt() and 0xFF
                val ri = (r * 5 + 127) / 255
                val gi = (g * 5 + 127) / 255
                val bi = (b * 5 + 127) / 255
                var best = ri * 36 + gi * 6 + bi
                val dr1 = r - palR[best]; val dg1 = g - palG[best]; val db1 = b - palB[best]
                val cubeDist = dr1 * dr1 + dg1 * dg1 + db1 * db1
                if (abs(r - g) <= 14 && abs(g - b) <= 14) {
                    val luma = (r * 77 + g * 150 + b * 29) ushr 8
                    val grayIdx = 216 + ((luma * 39 + 127) / 255).coerceIn(0, 39)
                    val dr2 = r - palR[grayIdx]; val dg2 = g - palG[grayIdx]; val db2 = b - palB[grayIdx]
                    if (dr2 * dr2 + dg2 * dg2 + db2 * db2 < cubeDist) {
                        best = grayIdx
                    }
                }
                indices[i] = best.toByte()
            }

            writeLzwImageData(indices, out)
        }

        out.write(0x3B) // GIF Trailer
        return out.toByteArray()
    }

    private fun writeLzwImageData(indices: ByteArray, out: ByteArrayOutputStream) {
        val minCodeSize = 8
        out.write(minCodeSize)
        val clearCode = 1 shl minCodeSize
        val eoiCode = clearCode + 1
        var nextCode = eoiCode + 1
        var codeSize = minCodeSize + 1

        val subBuf = ByteArray(255)
        var subLen = 0
        var bitBuf = 0
        var bitCount = 0

        fun flushSubBlock() {
            if (subLen > 0) {
                out.write(subLen)
                out.write(subBuf, 0, subLen)
                subLen = 0
            }
        }

        fun emitCode(code: Int) {
            bitBuf = bitBuf or (code shl bitCount)
            bitCount += codeSize
            while (bitCount >= 8) {
                subBuf[subLen++] = (bitBuf and 0xFF).toByte()
                if (subLen == 255) flushSubBlock()
                bitBuf = bitBuf ushr 8
                bitCount -= 8
            }
        }

        val table = HashMap<Int, Int>(4096)
        emitCode(clearCode)
        if (indices.isNotEmpty()) {
            var prefix = indices[0].toInt() and 0xFF
            for (i in 1 until indices.size) {
                val k = indices[i].toInt() and 0xFF
                val key = (prefix shl 8) or k
                val existing = table[key]
                if (existing != null) {
                    prefix = existing
                } else {
                    emitCode(prefix)
                    if (nextCode < 4096) {
                        table[key] = nextCode
                        if (nextCode == (1 shl codeSize) && codeSize < 12) {
                            codeSize++
                        }
                        nextCode++
                    } else {
                        emitCode(clearCode)
                        table.clear()
                        nextCode = eoiCode + 1
                        codeSize = minCodeSize + 1
                    }
                    prefix = k
                }
            }
            emitCode(prefix)
        }
        emitCode(eoiCode)
        if (bitCount > 0) {
            subBuf[subLen++] = (bitBuf and 0xFF).toByte()
        }
        flushSubBlock()
        out.write(0x00) // Block terminator
    }
}
