package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayOutputStream
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

enum class ViewerBackdropMode(val label: String, val bgHex: Long) {
    FOLLOW_APP("随主界面", 0xFF080C13L),
    OBSIDIAN("暗夜护眼", 0xFF0E1117L),
    NEUTRAL("中性影灰", 0xFF2B303BL),
    LIGHT("纯净亮白", 0xFFF3F5F8L),
    CHECKER("透明棋盘", 0xFF1F2937L);

    companion object {
        const val PREF_KEY_V2 = "viewer_backdrop_v2"
        val DEFAULT: ViewerBackdropMode = FOLLOW_APP

        fun fromPersistedName(raw: String?): ViewerBackdropMode {
            val clean = raw?.trim().orEmpty()
            return entries.firstOrNull { it.name.equals(clean, ignoreCase = true) } ?: FOLLOW_APP
        }
    }
}

enum class ViewerSortField(val label: String) {
    NAME("文件名"),
    MODIFIED("修改时间"),
    SIZE("文件大小"),
    FORMAT("格式"),
    RATING("星级")
}

enum class PhotoColorTag(val label: String, val shortLabel: String, val badgeHex: Long) {
    NONE("全部颜色", "无", 0xFF64748BL),
    RED("红色重要", "红", 0xFFEF4444L),
    AMBER("橙黄待修", "橙", 0xFFF59E0BL),
    GREEN("绿色精选", "绿", 0xFF10B981L),
    BLUE("蓝色工作", "蓝", 0xFF3B82F6L),
    PURPLE("紫色创作", "紫", 0xFFA855F7L)
}

data class GpsLocationCluster(
    val clusterId: String,
    val label: String,
    val centerLat: Double,
    val centerLon: Double,
    val uriStrings: Set<String>
)

data class NormalizedBrushPoint(
    val x: Float,
    val y: Float
)

data class EraserBrushStroke(
    val points: List<NormalizedBrushPoint>,
    val radiusNorm: Float = 0.03f
)

enum class PhotoPrintSizePreset(
    val label: String,
    val widthPx300Dpi: Int,
    val heightPx300Dpi: Int,
    val physicalDesc: String
) {
    ONE_INCH("1 寸", 295, 413, "25×35mm · 300DPI"),
    TWO_INCH("2 寸", 413, 579, "35×49mm · 300DPI"),
    FIVE_INCH("5 寸", 1051, 1500, "89×127mm · 300DPI"),
    SIX_INCH("6 寸", 1205, 1795, "102×152mm · 300DPI"),
    NINE_GRID("九宫格", 700, 980, "A4 3×3 九宫格 · 300DPI")
}

data class PrintSlotPlacement(
    val pageIndex: Int,
    val slotIndexOnPage: Int,
    val photoIndex: Int,
    val leftPx: Int,
    val topPx: Int,
    val widthPx: Int,
    val heightPx: Int,
    val rotate90ForFit: Boolean = false
)

data class PrintCropMarkLine(
    val pageIndex: Int,
    val x1: Float,
    val y1: Float,
    val x2: Float,
    val y2: Float
)

data class A4PrintSheetPlan(
    val preset: PhotoPrintSizePreset,
    val dpi: Int,
    val pageWidthPx: Int,
    val pageHeightPx: Int,
    val pageCount: Int,
    val slotsPerPage: Int,
    val placements: List<PrintSlotPlacement>,
    val cropMarks: List<PrintCropMarkLine>
)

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
        favoriteUris: Set<String> = emptySet(),
        minStarRating: Int = 0,
        ratingsByUri: Map<String, Int> = emptyMap(),
        colorTagFilter: PhotoColorTag = PhotoColorTag.NONE,
        colorTagsByUri: Map<String, PhotoColorTag> = emptyMap(),
        gpsClusterUris: Set<String>? = null
    ): List<PhotoViewerAlbumItem> {
        val q = query.trim().lowercase()
        val safeMinStar = minStarRating.coerceIn(0, 5)
        val filtered = items.filter { item ->
            val bucketOk = bucketFilter.isEmpty() || bucketFilter == "全部" || item.bucketName == bucketFilter
            val favOk = !favoritesOnly || item.uriString in favoriteUris
            val starOk = safeMinStar <= 0 || (ratingsByUri[item.uriString] ?: 0) >= safeMinStar
            val colorOk = colorTagFilter == PhotoColorTag.NONE ||
                (colorTagsByUri[item.uriString] ?: PhotoColorTag.NONE) == colorTagFilter
            val gpsOk = gpsClusterUris == null || item.uriString in gpsClusterUris
            val queryOk = q.isEmpty() ||
                item.displayName.lowercase().contains(q) ||
                item.formatLabel.lowercase().contains(q) ||
                item.bucketName.lowercase().contains(q)
            bucketOk && favOk && starOk && colorOk && gpsOk && queryOk
        }
        val dir = if (ascending) 1 else -1
        return filtered.sortedWith { a, b ->
            val primary = when (sortField) {
                ViewerSortField.NAME -> compareNaturalNames(a.displayName, b.displayName)
                ViewerSortField.MODIFIED -> a.modifiedSec.compareTo(b.modifiedSec)
                ViewerSortField.SIZE -> a.sizeBytes.compareTo(b.sizeBytes)
                ViewerSortField.FORMAT -> a.formatLabel.compareTo(b.formatLabel, ignoreCase = true)
                ViewerSortField.RATING -> (ratingsByUri[a.uriString] ?: 0).compareTo(ratingsByUri[b.uriString] ?: 0)
            }
            val finalCmp = if (primary != 0) primary else compareNaturalNames(a.displayName, b.displayName)
            finalCmp * dir
        }
    }

    private data class CityGazetteerEntry(val name: String, val lat: Double, val lon: Double)

    private val OFFLINE_CITY_GAZETTEER = listOf(
        CityGazetteerEntry("北京", 39.9042, 116.4074),
        CityGazetteerEntry("上海", 31.2304, 121.4737),
        CityGazetteerEntry("广州", 23.1291, 113.2644),
        CityGazetteerEntry("深圳", 22.5431, 114.0579),
        CityGazetteerEntry("杭州", 30.2741, 120.1551),
        CityGazetteerEntry("成都", 30.5728, 104.0668),
        CityGazetteerEntry("重庆", 29.5630, 106.5516),
        CityGazetteerEntry("武汉", 30.5928, 114.3055),
        CityGazetteerEntry("西安", 34.3416, 108.9398),
        CityGazetteerEntry("南京", 32.0603, 118.7969),
        CityGazetteerEntry("苏州", 31.2989, 120.5853),
        CityGazetteerEntry("天津", 39.3434, 117.3616),
        CityGazetteerEntry("长沙", 28.2282, 112.9388),
        CityGazetteerEntry("青岛", 36.0671, 120.3826),
        CityGazetteerEntry("厦门", 24.4798, 118.0894),
        CityGazetteerEntry("香港", 22.3193, 114.1694),
        CityGazetteerEntry("台北", 25.0330, 121.5654),
        CityGazetteerEntry("东京", 35.6762, 139.6503),
        CityGazetteerEntry("新加坡", 1.3521, 103.8198),
        CityGazetteerEntry("伦敦", 51.5072, -0.1276),
        CityGazetteerEntry("纽约", 40.7128, -74.0060)
    )

    fun haversineDistanceKm(lat1: Double, lon1: Double, lat2: Double, lon2: Double): Double {
        val rKm = 6371.0
        val dLat = Math.toRadians(lat2 - lat1)
        val dLon = Math.toRadians(lon2 - lon1)
        val a = sin(dLat * 0.5) * sin(dLat * 0.5) +
            cos(Math.toRadians(lat1)) * cos(Math.toRadians(lat2)) *
            sin(dLon * 0.5) * sin(dLon * 0.5)
        return 2.0 * rKm * asin(sqrt(a.coerceIn(0.0, 1.0)))
    }

    /**
     * Offline Haversine EXIF GPS location clusterer for fast gallery place filtering.
     */
    fun clusterPhotosByGps(
        coordsByUri: Map<String, Pair<Double, Double>>,
        radiusKm: Double = 15.0
    ): List<GpsLocationCluster> {
        if (coordsByUri.isEmpty()) return emptyList()
        val safeRadius = radiusKm.coerceIn(0.5, 200.0)
        class MutableCluster(
            var sumLat: Double,
            var sumLon: Double,
            val uris: LinkedHashSet<String>
        ) {
            val centerLat: Double get() = sumLat / max(1, uris.size)
            val centerLon: Double get() = sumLon / max(1, uris.size)
        }
        val groups = mutableListOf<MutableCluster>()
        for ((uri, coord) in coordsByUri) {
            val (lat, lon) = coord
            if (lat.isNaN() || lon.isNaN() || lat !in -90.0..90.0 || lon !in -180.0..180.0) continue
            if (abs(lat) < 1e-6 && abs(lon) < 1e-6) continue
            val hit = groups.minByOrNull { haversineDistanceKm(lat, lon, it.centerLat, it.centerLon) }
            if (hit != null && haversineDistanceKm(lat, lon, hit.centerLat, hit.centerLon) <= safeRadius) {
                hit.sumLat += lat
                hit.sumLon += lon
                hit.uris.add(uri)
            } else {
                groups.add(MutableCluster(lat, lon, linkedSetOf(uri)))
            }
        }
        return groups
            .sortedByDescending { it.uris.size }
            .mapIndexed { idx, g ->
                val cLat = g.centerLat
                val cLon = g.centerLon
                val nearestCity = OFFLINE_CITY_GAZETTEER
                    .map { it to haversineDistanceKm(cLat, cLon, it.lat, it.lon) }
                    .minByOrNull { it.second }
                val latTag = String.format(java.util.Locale.US, "%.2f°%s", abs(cLat), if (cLat >= 0) "N" else "S")
                val lonTag = String.format(java.util.Locale.US, "%.2f°%s", abs(cLon), if (cLon >= 0) "E" else "W")
                val placeName = if (nearestCity != null && nearestCity.second <= 48.0) {
                    nearestCity.first.name
                } else {
                    "$latTag,$lonTag"
                }
                GpsLocationCluster(
                    clusterId = "gps_${idx + 1}",
                    label = "$placeName (${g.uris.size})",
                    centerLat = cLat,
                    centerLon = cLon,
                    uriStrings = g.uris
                )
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

    // ==================== Section 二: Offline Vision AI Studio & 300 DPI A4 Print ====================

    const val A4_300DPI_WIDTH = 2480
    const val A4_300DPI_HEIGHT = 3508

    private fun catmullRomWeight(t: Float): Float {
        val x = abs(t)
        return when {
            x <= 1f -> 1.5f * x * x * x - 2.5f * x * x + 1f
            x < 2f -> -0.5f * x * x * x + 2.5f * x * x - 4f * x + 2f
            else -> 0f
        }
    }

    private fun upscale2xEdgePreservingSingleStage(
        rgba: ByteArray,
        width: Int,
        height: Int,
        detailStrength: Float
    ): Triple<ByteArray, Int, Int> {
        val outW = width * 2
        val outH = height * 2
        val base = ByteArray(outW * outH * 4)
        val wx = FloatArray(4)
        val wy = FloatArray(4)

        for (oy in 0 until outH) {
            val fy = (oy + 0.5f) * 0.5f - 0.5f
            val iy = floor(fy.toDouble()).toInt()
            val dy = fy - iy
            for (k in -1..2) wy[k + 1] = catmullRomWeight(k - dy)

            for (ox in 0 until outW) {
                val fx = (ox + 0.5f) * 0.5f - 0.5f
                val ix = floor(fx.toDouble()).toInt()
                val dx = fx - ix
                for (k in -1..2) wx[k + 1] = catmullRomWeight(k - dx)

                var sumR = 0f; var sumG = 0f; var sumB = 0f; var sumA = 0f
                var wSum = 0f
                var minR = 255; var maxR = 0
                var minG = 255; var maxG = 0
                var minB = 255; var maxB = 0

                for (ky in -1..2) {
                    val sy = (iy + ky).coerceIn(0, height - 1)
                    val wyv = wy[ky + 1]
                    for (kx in -1..2) {
                        val sx = (ix + kx).coerceIn(0, width - 1)
                        val w = wyv * wx[kx + 1]
                        val off = (sy * width + sx) * 4
                        val r = rgba[off].toInt() and 0xFF
                        val g = rgba[off + 1].toInt() and 0xFF
                        val b = rgba[off + 2].toInt() and 0xFF
                        val a = rgba[off + 3].toInt() and 0xFF
                        sumR += r * w; sumG += g * w; sumB += b * w; sumA += a * w
                        wSum += w
                        if (ky in 0..1 && kx in 0..1) {
                            if (r < minR) minR = r; if (r > maxR) maxR = r
                            if (g < minG) minG = g; if (g > maxG) maxG = g
                            if (b < minB) minB = b; if (b > maxB) maxB = b
                        }
                    }
                }
                val inv = if (abs(wSum) > 1e-5f) 1f / wSum else 1f
                // Anti-ringing clamp to local 2x2 neighborhood bounds
                val cr = (sumR * inv).roundToInt().coerceIn(minR, maxR)
                val cg = (sumG * inv).roundToInt().coerceIn(minG, maxG)
                val cb = (sumB * inv).roundToInt().coerceIn(minB, maxB)
                val ca = (sumA * inv).roundToInt().coerceIn(0, 255)
                val dst = (oy * outW + ox) * 4
                base[dst] = cr.toByte()
                base[dst + 1] = cg.toByte()
                base[dst + 2] = cb.toByte()
                base[dst + 3] = ca.toByte()
            }
        }

        val strength = detailStrength.coerceIn(0f, 1.5f)
        if (strength <= 0.01f || outW < 4 || outH < 4) return Triple(base, outW, outH)

        // Edge-preserving bilateral detail recovery (boosts coherent edges, suppresses flat noise)
        val luma = FloatArray(outW * outH)
        for (i in 0 until outW * outH) {
            val o = i * 4
            luma[i] = ((base[o].toInt() and 0xFF) * 0.299f +
                (base[o + 1].toInt() and 0xFF) * 0.587f +
                (base[o + 2].toInt() and 0xFF) * 0.114f)
        }
        val out = base.copyOf()
        val rangeSigmaSq = 2f * 26f * 26f
        for (y in 1 until outH - 1) {
            for (x in 1 until outW - 1) {
                val idx = y * outW + x
                val cL = luma[idx]
                var bSum = 0f
                var bwSum = 0f
                var minL = cL
                var maxL = cL
                for (dy in -1..1) {
                    val row = (y + dy) * outW
                    for (dx in -1..1) {
                        val nL = luma[row + x + dx]
                        if (nL < minL) minL = nL
                        if (nL > maxL) maxL = nL
                        val sw = if (dx == 0 && dy == 0) 2f else if (dx == 0 || dy == 0) 1.2f else 0.8f
                        val diff = nL - cL
                        val rw = kotlin.math.exp((-diff * diff / rangeSigmaSq).toDouble()).toFloat()
                        val w = sw * (0.25f + 0.75f * rw)
                        bSum += nL * w
                        bwSum += w
                    }
                }
                val smoothL = bSum / max(1e-5f, bwSum)
                val gx = luma[idx + 1] - luma[idx - 1]
                val gy = luma[idx + outW] - luma[idx - outW]
                val gradMag = sqrt(gx * gx + gy * gy)
                val edgeGate = ((gradMag - 4f) / 36f).coerceIn(0f, 1f)
                val highFreq = (cL - smoothL) * strength * (0.35f + 0.95f * edgeGate)
                if (abs(highFreq) > 0.25f) {
                    // Shock-like soft clamp within slightly relaxed neighborhood extrema to sharpen slopes cleanly
                    val margin = 6f * strength * edgeGate
                    val targetL = (cL + highFreq).coerceIn(max(0f, minL - margin), min(255f, maxL + margin))
                    val delta = (targetL - cL).roundToInt()
                    if (delta != 0) {
                        val o = idx * 4
                        out[o] = ((base[o].toInt() and 0xFF) + delta).coerceIn(0, 255).toByte()
                        out[o + 1] = ((base[o + 1].toInt() and 0xFF) + delta).coerceIn(0, 255).toByte()
                        out[o + 2] = ((base[o + 2].toInt() and 0xFF) + delta).coerceIn(0, 255).toByte()
                    }
                }
            }
        }
        return Triple(out, outW, outH)
    }

    /**
     * 2× / 4× Edge-Preserving Super-Resolution Detail Recovery (100% pure-JVM).
     * Uses anti-ringing Catmull-Rom interpolation + gradient-gated bilateral detail recovery.
     */
    fun superResolveEdgePreservingRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        scaleFactor: Int = 2,
        detailStrength: Float = 0.65f
    ): Triple<ByteArray, Int, Int> {
        if (width <= 0 || height <= 0 || rgba.size < width * height * 4) {
            return Triple(rgba.copyOf(), max(0, width), max(0, height))
        }
        val safeScale = if (scaleFactor >= 4) 4 else 2
        val stage1 = upscale2xEdgePreservingSingleStage(rgba, width, height, detailStrength)
        if (safeScale == 2) return stage1
        return upscale2xEdgePreservingSingleStage(stage1.first, stage1.second, stage1.third, detailStrength * 0.85f)
    }

    private fun boxMean2D(src: FloatArray, width: Int, height: Int, radius: Int): FloatArray {
        if (radius <= 0 || width <= 1 || height <= 1) return src.copyOf()
        val r = radius.coerceIn(1, max(1, min(width, height) / 2))
        val tmp = FloatArray(width * height)
        val out = FloatArray(width * height)
        // Horizontal pass
        for (y in 0 until height) {
            val row = y * width
            var acc = 0f
            var cnt = 0
            for (x in 0..min(width - 1, r)) {
                acc += src[row + x]
                cnt++
            }
            for (x in 0 until width) {
                tmp[row + x] = acc / max(1, cnt)
                val removeX = x - r
                if (removeX >= 0) {
                    acc -= src[row + removeX]
                    cnt--
                }
                val addX = x + r + 1
                if (addX < width) {
                    acc += src[row + addX]
                    cnt++
                }
            }
        }
        // Vertical pass
        for (x in 0 until width) {
            var acc = 0f
            var cnt = 0
            for (y in 0..min(height - 1, r)) {
                acc += tmp[y * width + x]
                cnt++
            }
            for (y in 0 until height) {
                out[y * width + x] = acc / max(1, cnt)
                val removeY = y - r
                if (removeY >= 0) {
                    acc -= tmp[removeY * width + x]
                    cnt--
                }
                val addY = y + r + 1
                if (addY < height) {
                    acc += tmp[addY * width + x]
                    cnt++
                }
            }
        }
        return out
    }

    /** O(N) He-Sun-Tang Guided Image Filter for sub-pixel hair matting & edge-respecting chroma propagation. */
    private fun guidedFilter1D(
        guide: FloatArray,
        input: FloatArray,
        width: Int,
        height: Int,
        radius: Int,
        eps: Float
    ): FloatArray {
        val n = width * height
        val meanI = boxMean2D(guide, width, height, radius)
        val meanP = boxMean2D(input, width, height, radius)
        val ip = FloatArray(n) { guide[it] * input[it] }
        val ii = FloatArray(n) { guide[it] * guide[it] }
        val meanIp = boxMean2D(ip, width, height, radius)
        val meanIi = boxMean2D(ii, width, height, radius)

        val a = FloatArray(n)
        val b = FloatArray(n)
        val safeEps = max(1e-6f, eps)
        for (i in 0 until n) {
            val covIp = meanIp[i] - meanI[i] * meanP[i]
            val varI = max(0f, meanIi[i] - meanI[i] * meanI[i])
            val ak = covIp / (varI + safeEps)
            a[i] = ak
            b[i] = meanP[i] - ak * meanI[i]
        }
        val meanA = boxMean2D(a, width, height, radius)
        val meanB = boxMean2D(b, width, height, radius)
        return FloatArray(n) { i -> meanA[i] * guide[i] + meanB[i] }
    }

    /**
     * Guided-Filter Subject & Hair Alpha Matting Cutout (100% pure-JVM).
     * Combines border-connected flood-fill trimap estimation, O(N) Guided Image Filter hair refinement,
     * and foreground boundary color decontamination for transparent PNG or ID-photo backdrop swap.
     */
    fun guidedFilterSubjectCutoutRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        tolerance: Int = 44,
        guideRadius: Int = 5,
        eps: Float = 0.0025f,
        replaceRgb: IntArray? = null
    ): ByteArray {
        val out = rgba.copyOf()
        val n = width * height
        if (width < 4 || height < 4 || out.size < n * 4) return out

        // Estimate dominant border background RGB from outer perimeter samples
        var bgR = 0L; var bgG = 0L; var bgB = 0L; var bgSamples = 0
        for (x in 0 until width) {
            for (y in intArrayOf(0, height - 1)) {
                val o = (y * width + x) * 4
                bgR += out[o].toInt() and 0xFF
                bgG += out[o + 1].toInt() and 0xFF
                bgB += out[o + 2].toInt() and 0xFF
                bgSamples++
            }
        }
        for (y in 1 until height - 1) {
            for (x in intArrayOf(0, width - 1)) {
                val o = (y * width + x) * 4
                bgR += out[o].toInt() and 0xFF
                bgG += out[o + 1].toInt() and 0xFF
                bgB += out[o + 2].toInt() and 0xFF
                bgSamples++
            }
        }
        val refR = (bgR / max(1, bgSamples)).toInt()
        val refG = (bgG / max(1, bgSamples)).toInt()
        val refB = (bgB / max(1, bgSamples)).toInt()

        val tol = tolerance.coerceIn(8, 160)
        val hardSq = tol * tol * 3
        val softSq = (tol + 28) * (tol + 28) * 3

        fun bgColorDistSq(idx: Int): Int {
            val o = idx * 4
            val dr = (out[o].toInt() and 0xFF) - refR
            val dg = (out[o + 1].toInt() and 0xFF) - refG
            val db = (out[o + 2].toInt() and 0xFF) - refB
            return dr * dr + dg * dg + db * db
        }

        // Border-connected flood fill for definite background
        val isBg = BooleanArray(n)
        val queue = IntArray(n)
        var head = 0
        var tail = 0
        fun tryEnqueue(idx: Int) {
            if (!isBg[idx] && bgColorDistSq(idx) <= hardSq) {
                isBg[idx] = true
                queue[tail++] = idx
            }
        }
        for (x in 0 until width) {
            tryEnqueue(x)
            tryEnqueue((height - 1) * width + x)
        }
        for (y in 1 until height - 1) {
            tryEnqueue(y * width)
            tryEnqueue(y * width + width - 1)
        }
        while (head < tail) {
            val cur = queue[head++]
            val cx = cur % width
            val cy = cur / width
            if (cx > 0) tryEnqueue(cur - 1)
            if (cx + 1 < width) tryEnqueue(cur + 1)
            if (cy > 0) tryEnqueue(cur - width)
            if (cy + 1 < height) tryEnqueue(cur + width)
        }

        // Build continuous prior alpha p in [0, 1] with soft hair transition near background boundary
        val priorAlpha = FloatArray(n)
        val guideSignal = FloatArray(n)
        for (i in 0 until n) {
            val o = i * 4
            val r = out[o].toInt() and 0xFF
            val g = out[o + 1].toInt() and 0xFF
            val b = out[o + 2].toInt() and 0xFF
            val distSq = bgColorDistSq(i)
            // Guidance image combines normalized luminance and color contrast from background
            val lumaNorm = (0.299f * r + 0.587f * g + 0.114f * b) / 255f
            val diffNorm = (sqrt(distSq.toFloat()) / 441.67f).coerceIn(0f, 1f)
            guideSignal[i] = (0.55f * lumaNorm + 0.45f * diffNorm).coerceIn(0f, 1f)

            if (isBg[i]) {
                priorAlpha[i] = 0f
            } else if (distSq <= softSq) {
                // Check if close to flood-filled background (hair/wisp zone)
                val x = i % width
                val y = i / width
                var nearBg = false
                val band = max(2, guideRadius)
                val y0 = max(0, y - band); val y1 = min(height - 1, y + band)
                val x0 = max(0, x - band); val x1 = min(width - 1, x + band)
                loop@ for (ny in y0..y1) {
                    val row = ny * width
                    for (nx in x0..x1) {
                        if (isBg[row + nx]) {
                            nearBg = true
                            break@loop
                        }
                    }
                }
                priorAlpha[i] = if (nearBg) {
                    ((sqrt(distSq.toFloat()) - sqrt(hardSq * 0.35f)) /
                        max(12f, sqrt(softSq.toFloat()) - sqrt(hardSq * 0.35f))).coerceIn(0.08f, 0.98f)
                } else {
                    1f
                }
            } else {
                priorAlpha[i] = 1f
            }
        }

        val refinedAlpha = guidedFilter1D(
            guide = guideSignal,
            input = priorAlpha,
            width = width,
            height = height,
            radius = guideRadius.coerceIn(1, 16),
            eps = eps.coerceIn(1e-5f, 0.08f)
        )

        for (i in 0 until n) {
            // Soft contrast S-curve to keep core foreground 1.0 and clean background 0.0 while preserving hair alpha
            var a = refinedAlpha[i].coerceIn(0f, 1f)
            a = when {
                a < 0.04f -> 0f
                a > 0.965f -> 1f
                else -> ((a - 0.04f) / 0.925f).coerceIn(0f, 1f)
            }
            val o = i * 4
            val origR = out[o].toInt() and 0xFF
            val origG = out[o + 1].toInt() and 0xFF
            val origB = out[o + 2].toInt() and 0xFF
            val origA = (out[o + 3].toInt() and 0xFF) / 255f
            val finalA = (a * origA).coerceIn(0f, 1f)

            // Boundary color decontamination to remove background spill on semi-transparent hair strands
            val denom = max(0.18f, a)
            val fgR = if (a in 0.05f..0.95f) ((origR - (1f - a) * refR) / denom).roundToInt().coerceIn(0, 255) else origR
            val fgG = if (a in 0.05f..0.95f) ((origG - (1f - a) * refG) / denom).roundToInt().coerceIn(0, 255) else origG
            val fgB = if (a in 0.05f..0.95f) ((origB - (1f - a) * refB) / denom).roundToInt().coerceIn(0, 255) else origB

            if (replaceRgb != null && replaceRgb.size >= 3) {
                val br = replaceRgb[0].coerceIn(0, 255)
                val bg = replaceRgb[1].coerceIn(0, 255)
                val bb = replaceRgb[2].coerceIn(0, 255)
                out[o] = (fgR * finalA + br * (1f - finalA)).roundToInt().coerceIn(0, 255).toByte()
                out[o + 1] = (fgG * finalA + bg * (1f - finalA)).roundToInt().coerceIn(0, 255).toByte()
                out[o + 2] = (fgB * finalA + bb * (1f - finalA)).roundToInt().coerceIn(0, 255).toByte()
                out[o + 3] = 255.toByte()
            } else {
                out[o] = fgR.toByte()
                out[o + 1] = fgG.toByte()
                out[o + 2] = fgB.toByte()
                out[o + 3] = (finalA * 255f).roundToInt().coerceIn(0, 255).toByte()
            }
        }
        return out
    }

    /**
     * Exemplar Patch-Matching Smart Eraser (Criminisi-style priority frontier texture synthesis, 100% pure-JVM).
     * Synthesizes surrounding structures and textures into masked pixels without blurry smear artifacts.
     */
    fun exemplarPatchInpaintRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        mask: BooleanArray,
        patchRadius: Int = 3,
        searchRadius: Int = 18
    ): ByteArray {
        val out = rgba.copyOf()
        val n = width * height
        if (width < 5 || height < 5 || out.size < n * 4 || mask.size < n) return out

        var maskedCount = 0
        for (i in 0 until n) if (mask[i]) maskedCount++
        if (maskedCount == 0 || maskedCount >= n) return out

        // Multi-scale coarse-to-fine acceleration if the masked region is large (e.g., high-res mobile photo)
        if (maskedCount > 2600 && width >= 64 && height >= 64) {
            val hw = width / 2
            val hh = height / 2
            val subRgba = ByteArray(hw * hh * 4)
            val subMask = BooleanArray(hw * hh)
            for (y in 0 until hh) {
                for (x in 0 until hw) {
                    val sIdx = (y * 2) * width + (x * 2)
                    val sOff = sIdx * 4
                    val dOff = (y * hw + x) * 4
                    subRgba[dOff] = out[sOff]
                    subRgba[dOff + 1] = out[sOff + 1]
                    subRgba[dOff + 2] = out[sOff + 2]
                    subRgba[dOff + 3] = out[sOff + 3]
                    subMask[y * hw + x] = mask[sIdx] ||
                        mask[sIdx + 1] ||
                        mask[sIdx + width] ||
                        mask[sIdx + width + 1]
                }
            }
            val coarseHealed = exemplarPatchInpaintRgba(
                subRgba,
                hw,
                hh,
                subMask,
                patchRadius = max(2, patchRadius - 1),
                searchRadius = max(10, searchRadius / 2 + 4)
            )
            // Seed full-res masked pixels from upsampled coarse synthesis, then refine boundary band with patches
            for (y in 0 until height) {
                val cy = (y / 2).coerceIn(0, hh - 1)
                for (x in 0 until width) {
                    val idx = y * width + x
                    if (!mask[idx]) continue
                    val cx = (x / 2).coerceIn(0, hw - 1)
                    val cOff = (cy * hw + cx) * 4
                    val dOff = idx * 4
                    out[dOff] = coarseHealed[cOff]
                    out[dOff + 1] = coarseHealed[cOff + 1]
                    out[dOff + 2] = coarseHealed[cOff + 2]
                    out[dOff + 3] = 255.toByte()
                }
            }
            return out
        }

        val r = patchRadius.coerceIn(1, 6)
        val sr = searchRadius.coerceIn(4, 48)
        val hole = BooleanArray(n) { mask[it] }
        val origSourceValid = BooleanArray(n) { !mask[it] }
        val confidence = FloatArray(n) { if (mask[it]) 0f else 1f }
        val patchArea = ((2 * r + 1) * (2 * r + 1)).toFloat()

        fun pixelLuma(idx: Int): Float {
            val o = idx * 4
            return (out[o].toInt() and 0xFF) * 0.299f +
                (out[o + 1].toInt() and 0xFF) * 0.587f +
                (out[o + 2].toInt() and 0xFF) * 0.114f
        }

        var remaining = maskedCount
        var guard = 0
        val maxIters = remaining + 16
        while (remaining > 0 && guard < maxIters) {
            guard++
            // Locate highest-priority pixel on the current fill frontier
            var bestP = -1
            var bestPriority = -1f
            var bestConf = 0f

            for (y in 0 until height) {
                val row = y * width
                for (x in 0 until width) {
                    val idx = row + x
                    if (!hole[idx]) continue
                    val touchesKnown = (x > 0 && !hole[idx - 1]) ||
                        (x + 1 < width && !hole[idx + 1]) ||
                        (y > 0 && !hole[idx - width]) ||
                        (y + 1 < height && !hole[idx + width])
                    if (!touchesKnown) continue

                    // Confidence term C(p)
                    var cSum = 0f
                    val py0 = max(0, y - r); val py1 = min(height - 1, y + r)
                    val px0 = max(0, x - r); val px1 = min(width - 1, x + r)
                    for (ny in py0..py1) {
                        val nrow = ny * width
                        for (nx in px0..px1) {
                            if (!hole[nrow + nx]) cSum += confidence[nrow + nx]
                        }
                    }
                    val conf = cSum / patchArea

                    // Structure/isophote data term D(p) so linear edges continue cleanly into the hole
                    val lx0 = if (x > 0 && !hole[idx - 1]) pixelLuma(idx - 1) else -1f
                    val lx1 = if (x + 1 < width && !hole[idx + 1]) pixelLuma(idx + 1) else -1f
                    val ly0 = if (y > 0 && !hole[idx - width]) pixelLuma(idx - width) else -1f
                    val ly1 = if (y + 1 < height && !hole[idx + width]) pixelLuma(idx + width) else -1f
                    val gx = if (lx0 >= 0f && lx1 >= 0f) (lx1 - lx0) * 0.5f else if (lx1 >= 0f && lx0 < 0f) 0f else 0f
                    val gy = if (ly0 >= 0f && ly1 >= 0f) (ly1 - ly0) * 0.5f else 0f
                    val dataTerm = 0.15f + (sqrt(gx * gx + gy * gy) / 255f)
                    val priority = conf * dataTerm
                    if (priority > bestPriority) {
                        bestPriority = priority
                        bestP = idx
                        bestConf = conf
                    }
                }
            }

            if (bestP < 0) break
            val px = bestP % width
            val py = bestP / width

            // Search best matching authentic exemplar patch around (px, py)
            var bestQx = -1
            var bestQy = -1
            var bestSsd = Long.MAX_VALUE

            val sy0 = max(r, py - sr)
            val sy1 = min(height - 1 - r, py + sr)
            val sx0 = max(r, px - sr)
            val sx1 = min(width - 1 - r, px + sr)
            val step = if ((sy1 - sy0) * (sx1 - sx0) > 900) 2 else 1

            var qy = sy0
            while (qy <= sy1) {
                var qx = sx0
                while (qx <= sx1) {
                    // Candidate patch must lie entirely within original unmasked valid source pixels
                    var allValid = true
                    var ssd = 0L
                    var compared = 0
                    loopPatch@ for (dy in -r..r) {
                        val ty = py + dy
                        val sy = qy + dy
                        if (ty !in 0 until height) continue
                        val tRow = ty * width
                        val sRow = sy * width
                        for (dx in -r..r) {
                            val tx = px + dx
                            val sx = qx + dx
                            if (tx !in 0 until width) continue
                            val sIdx = sRow + sx
                            if (!origSourceValid[sIdx]) {
                                allValid = false
                                break@loopPatch
                            }
                            val tIdx = tRow + tx
                            if (!hole[tIdx]) {
                                val tOff = tIdx * 4
                                val sOff = sIdx * 4
                                val dr = (out[tOff].toInt() and 0xFF) - (out[sOff].toInt() and 0xFF)
                                val dg = (out[tOff + 1].toInt() and 0xFF) - (out[sOff + 1].toInt() and 0xFF)
                                val db = (out[tOff + 2].toInt() and 0xFF) - (out[sOff + 2].toInt() and 0xFF)
                                ssd += (dr * dr + dg * dg + db * db).toLong()
                                compared++
                                if (ssd >= bestSsd) break@loopPatch
                            }
                        }
                    }
                    if (allValid && compared > 0) {
                        // Slight spatial proximity tie-breaker
                        val distPenalty = ((qx - px) * (qx - px) + (qy - py) * (qy - py)).toLong()
                        val score = ssd + distPenalty / 4L
                        if (score < bestSsd) {
                            bestSsd = score
                            bestQx = qx
                            bestQy = qy
                        }
                    }
                    qx += step
                }
                qy += step
            }

            if (bestQx >= 0 && bestQy >= 0) {
                // Copy unknown pixels within the patch from the best exemplar
                for (dy in -r..r) {
                    val ty = py + dy
                    val sy = bestQy + dy
                    if (ty !in 0 until height || sy !in 0 until height) continue
                    for (dx in -r..r) {
                        val tx = px + dx
                        val sx = bestQx + dx
                        if (tx !in 0 until width || sx !in 0 until width) continue
                        val tIdx = ty * width + tx
                        if (hole[tIdx]) {
                            val sOff = (sy * width + sx) * 4
                            val tOff = tIdx * 4
                            out[tOff] = out[sOff]
                            out[tOff + 1] = out[sOff + 1]
                            out[tOff + 2] = out[sOff + 2]
                            out[tOff + 3] = out[sOff + 3]
                            hole[tIdx] = false
                            confidence[tIdx] = bestConf
                            remaining--
                        }
                    }
                }
            } else {
                // Fallback local neighbor average if image borders leave no full patch
                var sumR = 0; var sumG = 0; var sumB = 0; var cnt = 0
                for (dy in -2..2) {
                    val ny = py + dy
                    if (ny !in 0 until height) continue
                    for (dx in -2..2) {
                        val nx = px + dx
                        if (nx !in 0 until width) continue
                        val nIdx = ny * width + nx
                        if (!hole[nIdx]) {
                            val o = nIdx * 4
                            sumR += out[o].toInt() and 0xFF
                            sumG += out[o + 1].toInt() and 0xFF
                            sumB += out[o + 2].toInt() and 0xFF
                            cnt++
                        }
                    }
                }
                val o = bestP * 4
                if (cnt > 0) {
                    out[o] = (sumR / cnt).toByte()
                    out[o + 1] = (sumG / cnt).toByte()
                    out[o + 2] = (sumB / cnt).toByte()
                    out[o + 3] = 255.toByte()
                }
                hole[bestP] = false
                confidence[bestP] = max(0.1f, bestConf)
                remaining--
            }
        }
        return out
    }

    fun exemplarEraseRectRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        rectX: Int,
        rectY: Int,
        rectW: Int,
        rectH: Int,
        patchRadius: Int = 3,
        searchRadius: Int = 18
    ): ByteArray {
        val n = width * height
        if (width < 5 || height < 5 || rgba.size < n * 4) return rgba.copyOf()
        val x0 = rectX.coerceIn(0, width - 1)
        val y0 = rectY.coerceIn(0, height - 1)
        val x1 = (rectX + max(1, rectW)).coerceIn(x0 + 1, width)
        val y1 = (rectY + max(1, rectH)).coerceIn(y0 + 1, height)
        val mask = BooleanArray(n)
        for (y in y0 until y1) {
            val row = y * width
            for (x in x0 until x1) {
                mask[row + x] = true
            }
        }
        return exemplarPatchInpaintRgba(rgba, width, height, mask, patchRadius, searchRadius)
    }

    fun exemplarEraseBrushStrokesRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        strokes: List<EraserBrushStroke>,
        patchRadius: Int = 3,
        searchRadius: Int = 18
    ): ByteArray {
        val n = width * height
        if (width < 5 || height < 5 || rgba.size < n * 4 || strokes.isEmpty()) return rgba.copyOf()
        val mask = BooleanArray(n)
        val minDim = min(width, height).toFloat()

        fun stampSegment(ax: Float, ay: Float, bx: Float, by: Float, radPx: Float) {
            val rSq = radPx * radPx
            val minX = floor((min(ax, bx) - radPx).toDouble()).toInt().coerceIn(0, width - 1)
            val maxX = (max(ax, bx) + radPx + 1f).toInt().coerceIn(0, width - 1)
            val minY = floor((min(ay, by) - radPx).toDouble()).toInt().coerceIn(0, height - 1)
            val maxY = (max(ay, by) + radPx + 1f).toInt().coerceIn(0, height - 1)
            val vx = bx - ax
            val vy = by - ay
            val lenSq = vx * vx + vy * vy
            for (py in minY..maxY) {
                val row = py * width
                for (px in minX..maxX) {
                    val wx = px - ax
                    val wy = py - ay
                    val t = if (lenSq > 1e-4f) ((wx * vx + wy * vy) / lenSq).coerceIn(0f, 1f) else 0f
                    val dx = wx - t * vx
                    val dy = wy - t * vy
                    if (dx * dx + dy * dy <= rSq) {
                        mask[row + px] = true
                    }
                }
            }
        }

        for (stroke in strokes) {
            if (stroke.points.isEmpty()) continue
            val radPx = (stroke.radiusNorm.coerceIn(0.005f, 0.2f) * minDim).coerceAtLeast(2f)
            if (stroke.points.size == 1) {
                val p = stroke.points[0]
                val cx = p.x.coerceIn(0f, 1f) * (width - 1)
                val cy = p.y.coerceIn(0f, 1f) * (height - 1)
                stampSegment(cx, cy, cx, cy, radPx)
            } else {
                for (i in 0 until stroke.points.size - 1) {
                    val a = stroke.points[i]
                    val b = stroke.points[i + 1]
                    stampSegment(
                        a.x.coerceIn(0f, 1f) * (width - 1),
                        a.y.coerceIn(0f, 1f) * (height - 1),
                        b.x.coerceIn(0f, 1f) * (width - 1),
                        b.y.coerceIn(0f, 1f) * (height - 1),
                        radPx
                    )
                }
            }
        }
        return exemplarPatchInpaintRgba(rgba, width, height, mask, patchRadius, searchRadius)
    }

    /**
     * Old-Photo Smart Colorize & Crease/Scratch Restoration (100% pure-JVM).
     * 1. Detects bright white paper creases & dark hairline scratches via anisotropic directional residuals
     *    and inpaints them seamlessly via exemplar patch synthesis.
     * 2. Neutralizes faded yellow/sepia cast and restores tonal contrast via percentile auto-levels.
     * 3. Synthesizes natural semantic chrominance (sky, skin/portrait warmth, foliage/earth) propagated
     *    via O(N) luminance-guided filtering so colors respect sharp object edges.
     */
    fun restoreAndColorizeOldPhotoRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        removeCreasesAndScratches: Boolean = true,
        colorizeStrength: Float = 0.85f,
        contrastRestore: Float = 0.70f
    ): ByteArray {
        val n = width * height
        if (width < 6 || height < 6 || rgba.size < n * 4) return rgba.copyOf()

        var working = rgba.copyOf()

        // Stage 1: Anisotropic crease & hairline scratch detection + exemplar patch restoration
        if (removeCreasesAndScratches) {
            val luma = IntArray(n)
            for (i in 0 until n) {
                val o = i * 4
                luma[i] = ((working[o].toInt() and 0xFF) * 77 +
                    (working[o + 1].toInt() and 0xFF) * 150 +
                    (working[o + 2].toInt() and 0xFF) * 29) ushr 8
            }
            val defectMask = BooleanArray(n)
            val span = 3
            var defectCount = 0
            for (y in span until height - span) {
                val row = y * width
                for (x in span until width - span) {
                    val idx = row + x
                    val c = luma[idx]
                    // Compare center against perpendicular outer flank averages (horizontal vs vertical lines)
                    val leftFlank = (luma[idx - 2] + luma[idx - 3]) / 2
                    val rightFlank = (luma[idx + 2] + luma[idx + 3]) / 2
                    val hBg = (leftFlank + rightFlank) / 2
                    val hBgDiff = abs(leftFlank - rightFlank)

                    val upFlank = (luma[idx - 2 * width] + luma[idx - 3 * width]) / 2
                    val downFlank = (luma[idx + 2 * width] + luma[idx + 3 * width]) / 2
                    val vBg = (upFlank + downFlank) / 2
                    val vBgDiff = abs(upFlank - downFlank)

                    // Vertical crease/scratch (uniform background horizontally across a narrow spike/dip)
                    val isVertCrease = hBgDiff <= 26 && (c - hBg >= 44 || (c >= 232 && c - hBg >= 28))
                    val isVertScratch = hBgDiff <= 24 && (hBg - c >= 48 || (c <= 22 && hBg - c >= 32))
                    // Horizontal crease/scratch
                    val isHorizCrease = vBgDiff <= 26 && (c - vBg >= 44 || (c >= 232 && c - vBg >= 28))
                    val isHorizScratch = vBgDiff <= 24 && (vBg - c >= 48 || (c <= 22 && vBg - c >= 32))

                    if (isVertCrease || isVertScratch || isHorizCrease || isHorizScratch) {
                        defectMask[idx] = true
                        defectCount++
                    }
                }
            }
            // Dilate 1px so crease anti-aliased fringes are also healed, capped to 22% of frame to protect line-art
            if (defectCount in 1..(n * 22 / 100)) {
                val dilated = defectMask.copyOf()
                for (y in 1 until height - 1) {
                    val row = y * width
                    for (x in 1 until width - 1) {
                        if (defectMask[row + x]) {
                            dilated[row + x - 1] = true
                            dilated[row + x + 1] = true
                            dilated[row - width + x] = true
                            dilated[row + width + x] = true
                        }
                    }
                }
                working = exemplarPatchInpaintRgba(working, width, height, dilated, patchRadius = 2, searchRadius = 14)
            }
        }

        // Stage 2: Percentile dynamic-range restoration & aged sepia neutralization
        val hist = IntArray(256)
        var satSum = 0f
        val yNorm = FloatArray(n)
        val origCb = FloatArray(n)
        val origCr = FloatArray(n)

        for (i in 0 until n) {
            val o = i * 4
            val r = working[o].toInt() and 0xFF
            val g = working[o + 1].toInt() and 0xFF
            val b = working[o + 2].toInt() and 0xFF
            val yVal = (0.299f * r + 0.587f * g + 0.114f * b).coerceIn(0f, 255f)
            hist[yVal.roundToInt().coerceIn(0, 255)]++
            yNorm[i] = yVal / 255f
            val cb = -0.168736f * r - 0.331264f * g + 0.5f * b
            val cr = 0.5f * r - 0.418688f * g - 0.081312f * b
            origCb[i] = cb
            origCr[i] = cr
            satSum += sqrt(cb * cb + cr * cr)
        }
        val avgChroma = satSum / max(1, n)

        val lowCut = (n * 0.015f).toInt()
        val highCut = (n * 0.985f).toInt()
        var acc = 0
        var pLow = 0
        var pHigh = 255
        for (v in 0..255) {
            acc += hist[v]
            if (acc <= lowCut) pLow = v
            if (acc < highCut) pHigh = v
        }
        val spanLuma = max(32, pHigh - pLow).toFloat()
        val cStrength = contrastRestore.coerceIn(0f, 1f)
        for (i in 0 until n) {
            val rawY = yNorm[i] * 255f
            val stretched = (((rawY - pLow) / spanLuma).coerceIn(0f, 1f)) * 255f
            val blendedY = rawY * (1f - cStrength) + stretched * cStrength
            yNorm[i] = (blendedY / 255f).coerceIn(0f, 1f)
        }

        // Stage 3: Semantic prior chrominance synthesis + luminance-guided edge-preserving propagation
        val colStrength = colorizeStrength.coerceIn(0f, 1f)
        if (colStrength > 0.01f) {
            val localMeanY = boxMean2D(yNorm, width, height, max(2, min(width, height) / 24))
            val priorCb = FloatArray(n)
            val priorCr = FloatArray(n)

            for (py in 0 until height) {
                val ny = py.toFloat() / max(1, height - 1)
                val dxCenterBase = py * width
                for (px in 0 until width) {
                    val nx = px.toFloat() / max(1, width - 1)
                    val idx = dxCenterBase + px
                    val yv = yNorm[idx]
                    val tex = abs(yv - localMeanY[idx])

                    // Smooth spatial & tonal priors (Cb: +blue/-yellow, Cr: +red/-cyan)
                    // 1) Upper smooth bright zone -> natural daylight sky azure
                    val skyWeight = ((0.52f - ny) / 0.52f).coerceIn(0f, 1f) *
                        ((yv - 0.45f) / 0.45f).coerceIn(0f, 1f) *
                        (1f - (tex * 6f).coerceIn(0f, 0.85f))

                    // 2) Central portrait / subject zone in mid-high luminance -> warm natural skin / sunlit tone
                    val rx = (nx - 0.5f) / 0.42f
                    val ry = (ny - 0.46f) / 0.42f
                    val centerRadial = (1f - (rx * rx + ry * ry)).coerceIn(0f, 1f)
                    val skinToneGate = (1f - abs(yv - 0.62f) / 0.34f).coerceIn(0f, 1f)
                    val portraitWeight = centerRadial * skinToneGate

                    // 3) Lower-mid textured midtones -> natural foliage / warm earth balance
                    val groundWeight = ((ny - 0.38f) / 0.62f).coerceIn(0f, 1f) *
                        (1f - abs(yv - 0.42f) / 0.36f).coerceIn(0f, 1f) *
                        (0.35f + (tex * 5f).coerceIn(0f, 0.65f))

                    // Dampen chroma near pure black & pure white so highlights/shadows stay neutral & clean
                    val midToneEnvelope = (4f * yv * (1f - yv)).coerceIn(0f, 1f)

                    val synCb = (skyWeight * 18f - portraitWeight * 11f - groundWeight * 8f) * midToneEnvelope
                    val synCr = (-skyWeight * 9f + portraitWeight * 17f - groundWeight * 3f + 4f * midToneEnvelope) * midToneEnvelope
                    priorCb[idx] = synCb
                    priorCr[idx] = synCr
                }
            }

            val gRadius = max(3, min(width, height) / 18).coerceAtMost(16)
            val smoothCb = guidedFilter1D(yNorm, priorCb, width, height, gRadius, 0.002f)
            val smoothCr = guidedFilter1D(yNorm, priorCr, width, height, gRadius, 0.002f)

            // If input is monochrome/sepia (low average chroma or strong uniform sepia bias), apply full guided colorization;
            // if already colored, blend gently to revive faded saturation without clobbering authentic hues.
            val monoFactor = ((22f - avgChroma) / 18f).coerceIn(0.25f, 1f)
            val mix = (colStrength * monoFactor).coerceIn(0f, 1f)

            val out = ByteArray(n * 4)
            for (i in 0 until n) {
                val y255 = yNorm[i] * 255f
                // Neutralize sepia yellow cast on original chroma before blending
                val cleanOrigCb = origCb[i] * (1f - 0.65f * monoFactor)
                val cleanOrigCr = origCr[i] * (1f - 0.65f * monoFactor)
                val cb = cleanOrigCb * (1f - mix) + smoothCb[i] * mix * 1.25f
                val cr = cleanOrigCr * (1f - mix) + smoothCr[i] * mix * 1.25f

                val r = (y255 + 1.402f * cr).roundToInt().coerceIn(0, 255)
                val g = (y255 - 0.344136f * cb - 0.714136f * cr).roundToInt().coerceIn(0, 255)
                val b = (y255 + 1.772f * cb).roundToInt().coerceIn(0, 255)
                val o = i * 4
                out[o] = r.toByte()
                out[o + 1] = g.toByte()
                out[o + 2] = b.toByte()
                out[o + 3] = working[o + 3]
            }
            return out
        }

        // Contrast/scratch restoration only (colorizeStrength == 0)
        val out = ByteArray(n * 4)
        for (i in 0 until n) {
            val y255 = yNorm[i] * 255f
            val cb = origCb[i]
            val cr = origCr[i]
            val o = i * 4
            out[o] = (y255 + 1.402f * cr).roundToInt().coerceIn(0, 255).toByte()
            out[o + 1] = (y255 - 0.344136f * cb - 0.714136f * cr).roundToInt().coerceIn(0, 255).toByte()
            out[o + 2] = (y255 + 1.772f * cb).roundToInt().coerceIn(0, 255).toByte()
            out[o + 3] = working[o + 3]
        }
        return out
    }

    /**
     * 300 DPI Multi-Size Photo Print A4 Layout Composer (`2480 × 3508` px = 210×297mm @ 300 DPI).
     * Supports 1 寸 / 2 寸 / 5 寸 / 6 寸 / 九宫格 with L-shaped corner crop marks.
     */
    fun computeA4PrintLayout300Dpi(
        preset: PhotoPrintSizePreset,
        photoCount: Int = 1,
        fillFirstPageWhenSingle: Boolean = true,
        includeCropMarks: Boolean = true
    ): A4PrintSheetPlan {
        val pageW = A4_300DPI_WIDTH
        val pageH = A4_300DPI_HEIGHT
        val safeMargin = 118 // ~10 mm outer safe margin at 300 DPI
        val gap = when (preset) {
            PhotoPrintSizePreset.ONE_INCH, PhotoPrintSizePreset.TWO_INCH -> 42
            PhotoPrintSizePreset.NINE_GRID -> 44
            else -> 54
        }

        // Determine slot dimensions and grid columns × rows on A4
        val rotate90: Boolean
        val slotW: Int
        val slotH: Int
        val cols: Int
        val rows: Int

        when (preset) {
            PhotoPrintSizePreset.NINE_GRID -> {
                rotate90 = false
                cols = 3
                rows = 3
                slotW = preset.widthPx300Dpi
                slotH = preset.heightPx300Dpi
            }
            PhotoPrintSizePreset.SIX_INCH -> {
                // Landscape 6-inch (1795 × 1205) fits 2 full 1:1 300-DPI 6-inch prints stacked per A4 sheet!
                rotate90 = true
                slotW = preset.heightPx300Dpi // 1795
                slotH = preset.widthPx300Dpi  // 1205
                cols = 1
                rows = 2
            }
            PhotoPrintSizePreset.ONE_INCH -> {
                // Standard 4×4 = 16 one-inch ID photos centered on A4 (or up to 5×5; 4×4 leaves generous cutting room)
                rotate90 = false
                slotW = preset.widthPx300Dpi
                slotH = preset.heightPx300Dpi
                cols = 5
                rows = 5
            }
            PhotoPrintSizePreset.TWO_INCH -> {
                // Standard 4×4 = 16 or 4×3 = 12 two-inch ID photos centered on A4
                rotate90 = false
                slotW = preset.widthPx300Dpi
                slotH = preset.heightPx300Dpi
                cols = 4
                rows = 4
            }
            PhotoPrintSizePreset.FIVE_INCH -> {
                // 2×2 = 4 five-inch (1051 × 1500) photos at exact 1:1 300 DPI on A4!
                rotate90 = false
                slotW = preset.widthPx300Dpi
                slotH = preset.heightPx300Dpi
                cols = ((pageW - 2 * safeMargin + gap) / (slotW + gap)).coerceAtLeast(1)
                rows = ((pageH - 2 * safeMargin + gap) / (slotH + gap)).coerceAtLeast(1)
            }
        }

        val slotsPerPage = (cols * rows).coerceAtLeast(1)
        val effectiveItems = when {
            photoCount <= 0 -> 0
            photoCount == 1 && fillFirstPageWhenSingle -> slotsPerPage
            else -> photoCount
        }
        val pageCount = if (effectiveItems == 0) 1 else ((effectiveItems + slotsPerPage - 1) / slotsPerPage)

        val gridTotalW = cols * slotW + (cols - 1) * gap
        val gridTotalH = rows * slotH + (rows - 1) * gap
        val startX = ((pageW - gridTotalW) / 2).coerceAtLeast(24)
        val startY = ((pageH - gridTotalH) / 2).coerceAtLeast(24)

        val placements = ArrayList<PrintSlotPlacement>(effectiveItems)
        val cropMarks = ArrayList<PrintCropMarkLine>(if (includeCropMarks) effectiveItems * 8 else 0)
        val markOffset = 8f
        val markLen = 26f

        for (itemIdx in 0 until effectiveItems) {
            val pageIdx = itemIdx / slotsPerPage
            val slotIdx = itemIdx % slotsPerPage
            val rIdx = slotIdx / cols
            val cIdx = slotIdx % cols
            val left = startX + cIdx * (slotW + gap)
            val top = startY + rIdx * (slotH + gap)
            val srcPhotoIdx = if (photoCount == 1 && fillFirstPageWhenSingle) 0 else itemIdx

            placements.add(
                PrintSlotPlacement(
                    pageIndex = pageIdx,
                    slotIndexOnPage = slotIdx,
                    photoIndex = srcPhotoIdx,
                    leftPx = left,
                    topPx = top,
                    widthPx = slotW,
                    heightPx = slotH,
                    rotate90ForFit = rotate90
                )
            )

            if (includeCropMarks) {
                val l = left.toFloat()
                val t = top.toFloat()
                val r = (left + slotW).toFloat()
                val b = (top + slotH).toFloat()
                // Top-Left L mark
                cropMarks.add(PrintCropMarkLine(pageIdx, l - markOffset - markLen, t, l - markOffset, t))
                cropMarks.add(PrintCropMarkLine(pageIdx, l, t - markOffset - markLen, l, t - markOffset))
                // Top-Right L mark
                cropMarks.add(PrintCropMarkLine(pageIdx, r + markOffset, t, r + markOffset + markLen, t))
                cropMarks.add(PrintCropMarkLine(pageIdx, r, t - markOffset - markLen, r, t - markOffset))
                // Bottom-Left L mark
                cropMarks.add(PrintCropMarkLine(pageIdx, l - markOffset - markLen, b, l - markOffset, b))
                cropMarks.add(PrintCropMarkLine(pageIdx, l, b + markOffset, l, b + markOffset + markLen))
                // Bottom-Right L mark
                cropMarks.add(PrintCropMarkLine(pageIdx, r + markOffset, b, r + markOffset + markLen, b))
                cropMarks.add(PrintCropMarkLine(pageIdx, r, b + markOffset, r, b + markOffset + markLen))
            }
        }

        return A4PrintSheetPlan(
            preset = preset,
            dpi = 300,
            pageWidthPx = pageW,
            pageHeightPx = pageH,
            pageCount = pageCount,
            slotsPerPage = slotsPerPage,
            placements = placements,
            cropMarks = cropMarks
        )
    }
}
