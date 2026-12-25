package cn.fwpt.pinshot.mobile.core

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
}
