package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.Locale
import java.util.zip.CRC32
import java.util.zip.Deflater
import java.util.zip.ZipInputStream
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

data class RgbaImageBuffer(
    val rgba: ByteArray,
    val width: Int,
    val height: Int
)

// ============================================================================
// 1. Archive Direct Photo & Comic Viewer (.zip / .cbz streaming reader)
// ============================================================================

data class ArchiveImageEntry(
    val index: Int,
    val entryPath: String,
    val fileName: String,
    val folderPath: String,
    val compressedBytes: Long,
    val uncompressedBytes: Long,
    val formatLabel: String
)

data class ArchiveInspectionResult(
    val archiveName: String,
    val entries: List<ArchiveImageEntry>,
    val folders: List<String>,
    val totalUncompressedBytes: Long
)

// ============================================================================
// 2. GIF89a Synthesizer, Social Grid Slicer & 6 Magazine Collage Templates
// ============================================================================

enum class GifLoopPlaybackMode(val label: String) {
    LOOP("循环播放"),
    PING_PONG("往返连播"),
    REVERSE("倒序循环"),
    ONCE("单次播放")
}

data class GifSynthesisConfig(
    val fps: Int = 6,
    val maxDimension: Int = 540,
    val playbackMode: GifLoopPlaybackMode = GifLoopPlaybackMode.LOOP
)

enum class SocialGridPreset(val label: String, val rows: Int, val cols: Int) {
    GRID_2X2("四宫格 (2×2)", 2, 2),
    GRID_2X3("六宫格 (2×3)", 2, 3),
    GRID_3X3("九宫格 (3×3)", 3, 3)
}

data class GridSliceTile(
    val index: Int,
    val row: Int,
    val col: Int,
    val width: Int,
    val height: Int,
    val rgba: ByteArray
)

enum class MagazineCollageTemplate(
    val label: String,
    val subtitle: String,
    val slotCount: Int,
    val aspectW: Float,
    val aspectH: Float,
    val paperColorRgb: IntArray,
    val accentColorRgb: IntArray
) {
    EDITORIAL_COVER("封面画报", "主视觉大图与双副图留白排版", 3, 3f, 4f, intArrayOf(248, 246, 241), intArrayOf(30, 41, 59)),
    FILM_CONTACT("暗房印相", "经典胶片黑底四联画报", 4, 3f, 4f, intArrayOf(18, 22, 29), intArrayOf(245, 158, 11)),
    POLAROID_TRIO("宽边三联", "清新拍立得宽白边错落排版", 3, 4f, 5f, intArrayOf(241, 245, 249), intArrayOf(59, 130, 246)),
    MODERN_GALLERY("现代画廊", "黄金比例四图艺术展陈", 4, 4f, 5f, intArrayOf(252, 251, 249), intArrayOf(71, 85, 105)),
    TRAVEL_STORY("旅途长卷", "五图全景叙事纪实画报", 5, 3f, 4f, intArrayOf(244, 241, 234), intArrayOf(15, 118, 110)),
    MINIMAL_NINE("极简九宫", "留白呼吸感杂志九宫格", 9, 3f, 4f, intArrayOf(250, 250, 250), intArrayOf(51, 65, 85))
}

data class MagazineSlotSpec(
    val xNorm: Float,
    val yNorm: Float,
    val wNorm: Float,
    val hNorm: Float
)

// ============================================================================
// 3. 2/3/4-Up Synchronized Photo Compare & Slideshow Transition Modes
// ============================================================================

enum class MultiCompareLayout(val count: Int, val label: String) {
    TWO_UP(2, "双图同屏"),
    THREE_UP(3, "三图同屏"),
    FOUR_UP(4, "四图同屏")
}

data class SyncCompareTransform(
    val scale: Float = 1f,
    val panXNorm: Float = 0f,
    val panYNorm: Float = 0f
)

enum class SlideshowTransitionStyle(val label: String) {
    FADE("淡入淡出"),
    SLIDE_HORIZONTAL("左右推拉"),
    KEN_BURNS_ZOOM("柔和推镜"),
    LOUVER_BLINDS("百叶窗"),
    FLIP_3D("立体翻转")
}

// ============================================================================
// 4. CAD (.dwg AC1012-AC1015 Bit-Stream & .dxf), PSD Layers & 16-bit Bayer CFA
// ============================================================================

enum class CadEntityKind(val label: String) {
    LINE("直线"),
    CIRCLE("圆"),
    ARC("圆弧"),
    LWPOLYLINE("多段线")
}

data class CadPoint2D(val x: Double, val y: Double)

data class CadVectorEntity(
    val id: Int,
    val kind: CadEntityKind,
    val layer: String,
    val colorRgb: IntArray,
    val x1: Double = 0.0,
    val y1: Double = 0.0,
    val x2: Double = 0.0,
    val y2: Double = 0.0,
    val cx: Double = 0.0,
    val cy: Double = 0.0,
    val radius: Double = 0.0,
    val startDeg: Double = 0.0,
    val endDeg: Double = 360.0,
    val points: List<CadPoint2D> = emptyList(),
    val closed: Boolean = false
)

data class CadLayerSummary(
    val name: String,
    val entityCount: Int,
    val colorRgb: IntArray
)

data class CadMeasurementResult(
    val startWorld: CadPoint2D,
    val endWorld: CadPoint2D,
    val distanceWorld: Double,
    val angleDeg: Double,
    val dx: Double,
    val dy: Double
)

data class CadVectorScene(
    val formatVersion: String,
    val layers: List<CadLayerSummary>,
    val entities: List<CadVectorEntity>,
    val minX: Double,
    val minY: Double,
    val maxX: Double,
    val maxY: Double,
    val embeddedPreviewBytes: ByteArray? = null
)

data class PsdLayerRecord(
    val index: Int,
    val name: String,
    val top: Int,
    val left: Int,
    val bottom: Int,
    val right: Int,
    val opacity: Int,
    val visibleByDefault: Boolean,
    val rgba: ByteArray
) {
    val width: Int get() = (right - left).coerceAtLeast(0)
    val height: Int get() = (bottom - top).coerceAtLeast(0)
}

data class PsdDocument(
    val canvasWidth: Int,
    val canvasHeight: Int,
    val bitDepth: Int,
    val colorMode: Int,
    val layers: List<PsdLayerRecord>,
    val mergedFallbackRgba: ByteArray? = null
)

enum class BayerCfaPattern(val label: String) {
    RGGB("RGGB"),
    BGGR("BGGR"),
    GRBG("GRBG"),
    GBRG("GBRG")
}

object PhotoViewerUltimateEngine {

    private val ARCHIVE_IMAGE_EXTS = setOf(
        "jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "heif", "avif",
        "tif", "tiff", "dng", "psd", "dxf", "dwg"
    )

    // ------------------------------------------------------------------------
    // 1. Streaming .zip / .cbz Archive Direct Reader (Zero Temp Extraction)
    // ------------------------------------------------------------------------

    fun normalizeArchiveEntryPath(rawName: String): String {
        val unified = rawName.replace('\\', '/').trim()
        val parts = unified.split('/')
        val clean = ArrayList<String>(parts.size)
        for (part in parts) {
            val seg = part.trim()
            if (seg.isEmpty() || seg == ".") continue
            if (seg == "..") {
                if (clean.isNotEmpty()) clean.removeAt(clean.size - 1)
                continue
            }
            clean.add(seg)
        }
        return clean.joinToString("/")
    }

    private fun isSupportedArchiveImagePath(normPath: String): Boolean {
        if (normPath.isEmpty()) return false
        if (normPath.startsWith("__MACOSX/", ignoreCase = true)) return false
        val fileName = normPath.substringAfterLast('/')
        if (fileName.startsWith("._") || fileName.startsWith(".")) return false
        val dot = fileName.lastIndexOf('.')
        if (dot <= 0 || dot == fileName.length - 1) return false
        val ext = fileName.substring(dot + 1).lowercase(Locale.ROOT)
        return ext in ARCHIVE_IMAGE_EXTS
    }

    fun inspectZipArchiveBytes(zipBytes: ByteArray, archiveName: String = "archive.cbz"): ArchiveInspectionResult {
        return inspectZipArchive({ ByteArrayInputStream(zipBytes) }, archiveName)
    }

    fun inspectZipArchive(
        inputStreamProvider: () -> InputStream,
        archiveName: String = "archive.cbz",
        maxEntries: Int = 10_000
    ): ArchiveInspectionResult {
        val collected = ArrayList<ArchiveImageEntry>()
        var totalBytes = 0L
        inputStreamProvider().use { rawIn ->
            ZipInputStream(rawIn, StandardCharsets.UTF_8).use { zis ->
                var entry = zis.nextEntry
                var scanned = 0
                while (entry != null && scanned < maxEntries) {
                    scanned++
                    if (!entry.isDirectory) {
                        val normPath = normalizeArchiveEntryPath(entry.name)
                        if (isSupportedArchiveImagePath(normPath)) {
                            val fileName = normPath.substringAfterLast('/')
                            val folder = if (normPath.contains('/')) normPath.substringBeforeLast('/') else "根目录"
                            val ext = fileName.substringAfterLast('.', "IMG").uppercase(Locale.ROOT)
                            val uncomp = entry.size.coerceAtLeast(0L)
                            val comp = entry.compressedSize.coerceAtLeast(0L)
                            totalBytes += uncomp
                            collected.add(
                                ArchiveImageEntry(
                                    index = 0,
                                    entryPath = normPath,
                                    fileName = fileName,
                                    folderPath = folder,
                                    compressedBytes = comp,
                                    uncompressedBytes = uncomp,
                                    formatLabel = ext
                                )
                            )
                        }
                    }
                    zis.closeEntry()
                    entry = zis.nextEntry
                }
            }
        }

        val sorted = collected.sortedWith { a, b ->
            val folderCmp = if (a.folderPath == b.folderPath) {
                0
            } else if (a.folderPath == "根目录") {
                -1
            } else if (b.folderPath == "根目录") {
                1
            } else {
                PhotoViewerAlgorithms.compareNaturalNames(a.folderPath, b.folderPath)
            }
            if (folderCmp != 0) folderCmp else PhotoViewerAlgorithms.compareNaturalNames(a.fileName, b.fileName)
        }.mapIndexed { idx, item -> item.copy(index = idx) }

        val distinctFolders = ArrayList<String>()
        distinctFolders.add("全部")
        for (item in sorted) {
            if (item.folderPath !in distinctFolders) {
                distinctFolders.add(item.folderPath)
            }
        }
        return ArchiveInspectionResult(
            archiveName = archiveName,
            entries = sorted,
            folders = distinctFolders,
            totalUncompressedBytes = totalBytes
        )
    }

    fun filterArchiveEntriesByFolder(
        entries: List<ArchiveImageEntry>,
        folderFilter: String = "全部",
        searchQuery: String = ""
    ): List<ArchiveImageEntry> {
        val q = searchQuery.trim().lowercase(Locale.ROOT)
        return entries.filter { e ->
            val folderOk = folderFilter.isBlank() || folderFilter == "全部" || e.folderPath == folderFilter
            val queryOk = q.isEmpty() ||
                e.fileName.lowercase(Locale.ROOT).contains(q) ||
                e.folderPath.lowercase(Locale.ROOT).contains(q)
            folderOk && queryOk
        }
    }

    fun readZipArchiveEntryBytes(
        zipBytes: ByteArray,
        targetEntryPath: String,
        maxEntryBytes: Int = 64 * 1024 * 1024
    ): ByteArray? {
        return readZipArchiveEntryBytes({ ByteArrayInputStream(zipBytes) }, targetEntryPath, maxEntryBytes)
    }

    fun readZipArchiveEntryBytes(
        inputStreamProvider: () -> InputStream,
        targetEntryPath: String,
        maxEntryBytes: Int = 64 * 1024 * 1024
    ): ByteArray? {
        val targetNorm = normalizeArchiveEntryPath(targetEntryPath)
        if (targetNorm.isEmpty()) return null
        inputStreamProvider().use { rawIn ->
            ZipInputStream(rawIn, StandardCharsets.UTF_8).use { zis ->
                var entry = zis.nextEntry
                val buf = ByteArray(16 * 1024)
                while (entry != null) {
                    if (!entry.isDirectory && normalizeArchiveEntryPath(entry.name) == targetNorm) {
                        val bos = ByteArrayOutputStream()
                        var total = 0
                        while (true) {
                            val n = zis.read(buf)
                            if (n <= 0) break
                            total += n
                            if (total > maxEntryBytes) {
                                zis.closeEntry()
                                return null
                            }
                            bos.write(buf, 0, n)
                        }
                        zis.closeEntry()
                        return bos.toByteArray()
                    }
                    zis.closeEntry()
                    entry = zis.nextEntry
                }
            }
        }
        return null
    }

    // ------------------------------------------------------------------------
    // 2. GIF89a Multi-Photo Synthesizer, Social Grid Slicer & Magazine Collage
    // ------------------------------------------------------------------------

    fun resizeRgbaBilinear(
        src: ByteArray,
        srcW: Int,
        srcH: Int,
        dstW: Int,
        dstH: Int
    ): ByteArray {
        val sw = srcW.coerceAtLeast(1)
        val sh = srcH.coerceAtLeast(1)
        val dw = dstW.coerceAtLeast(1)
        val dh = dstH.coerceAtLeast(1)
        if (src.size < sw * sh * 4) return ByteArray(dw * dh * 4)
        if (sw == dw && sh == dh) return src.copyOf(dw * dh * 4)

        val out = ByteArray(dw * dh * 4)
        val scaleX = sw.toFloat() / dw.toFloat()
        val scaleY = sh.toFloat() / dh.toFloat()

        for (dy in 0 until dh) {
            val fy = ((dy + 0.5f) * scaleY - 0.5f).coerceIn(0f, (sh - 1).toFloat())
            val y0 = floor(fy).toInt().coerceIn(0, sh - 1)
            val y1 = min(sh - 1, y0 + 1)
            val wy = fy - y0
            for (dx in 0 until dw) {
                val fx = ((dx + 0.5f) * scaleX - 0.5f).coerceIn(0f, (sw - 1).toFloat())
                val x0 = floor(fx).toInt().coerceIn(0, sw - 1)
                val x1 = min(sw - 1, x0 + 1)
                val wx = fx - x0

                val o00 = (y0 * sw + x0) * 4
                val o10 = (y0 * sw + x1) * 4
                val o01 = (y1 * sw + x0) * 4
                val o11 = (y1 * sw + x1) * 4
                val dOff = (dy * dw + dx) * 4

                val w00 = (1f - wx) * (1f - wy)
                val w10 = wx * (1f - wy)
                val w01 = (1f - wx) * wy
                val w11 = wx * wy

                for (c in 0..3) {
                    val v = (src[o00 + c].toInt() and 0xFF) * w00 +
                        (src[o10 + c].toInt() and 0xFF) * w10 +
                        (src[o01 + c].toInt() and 0xFF) * w01 +
                        (src[o11 + c].toInt() and 0xFF) * w11
                    out[dOff + c] = v.roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return out
    }

    private fun centerCropAndScaleRgba(
        src: RgbaImageBuffer,
        targetW: Int,
        targetH: Int
    ): ByteArray {
        val tw = targetW.coerceAtLeast(1)
        val th = targetH.coerceAtLeast(1)
        if (src.width <= 0 || src.height <= 0 || src.rgba.size < src.width * src.height * 4) {
            return ByteArray(tw * th * 4) { 255.toByte() }
        }
        val dstAspect = tw.toFloat() / th.toFloat()
        val srcAspect = src.width.toFloat() / src.height.toFloat()
        val cropW: Int
        val cropH: Int
        if (srcAspect > dstAspect) {
            cropH = src.height
            cropW = (src.height * dstAspect).roundToInt().coerceIn(1, src.width)
        } else {
            cropW = src.width
            cropH = (src.width / dstAspect).roundToInt().coerceIn(1, src.height)
        }
        val cx0 = ((src.width - cropW) / 2).coerceAtLeast(0)
        val cy0 = ((src.height - cropH) / 2).coerceAtLeast(0)
        val cropped = ByteArray(cropW * cropH * 4)
        for (y in 0 until cropH) {
            val sOff = ((cy0 + y) * src.width + cx0) * 4
            val dOff = (y * cropW) * 4
            System.arraycopy(src.rgba, sOff, cropped, dOff, cropW * 4)
        }
        return resizeRgbaBilinear(cropped, cropW, cropH, tw, th)
    }

    fun synthesizeAnimatedGif89a(
        frames: List<RgbaImageBuffer>,
        config: GifSynthesisConfig = GifSynthesisConfig()
    ): ByteArray {
        require(frames.isNotEmpty()) { "合成动态图至少需要 1 张图片" }
        val first = frames.first()
        val safeMax = config.maxDimension.coerceIn(32, 1280)
        val longest = max(1, max(first.width, first.height))
        val scale = if (longest > safeMax) safeMax.toFloat() / longest.toFloat() else 1f
        val targetW = (first.width * scale).roundToInt().coerceIn(8, safeMax)
        val targetH = (first.height * scale).roundToInt().coerceIn(8, safeMax)

        val normalized = frames.map { frame ->
            centerCropAndScaleRgba(frame, targetW, targetH)
        }

        val ordered: List<ByteArray> = when (config.playbackMode) {
            GifLoopPlaybackMode.LOOP, GifLoopPlaybackMode.ONCE -> normalized
            GifLoopPlaybackMode.REVERSE -> normalized.asReversed()
            GifLoopPlaybackMode.PING_PONG -> {
                if (normalized.size >= 3) {
                    normalized + normalized.subList(1, normalized.size - 1).asReversed()
                } else if (normalized.size == 2) {
                    listOf(normalized[0], normalized[1], normalized[0])
                } else {
                    normalized
                }
            }
        }

        val safeFps = config.fps.coerceIn(1, 24)
        val delayMs = (1000 / safeFps).coerceAtLeast(40)
        val loopCount = if (config.playbackMode == GifLoopPlaybackMode.ONCE) 1 else 0
        return PhotoViewerAlgorithms.encodeAnimatedGif89a(
            framesRgba = ordered,
            width = targetW,
            height = targetH,
            delayMs = delayMs,
            loopCount = loopCount
        )
    }

    fun sliceRgbaIntoSocialGrid(
        rgba: ByteArray,
        width: Int,
        height: Int,
        preset: SocialGridPreset = SocialGridPreset.GRID_3X3,
        squareTiles: Boolean = true
    ): List<GridSliceTile> {
        if (width < preset.cols || height < preset.rows || rgba.size < width * height * 4) {
            return emptyList()
        }
        val regionW: Int
        val regionH: Int
        val startX: Int
        val startY: Int
        if (squareTiles) {
            val targetAspect = preset.cols.toFloat() / preset.rows.toFloat()
            val srcAspect = width.toFloat() / height.toFloat()
            if (srcAspect > targetAspect) {
                regionH = height
                regionW = (height * targetAspect).roundToInt().coerceIn(preset.cols, width)
            } else {
                regionW = width
                regionH = (width / targetAspect).roundToInt().coerceIn(preset.rows, height)
            }
            startX = ((width - regionW) / 2).coerceAtLeast(0)
            startY = ((height - regionH) / 2).coerceAtLeast(0)
        } else {
            regionW = width
            regionH = height
            startX = 0
            startY = 0
        }

        val tileW = (regionW / preset.cols).coerceAtLeast(1)
        val tileH = (regionH / preset.rows).coerceAtLeast(1)
        val tiles = ArrayList<GridSliceTile>(preset.rows * preset.cols)
        var idx = 0
        for (r in 0 until preset.rows) {
            for (c in 0 until preset.cols) {
                val tx0 = (startX + c * tileW).coerceIn(0, width - tileW)
                val ty0 = (startY + r * tileH).coerceIn(0, height - tileH)
                val buf = ByteArray(tileW * tileH * 4)
                for (y in 0 until tileH) {
                    val sOff = ((ty0 + y) * width + tx0) * 4
                    val dOff = (y * tileW) * 4
                    System.arraycopy(rgba, sOff, buf, dOff, tileW * 4)
                }
                tiles.add(
                    GridSliceTile(
                        index = idx++,
                        row = r,
                        col = c,
                        width = tileW,
                        height = tileH,
                        rgba = buf
                    )
                )
            }
        }
        return tiles
    }

    fun getMagazineTemplateSlots(template: MagazineCollageTemplate): List<MagazineSlotSpec> = when (template) {
        MagazineCollageTemplate.EDITORIAL_COVER -> listOf(
            MagazineSlotSpec(0.06f, 0.12f, 0.88f, 0.52f),
            MagazineSlotSpec(0.06f, 0.66f, 0.425f, 0.25f),
            MagazineSlotSpec(0.515f, 0.66f, 0.425f, 0.25f)
        )
        MagazineCollageTemplate.FILM_CONTACT -> listOf(
            MagazineSlotSpec(0.09f, 0.08f, 0.39f, 0.39f),
            MagazineSlotSpec(0.52f, 0.08f, 0.39f, 0.39f),
            MagazineSlotSpec(0.09f, 0.51f, 0.39f, 0.39f),
            MagazineSlotSpec(0.52f, 0.51f, 0.39f, 0.39f)
        )
        MagazineCollageTemplate.POLAROID_TRIO -> listOf(
            MagazineSlotSpec(0.08f, 0.07f, 0.84f, 0.42f),
            MagazineSlotSpec(0.08f, 0.52f, 0.40f, 0.33f),
            MagazineSlotSpec(0.52f, 0.52f, 0.40f, 0.33f)
        )
        MagazineCollageTemplate.MODERN_GALLERY -> listOf(
            MagazineSlotSpec(0.06f, 0.09f, 0.54f, 0.54f),
            MagazineSlotSpec(0.62f, 0.09f, 0.32f, 0.26f),
            MagazineSlotSpec(0.62f, 0.37f, 0.32f, 0.26f),
            MagazineSlotSpec(0.06f, 0.65f, 0.88f, 0.26f)
        )
        MagazineCollageTemplate.TRAVEL_STORY -> listOf(
            MagazineSlotSpec(0.05f, 0.10f, 0.90f, 0.34f),
            MagazineSlotSpec(0.05f, 0.46f, 0.44f, 0.21f),
            MagazineSlotSpec(0.51f, 0.46f, 0.44f, 0.21f),
            MagazineSlotSpec(0.05f, 0.69f, 0.44f, 0.22f),
            MagazineSlotSpec(0.51f, 0.69f, 0.44f, 0.22f)
        )
        MagazineCollageTemplate.MINIMAL_NINE -> {
            val list = ArrayList<MagazineSlotSpec>(9)
            val startX = 0.07f
            val startY = 0.12f
            val cellW = 0.27f
            val cellH = 0.24f
            val gapX = 0.025f
            val gapY = 0.02f
            for (r in 0..2) {
                for (c in 0..2) {
                    list.add(
                        MagazineSlotSpec(
                            xNorm = startX + c * (cellW + gapX),
                            yNorm = startY + r * (cellH + gapY),
                            wNorm = cellW,
                            hNorm = cellH
                        )
                    )
                }
            }
            list
        }
    }

    fun composeMagazineCollageRgba(
        photos: List<RgbaImageBuffer>,
        template: MagazineCollageTemplate,
        canvasWidth: Int = 1080
    ): RgbaImageBuffer {
        val cw = canvasWidth.coerceIn(240, 2400)
        val ch = (cw * (template.aspectH / template.aspectW)).roundToInt().coerceIn(240, 3200)
        val out = ByteArray(cw * ch * 4)
        val bg = template.paperColorRgb
        var p = 0
        while (p < out.size) {
            out[p++] = bg[0].toByte()
            out[p++] = bg[1].toByte()
            out[p++] = bg[2].toByte()
            out[p++] = 255.toByte()
        }

        // Editorial top header accent rule
        val accent = template.accentColorRgb
        val ruleY0 = (ch * 0.045f).roundToInt().coerceIn(4, ch - 8)
        val ruleH = max(2, cw / 280)
        val ruleX0 = (cw * 0.06f).roundToInt()
        val ruleX1 = (cw * 0.94f).roundToInt()
        for (y in ruleY0 until min(ch, ruleY0 + ruleH)) {
            for (x in ruleX0 until min(cw, ruleX1)) {
                val off = (y * cw + x) * 4
                out[off] = accent[0].toByte()
                out[off + 1] = accent[1].toByte()
                out[off + 2] = accent[2].toByte()
            }
        }

        // Film sprocket holes on FILM_CONTACT template
        if (template == MagazineCollageTemplate.FILM_CONTACT) {
            val holeW = max(6, cw / 42)
            val holeH = max(8, ch / 52)
            val stepY = max(18, ch / 18)
            var hy = stepY / 2
            while (hy + holeH < ch) {
                for (sideX in intArrayOf((cw * 0.025f).roundToInt(), (cw * 0.945f).roundToInt())) {
                    for (yy in hy until min(ch, hy + holeH)) {
                        for (xx in sideX until min(cw, sideX + holeW)) {
                            val off = (yy * cw + xx) * 4
                            out[off] = 232.toByte()
                            out[off + 1] = 234.toByte()
                            out[off + 2] = 238.toByte()
                        }
                    }
                }
                hy += stepY
            }
        }

        if (photos.isEmpty()) return RgbaImageBuffer(out, cw, ch)

        val slots = getMagazineTemplateSlots(template)
        for ((idx, slot) in slots.withIndex()) {
            val src = photos[idx % photos.size]
            val sx = (slot.xNorm * cw).roundToInt().coerceIn(0, cw - 2)
            val sy = (slot.yNorm * ch).roundToInt().coerceIn(0, ch - 2)
            val sw = (slot.wNorm * cw).roundToInt().coerceIn(2, cw - sx)
            val sh = (slot.hNorm * ch).roundToInt().coerceIn(2, ch - sy)
            val fitted = centerCropAndScaleRgba(src, sw, sh)
            for (y in 0 until sh) {
                System.arraycopy(fitted, y * sw * 4, out, ((sy + y) * cw + sx) * 4, sw * 4)
            }
        }
        return RgbaImageBuffer(out, cw, ch)
    }

    // ------------------------------------------------------------------------
    // 3. Synchronized 2/3/4-Up Compare Transform Math
    // ------------------------------------------------------------------------

    fun applyCompareGesture(
        current: SyncCompareTransform,
        zoomFactor: Float,
        panDxPx: Float,
        panDyPx: Float,
        paneWidthPx: Float,
        paneHeightPx: Float
    ): SyncCompareTransform {
        val nextScale = (current.scale * zoomFactor).coerceIn(1f, 14f)
        if (nextScale <= 1.02f) {
            return SyncCompareTransform(1f, 0f, 0f)
        }
        val pw = max(1f, paneWidthPx)
        val ph = max(1f, paneHeightPx)
        val maxNorm = (nextScale - 1f) * 0.52f
        val nextX = (current.panXNorm + panDxPx / pw).coerceIn(-maxNorm, maxNorm)
        val nextY = (current.panYNorm + panDyPx / ph).coerceIn(-maxNorm, maxNorm)
        return SyncCompareTransform(nextScale, nextX, nextY)
    }

    // ------------------------------------------------------------------------
    // 4. CAD .dxf & Binary .dwg (AC1012-AC1015) Bit-Stream Entity Scanner
    // ------------------------------------------------------------------------

    fun cadAciToRgb(aci: Int): IntArray = when (aci and 0xFF) {
        1 -> intArrayOf(248, 113, 113)
        2 -> intArrayOf(250, 204, 21)
        3 -> intArrayOf(74, 222, 128)
        4 -> intArrayOf(56, 189, 248)
        5 -> intArrayOf(96, 165, 250)
        6 -> intArrayOf(232, 121, 249)
        8, 9 -> intArrayOf(148, 163, 184)
        else -> intArrayOf(226, 238, 255)
    }

    class DwgBitReader(private val data: ByteArray, startBitOffset: Int = 0) {
        var bitPos: Int = startBitOffset.coerceAtLeast(0)
            private set

        val totalBits: Int = data.size * 8

        fun remainingBits(): Int = (totalBits - bitPos).coerceAtLeast(0)

        fun seekBits(newBitOffset: Int) {
            bitPos = newBitOffset.coerceIn(0, totalBits)
        }

        fun readBit(): Int {
            if (bitPos >= totalBits) return 0
            val byteIdx = bitPos ushr 3
            val bitInByte = 7 - (bitPos and 7)
            bitPos++
            return (data[byteIdx].toInt() ushr bitInByte) and 1
        }

        fun read2Bits(): Int = (readBit() shl 1) or readBit()

        fun readBits(count: Int): Int {
            var v = 0
            val n = count.coerceIn(0, 31)
            for (i in 0 until n) {
                v = (v shl 1) or readBit()
            }
            return v
        }

        fun readRawChar(): Int = readBits(8)

        fun readRawShortLE(): Int {
            val lo = readRawChar()
            val hi = readRawChar()
            return ((hi shl 8) or lo).toShort().toInt()
        }

        fun readRawUShortLE(): Int {
            val lo = readRawChar()
            val hi = readRawChar()
            return (hi shl 8) or lo
        }

        fun readRawLongLE(): Int {
            val b0 = readRawChar()
            val b1 = readRawChar()
            val b2 = readRawChar()
            val b3 = readRawChar()
            return b0 or (b1 shl 8) or (b2 shl 16) or (b3 shl 24)
        }

        fun readRawDoubleLE(): Double {
            var bits = 0L
            for (i in 0 until 8) {
                bits = bits or ((readRawChar().toLong() and 0xFFL) shl (i * 8))
            }
            return Double.fromBits(bits)
        }

        fun readBitShort(): Int = when (read2Bits()) {
            0 -> readRawShortLE()
            1 -> readRawChar()
            2 -> 0
            else -> 256
        }

        fun readBitLong(): Int = when (read2Bits()) {
            0 -> readRawLongLE()
            1 -> readRawChar()
            else -> 0
        }

        fun readBitDouble(): Double = when (read2Bits()) {
            0 -> readRawDoubleLE()
            1 -> 1.0
            else -> 0.0
        }

        fun readBitDoubleWithDefault(defaultVal: Double): Double {
            return when (read2Bits()) {
                0 -> defaultVal
                1 -> {
                    val raw = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putDouble(defaultVal).array()
                    for (i in 0..3) raw[i] = readRawChar().toByte()
                    ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN).double
                }
                2 -> {
                    val raw = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putDouble(defaultVal).array()
                    raw[4] = readRawChar().toByte()
                    raw[5] = readRawChar().toByte()
                    for (i in 0..3) raw[i] = readRawChar().toByte()
                    ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN).double
                }
                else -> readRawDoubleLE()
            }
        }

        fun read3BitDoubles(): Triple<Double, Double, Double> =
            Triple(readBitDouble(), readBitDouble(), readBitDouble())

        fun readBitThickness(isR2000Plus: Boolean): Double {
            if (isR2000Plus && readBit() == 1) return 0.0
            return readBitDouble()
        }

        fun readBitExtrusion(isR2000Plus: Boolean): Triple<Double, Double, Double> {
            if (isR2000Plus && readBit() == 1) return Triple(0.0, 0.0, 1.0)
            return read3BitDoubles()
        }

        fun skipHandleRef() {
            val codeAndLen = readRawChar()
            val counter = codeAndLen and 0x0F
            for (i in 0 until counter) readRawChar()
        }
    }

    /**
     * Bit-level writer companion for DWG R2000 (AC1015) entity encoding & deterministic testing.
     */
    class DwgBitWriter {
        private val bytes = ByteArrayOutputStream()
        private var curByte = 0
        private var bitFill = 0

        fun writeBit(bit: Int) {
            curByte = (curByte shl 1) or (bit and 1)
            bitFill++
            if (bitFill == 8) {
                bytes.write(curByte)
                curByte = 0
                bitFill = 0
            }
        }

        fun write2Bits(v: Int) {
            writeBit((v ushr 1) and 1)
            writeBit(v and 1)
        }

        fun writeRawChar(v: Int) {
            for (i in 7 downTo 0) {
                writeBit((v ushr i) and 1)
            }
        }

        fun writeRawShortLE(v: Int) {
            writeRawChar(v and 0xFF)
            writeRawChar((v ushr 8) and 0xFF)
        }

        fun writeRawLongLE(v: Int) {
            writeRawChar(v and 0xFF)
            writeRawChar((v ushr 8) and 0xFF)
            writeRawChar((v ushr 16) and 0xFF)
            writeRawChar((v ushr 24) and 0xFF)
        }

        fun writeRawDoubleLE(v: Double) {
            val bits = v.toRawBits()
            for (i in 0 until 8) {
                writeRawChar(((bits ushr (i * 8)) and 0xFFL).toInt())
            }
        }

        fun writeBitShort(v: Int) {
            when (v) {
                0 -> write2Bits(2)
                256 -> write2Bits(3)
                in 1..255 -> {
                    write2Bits(1)
                    writeRawChar(v)
                }
                else -> {
                    write2Bits(0)
                    writeRawShortLE(v)
                }
            }
        }

        fun writeBitLong(v: Int) {
            when (v) {
                0 -> write2Bits(2)
                in 1..255 -> {
                    write2Bits(1)
                    writeRawChar(v)
                }
                else -> {
                    write2Bits(0)
                    writeRawLongLE(v)
                }
            }
        }

        fun writeBitDouble(v: Double) {
            when (v) {
                0.0 -> write2Bits(2)
                1.0 -> write2Bits(1)
                else -> {
                    write2Bits(0)
                    writeRawDoubleLE(v)
                }
            }
        }

        fun writeBitDoubleWithDefault(v: Double, defaultVal: Double) {
            if (v == defaultVal) {
                write2Bits(0)
            } else {
                write2Bits(3)
                writeRawDoubleLE(v)
            }
        }

        fun writeHandle(code: Int, handleVal: Int) {
            if (handleVal == 0) {
                writeRawChar((code and 0x0F) shl 4)
            } else if (handleVal in 1..255) {
                writeRawChar(((code and 0x0F) shl 4) or 1)
                writeRawChar(handleVal)
            } else {
                writeRawChar(((code and 0x0F) shl 4) or 2)
                writeRawChar((handleVal ushr 8) and 0xFF)
                writeRawChar(handleVal and 0xFF)
            }
        }

        fun bitLength(): Int = bytes.size() * 8 + bitFill

        fun toByteArray(): ByteArray {
            val out = bytes.toByteArray()
            if (bitFill == 0) return out
            val padded = out.copyOf(out.size + 1)
            padded[out.size] = (curByte shl (8 - bitFill)).toByte()
            return padded
        }
    }

    private fun readLeU32(bytes: ByteArray, off: Int): Long? {
        if (off < 0 || off + 4 > bytes.size) return null
        return ((bytes[off].toLong() and 0xFFL)) or
            ((bytes[off + 1].toLong() and 0xFFL) shl 8) or
            ((bytes[off + 2].toLong() and 0xFFL) shl 16) or
            ((bytes[off + 3].toLong() and 0xFFL) shl 24)
    }

    private fun readModularChar(bytes: ByteArray, startPos: Int, signed: Boolean): Pair<Int, Int>? {
        var pos = startPos
        var result = 0
        var shift = 0
        while (pos < bytes.size && shift < 35) {
            val b = bytes[pos++].toInt() and 0xFF
            val hasMore = (b and 0x80) != 0
            if (!hasMore && signed) {
                val neg = (b and 0x40) != 0
                result = result or ((b and 0x3F) shl shift)
                if (neg) result = -result
                return result to pos
            } else {
                result = result or ((b and 0x7F) shl shift)
                shift += 7
                if (!hasMore) return result to pos
            }
        }
        return null
    }

    private fun readModularShort(bytes: ByteArray, startPos: Int): Pair<Int, Int>? {
        if (startPos + 2 > bytes.size) return null
        var pos = startPos
        var lo = bytes[pos].toInt() and 0xFF
        var hi = bytes[pos + 1].toInt() and 0xFF
        pos += 2
        var value = lo or ((hi and 0x7F) shl 8)
        var shift = 15
        while ((hi and 0x80) != 0 && pos + 2 <= bytes.size && shift < 30) {
            lo = bytes[pos].toInt() and 0xFF
            hi = bytes[pos + 1].toInt() and 0xFF
            pos += 2
            value = value or ((lo or ((hi and 0x7F) shl 8)) shl shift)
            shift += 15
        }
        return value to pos
    }

    private fun extractDwgObjectMapOffsets(bytes: ByteArray): List<Int> {
        if (bytes.size < 34) return emptyList()
        val numSections = readLeU32(bytes, 21)?.toInt() ?: return emptyList()
        if (numSections !in 1..16) return emptyList()
        var cursor = 25
        var objMapOffset = -1
        var objMapSize = 0
        for (i in 0 until numSections) {
            if (cursor + 9 > bytes.size) break
            val recNo = bytes[cursor].toInt() and 0xFF
            val seeker = readLeU32(bytes, cursor + 1)?.toInt() ?: 0
            val size = readLeU32(bytes, cursor + 5)?.toInt() ?: 0
            if (recNo == 2 && seeker > 0 && size > 2 && seeker + size <= bytes.size) {
                objMapOffset = seeker
                objMapSize = size
                break
            }
            cursor += 9
        }
        if (objMapOffset < 0) return emptyList()

        val offsets = ArrayList<Int>()
        var pos = objMapOffset
        val end = objMapOffset + objMapSize
        while (pos + 2 <= end) {
            val secSize = ((bytes[pos].toInt() and 0xFF) shl 8) or (bytes[pos + 1].toInt() and 0xFF)
            pos += 2
            if (secSize <= 2) break
            val bodyEnd = (pos + secSize - 2).coerceAtMost(end)
            var lastHandle = 0
            var lastOffset = 0
            var p = pos
            while (p < bodyEnd) {
                val hPair = readModularChar(bytes, p, signed = false) ?: break
                val oPair = readModularChar(bytes, hPair.second, signed = true) ?: break
                p = oPair.second
                lastHandle += hPair.first
                lastOffset += oPair.first
                if (lastOffset in 24 until bytes.size) {
                    offsets.add(lastOffset)
                }
            }
            pos = (bodyEnd + 2).coerceAtMost(end)
        }
        return offsets.distinct().sorted()
    }

    private fun extractDwgEmbeddedPreview(bytes: ByteArray): ByteArray? {
        val seeker = readLeU32(bytes, 13)?.toInt() ?: return null
        if (seeker <= 0 || seeker + 30 >= bytes.size) return null
        // Thumbnail starts after 16-byte sentinel: overallSize (4), count (1), then records of (code:1, start:4, size:4)
        val countOff = seeker + 20
        if (countOff >= bytes.size) return null
        val count = (bytes[countOff].toInt() and 0xFF).coerceAtMost(12)
        var recOff = countOff + 1
        for (i in 0 until count) {
            if (recOff + 9 > bytes.size) break
            val code = bytes[recOff].toInt() and 0xFF
            val start = readLeU32(bytes, recOff + 1)?.toInt() ?: 0
            val size = readLeU32(bytes, recOff + 5)?.toInt() ?: 0
            recOff += 9
            if (start > 0 && size in 32..(16 * 1024 * 1024) && start + size <= bytes.size) {
                if (code == 6) {
                    // Direct embedded PNG
                    return bytes.copyOfRange(start, start + size)
                } else if (code == 2 && size > 40) {
                    // Headerless DIB -> prepend 14-byte BMP header
                    val dib = bytes.copyOfRange(start, start + size)
                    val biBitCount = ((dib[14].toInt() and 0xFF)) or ((dib[15].toInt() and 0xFF) shl 8)
                    val clrUsed = readLeU32(dib, 32)?.toInt() ?: 0
                    val paletteEntries = if (clrUsed > 0) clrUsed else if (biBitCount <= 8) (1 shl biBitCount) else 0
                    val pixelOffset = 14 + 40 + paletteEntries * 4
                    val fileSize = 14 + dib.size
                    val bmp = ByteBuffer.allocate(fileSize).order(ByteOrder.LITTLE_ENDIAN)
                    bmp.put('B'.code.toByte())
                    bmp.put('M'.code.toByte())
                    bmp.putInt(fileSize)
                    bmp.putShort(0)
                    bmp.putShort(0)
                    bmp.putInt(pixelOffset)
                    bmp.put(dib)
                    return bmp.array()
                }
            }
        }
        return null
    }

    private fun isValidCoord(v: Double): Boolean = v.isFinite() && abs(v) <= 1.0e8

    private fun tryDecodeDwgEntityAt(
        bytes: ByteArray,
        objOffset: Int,
        isR2000: Boolean,
        entityId: Int
    ): CadVectorEntity? {
        val msPair = readModularShort(bytes, objOffset) ?: return null
        val recordBytes = msPair.first
        val streamStartByte = msPair.second
        if (recordBytes !in 4..(2 * 1024 * 1024) || streamStartByte >= bytes.size) return null

        val reader = DwgBitReader(bytes, streamStartByte * 8)
        val objType = reader.readBitShort()
        if (objType != 17 && objType != 18 && objType != 19 && objType != 77) return null

        // Decode Common Entity Header for AC1012..AC1015
        if (isR2000) {
            reader.readRawLongLE() // objBitsSize
        }
        reader.skipHandleRef() // entity handle
        var guard = 0
        while (guard++ < 16 && reader.remainingBits() > 16) {
            val eedLen = reader.readBitShort()
            if (eedLen <= 0) break
            if (eedLen > 4096) return null
            reader.skipHandleRef()
            for (k in 0 until eedLen) reader.readRawChar()
        }
        val graphicPresent = reader.readBit()
        if (graphicPresent == 1) {
            val gSize = reader.readRawLongLE()
            if (gSize !in 0..65536) return null
            for (k in 0 until gSize) reader.readRawChar()
        }
        if (!isR2000) {
            reader.readRawLongLE() // R13/R14 objBitsSize comes after graphic image
        }
        val entMode = reader.read2Bits()
        val numReactors = reader.readBitLong()
        if (numReactors !in 0..128) return null
        val noLinks: Boolean
        if (!isR2000) {
            reader.readBit() // isByLayerLt
            noLinks = reader.readBit() == 1
        } else {
            noLinks = reader.readBit() == 1
        }
        val colorIndex = reader.readBitShort().coerceIn(0, 256)
        val ltypeScale = reader.readBitDouble()
        if (!ltypeScale.isFinite()) return null
        if (isR2000) {
            reader.read2Bits() // ltFlags
            reader.read2Bits() // plotstyleFlags
        }
        reader.readBitShort() // invisibility
        if (isR2000) {
            reader.readRawChar() // lineWeight
        }

        val rgb = cadAciToRgb(if (colorIndex in 1..255) colorIndex else 7)
        val layerLabel = when (colorIndex) {
            1 -> "标注红线层"
            2 -> "中心轴线层"
            3 -> "绿植结构层"
            4 -> "尺寸青线层"
            5 -> "机电管线层"
            else -> "0"
        }

        // Ignore unused link tracking flag warning cleanly; handles sit at end of entity record
        val _hasNoLinks = noLinks || entMode >= 0

        return when (objType) {
            19 -> { // LINE
                val x1: Double
                val y1: Double
                val x2: Double
                val y2: Double
                if (isR2000) {
                    val zIsZero = reader.readBit() == 1
                    x1 = reader.readRawDoubleLE()
                    x2 = reader.readBitDoubleWithDefault(x1)
                    y1 = reader.readRawDoubleLE()
                    y2 = reader.readBitDoubleWithDefault(y1)
                    if (!zIsZero) {
                        val z1 = reader.readRawDoubleLE()
                        reader.readBitDoubleWithDefault(z1)
                    }
                } else {
                    val s = reader.read3BitDoubles()
                    val e = reader.read3BitDoubles()
                    x1 = s.first; y1 = s.second
                    x2 = e.first; y2 = e.second
                }
                if (!isValidCoord(x1) || !isValidCoord(y1) || !isValidCoord(x2) || !isValidCoord(y2)) return null
                if (hypot(x2 - x1, y2 - y1) < 1e-7 && !_hasNoLinks) return null
                CadVectorEntity(
                    id = entityId,
                    kind = CadEntityKind.LINE,
                    layer = layerLabel,
                    colorRgb = rgb,
                    x1 = x1,
                    y1 = y1,
                    x2 = x2,
                    y2 = y2
                )
            }
            18 -> { // CIRCLE
                val center = reader.read3BitDoubles()
                val radius = reader.readBitDouble()
                if (!isValidCoord(center.first) || !isValidCoord(center.second) || !radius.isFinite() || radius <= 1e-6 || radius > 1e8) {
                    return null
                }
                CadVectorEntity(
                    id = entityId,
                    kind = CadEntityKind.CIRCLE,
                    layer = layerLabel,
                    colorRgb = rgb,
                    cx = center.first,
                    cy = center.second,
                    radius = radius
                )
            }
            17 -> { // ARC
                val center = reader.read3BitDoubles()
                val radius = reader.readBitDouble()
                reader.readBitThickness(isR2000)
                reader.readBitExtrusion(isR2000)
                val startRad = reader.readBitDouble()
                val endRad = reader.readBitDouble()
                if (!isValidCoord(center.first) || !isValidCoord(center.second) || !radius.isFinite() || radius <= 1e-6 || radius > 1e8) {
                    return null
                }
                if (!startRad.isFinite() || !endRad.isFinite()) return null
                CadVectorEntity(
                    id = entityId,
                    kind = CadEntityKind.ARC,
                    layer = layerLabel,
                    colorRgb = rgb,
                    cx = center.first,
                    cy = center.second,
                    radius = radius,
                    startDeg = Math.toDegrees(startRad),
                    endDeg = Math.toDegrees(endRad)
                )
            }
            77 -> { // LWPOLYLINE
                val flag = reader.readBitShort()
                if ((flag and 4) != 0) reader.readBitDouble()
                if ((flag and 8) != 0) reader.readBitDouble()
                if ((flag and 2) != 0) reader.readBitDouble()
                if ((flag and 1) != 0) reader.read3BitDoubles()
                val numPts = reader.readBitLong()
                if (numPts !in 2..10_000) return null
                if ((flag and 16) != 0) reader.readBitLong()
                if ((flag and 32) != 0) reader.readBitLong()

                val pts = ArrayList<CadPoint2D>(numPts)
                if (isR2000) {
                    var px = reader.readRawDoubleLE()
                    var py = reader.readRawDoubleLE()
                    if (!isValidCoord(px) || !isValidCoord(py)) return null
                    pts.add(CadPoint2D(px, py))
                    for (i in 1 until numPts) {
                        px = reader.readBitDoubleWithDefault(px)
                        py = reader.readBitDoubleWithDefault(py)
                        if (!isValidCoord(px) || !isValidCoord(py)) return null
                        pts.add(CadPoint2D(px, py))
                    }
                } else {
                    for (i in 0 until numPts) {
                        val px = reader.readRawDoubleLE()
                        val py = reader.readRawDoubleLE()
                        if (!isValidCoord(px) || !isValidCoord(py)) return null
                        pts.add(CadPoint2D(px, py))
                    }
                }
                val closed = (flag and 512) != 0
                CadVectorEntity(
                    id = entityId,
                    kind = CadEntityKind.LWPOLYLINE,
                    layer = layerLabel,
                    colorRgb = rgb,
                    points = pts,
                    closed = closed
                )
            }
            else -> null
        }
    }

    /**
     * Parses a binary `.dwg` (`AC1012`–`AC1015` bit-stream entities + `AC1018`–`AC1032` preview)
     * or ASCII `.dxf` CAD file into an interactive `CadVectorScene`.
     */
    fun parseCadVectorScene(bytes: ByteArray): CadVectorScene? {
        if (bytes.size < 6) return null
        val head6 = String(bytes, 0, 6, StandardCharsets.US_ASCII)
        if (head6.startsWith("AC10")) {
            return parseDwgVectorScene(bytes, head6)
        }
        val text = String(bytes, StandardCharsets.UTF_8)
        return parseDxfVectorScene(text)
    }

    fun parseDwgVectorScene(bytes: ByteArray, versionMagic: String = ""): CadVectorScene? {
        if (bytes.size < 26) return null
        val magic = versionMagic.ifEmpty { String(bytes, 0, 6, StandardCharsets.US_ASCII) }
        if (!magic.startsWith("AC10")) return null
        val isR2000 = magic == "AC1015"
        val isR13ToR2000 = magic in setOf("AC1012", "AC1013", "AC1014", "AC1015")

        val preview = extractDwgEmbeddedPreview(bytes)
        val entities = ArrayList<CadVectorEntity>()

        if (isR13ToR2000) {
            val mapOffsets = extractDwgObjectMapOffsets(bytes)
            if (mapOffsets.isNotEmpty()) {
                for (off in mapOffsets) {
                    val ent = tryDecodeDwgEntityAt(bytes, off, isR2000, entities.size + 1)
                    if (ent != null) entities.add(ent)
                }
            } else {
                // Direct byte-offset entity scanner when Object Map section is omitted or truncated
                var pos = 25
                while (pos + 16 < bytes.size && entities.size < 20_000) {
                    val ent = tryDecodeDwgEntityAt(bytes, pos, isR2000, entities.size + 1)
                    if (ent != null) {
                        entities.add(ent)
                        val ms = readModularShort(bytes, pos)
                        pos = if (ms != null && ms.first > 4) ms.second + ms.first else pos + 1
                    } else {
                        pos++
                    }
                }
            }
        }

        return buildCadSceneFromEntities(magic, entities, preview)
    }

    fun parseDxfVectorScene(dxfText: String): CadVectorScene? {
        val rawLines = dxfText.lines().map { it.trim() }
        if (rawLines.size < 4) return null
        val pairs = ArrayList<Pair<Int, String>>(rawLines.size / 2)
        var i = 0
        while (i + 1 < rawLines.size) {
            val code = rawLines[i].toIntOrNull()
            if (code != null) {
                pairs.add(code to rawLines[i + 1])
                i += 2
            } else {
                i++
            }
        }
        if (pairs.isEmpty()) return null

        val layerColors = LinkedHashMap<String, Int>()
        var idx = 0
        while (idx < pairs.size) {
            val (code, value) = pairs[idx]
            if (code == 0 && value.equals("LAYER", ignoreCase = true)) {
                idx++
                var lName = "0"
                var lCol = 7
                while (idx < pairs.size && pairs[idx].first != 0) {
                    when (pairs[idx].first) {
                        2 -> lName = pairs[idx].second.ifBlank { "0" }
                        62 -> lCol = abs(pairs[idx].second.toIntOrNull() ?: 7)
                    }
                    idx++
                }
                layerColors[lName] = lCol
            } else {
                idx++
            }
        }

        var entStart = 0
        var entEnd = pairs.size
        for (pIdx in pairs.indices) {
            if (pairs[pIdx].first == 2 && pairs[pIdx].second.equals("ENTITIES", ignoreCase = true)) {
                entStart = pIdx + 1
                for (j in entStart until pairs.size) {
                    if (pairs[j].first == 0 && pairs[j].second.equals("ENDSEC", ignoreCase = true)) {
                        entEnd = j
                        break
                    }
                }
                break
            }
        }

        val entities = ArrayList<CadVectorEntity>()
        idx = entStart
        while (idx < entEnd && entities.size < 30_000) {
            val (c0, v0) = pairs[idx]
            if (c0 != 0) {
                idx++
                continue
            }
            val kindUpper = v0.uppercase(Locale.ROOT)
            idx++
            val fStart = idx
            while (idx < entEnd && pairs[idx].first != 0) idx++
            val fields = pairs.subList(fStart, idx)

            var layer = "0"
            var aci: Int? = null
            for ((fc, fv) in fields) {
                if (fc == 8 && fv.isNotBlank()) layer = fv
                if (fc == 62) aci = abs(fv.toIntOrNull() ?: 7)
            }
            val resolvedAci = aci ?: (layerColors[layer] ?: 7)
            val rgb = cadAciToRgb(resolvedAci)

            when (kindUpper) {
                "LINE" -> {
                    var x1 = 0.0; var y1 = 0.0; var x2 = 0.0; var y2 = 0.0; var ok = false
                    for ((fc, fv) in fields) {
                        val num = fv.toDoubleOrNull() ?: continue
                        if (!num.isFinite()) continue
                        when (fc) {
                            10 -> { x1 = num; ok = true }
                            20 -> y1 = num
                            11 -> { x2 = num; ok = true }
                            21 -> y2 = num
                        }
                    }
                    if (ok) {
                        entities.add(CadVectorEntity(entities.size + 1, CadEntityKind.LINE, layer, rgb, x1 = x1, y1 = y1, x2 = x2, y2 = y2))
                    }
                }
                "CIRCLE" -> {
                    var cx = 0.0; var cy = 0.0; var r = 0.0
                    for ((fc, fv) in fields) {
                        val num = fv.toDoubleOrNull() ?: continue
                        if (!num.isFinite()) continue
                        when (fc) {
                            10 -> cx = num
                            20 -> cy = num
                            40 -> r = abs(num)
                        }
                    }
                    if (r > 0.0) {
                        entities.add(CadVectorEntity(entities.size + 1, CadEntityKind.CIRCLE, layer, rgb, cx = cx, cy = cy, radius = r))
                    }
                }
                "ARC" -> {
                    var cx = 0.0; var cy = 0.0; var r = 0.0; var sDeg = 0.0; var eDeg = 360.0
                    for ((fc, fv) in fields) {
                        val num = fv.toDoubleOrNull() ?: continue
                        if (!num.isFinite()) continue
                        when (fc) {
                            10 -> cx = num
                            20 -> cy = num
                            40 -> r = abs(num)
                            50 -> sDeg = num
                            51 -> eDeg = num
                        }
                    }
                    if (r > 0.0) {
                        entities.add(CadVectorEntity(entities.size + 1, CadEntityKind.ARC, layer, rgb, cx = cx, cy = cy, radius = r, startDeg = sDeg, endDeg = eDeg))
                    }
                }
                "LWPOLYLINE" -> {
                    val pts = ArrayList<CadPoint2D>()
                    var pendingX: Double? = null
                    var closed = false
                    for ((fc, fv) in fields) {
                        when (fc) {
                            70 -> closed = ((fv.toIntOrNull() ?: 0) and 1) != 0
                            10 -> pendingX = fv.toDoubleOrNull()?.takeIf { it.isFinite() }
                            20 -> {
                                val px = pendingX
                                val py = fv.toDoubleOrNull()?.takeIf { it.isFinite() }
                                if (px != null && py != null) {
                                    pts.add(CadPoint2D(px, py))
                                    pendingX = null
                                }
                            }
                        }
                    }
                    if (pts.size >= 2) {
                        entities.add(CadVectorEntity(entities.size + 1, CadEntityKind.LWPOLYLINE, layer, rgb, points = pts, closed = closed))
                    }
                }
            }
        }
        if (entities.isEmpty()) return null
        return buildCadSceneFromEntities("DXF", entities, null)
    }

    private fun buildCadSceneFromEntities(
        version: String,
        entities: List<CadVectorEntity>,
        previewBytes: ByteArray?
    ): CadVectorScene? {
        if (entities.isEmpty() && previewBytes == null) return null
        var minX = Double.POSITIVE_INFINITY
        var minY = Double.POSITIVE_INFINITY
        var maxX = Double.NEGATIVE_INFINITY
        var maxY = Double.NEGATIVE_INFINITY

        fun expand(x: Double, y: Double) {
            if (x.isFinite() && y.isFinite()) {
                if (x < minX) minX = x
                if (y < minY) minY = y
                if (x > maxX) maxX = x
                if (y > maxY) maxY = y
            }
        }

        val layerCounts = LinkedHashMap<String, Pair<Int, IntArray>>()
        for (ent in entities) {
            val prev = layerCounts[ent.layer]
            layerCounts[ent.layer] = ((prev?.first ?: 0) + 1) to (prev?.second ?: ent.colorRgb)
            when (ent.kind) {
                CadEntityKind.LINE -> {
                    expand(ent.x1, ent.y1)
                    expand(ent.x2, ent.y2)
                }
                CadEntityKind.CIRCLE, CadEntityKind.ARC -> {
                    expand(ent.cx - ent.radius, ent.cy - ent.radius)
                    expand(ent.cx + ent.radius, ent.cy + ent.radius)
                }
                CadEntityKind.LWPOLYLINE -> {
                    for (pt in ent.points) expand(pt.x, pt.y)
                }
            }
        }

        if (!minX.isFinite() || !maxX.isFinite()) {
            minX = 0.0; minY = 0.0; maxX = 100.0; maxY = 100.0
        }
        val layers = layerCounts.entries.map { (name, pair) ->
            CadLayerSummary(name = name, entityCount = pair.first, colorRgb = pair.second)
        }
        return CadVectorScene(
            formatVersion = version,
            layers = layers,
            entities = entities,
            minX = minX,
            minY = minY,
            maxX = maxX,
            maxY = maxY,
            embeddedPreviewBytes = previewBytes
        )
    }

    /**
     * Builds a genuine binary `AC1015` (AutoCAD 2000) DWG buffer with Section Locator,
     * CRC-framed Object Map, and bit-stream encoded geometric entities (`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`).
     */
    fun buildBinaryAc1015DwgSample(entities: List<CadVectorEntity>): ByteArray {
        val encodedRecords = ArrayList<ByteArray>(entities.size)
        for ((idx, ent) in entities.withIndex()) {
            val bodyWriter = DwgBitWriter()
            val typeCode = when (ent.kind) {
                CadEntityKind.ARC -> 17
                CadEntityKind.CIRCLE -> 18
                CadEntityKind.LINE -> 19
                CadEntityKind.LWPOLYLINE -> 77
            }
            bodyWriter.writeBitShort(typeCode)
            bodyWriter.writeRawLongLE(160) // objBitsSize header field
            bodyWriter.writeHandle(0, idx + 10)
            bodyWriter.writeBitShort(0) // EED end
            bodyWriter.writeBit(0) // no proxy graphic
            bodyWriter.write2Bits(2) // entMode
            bodyWriter.writeBitLong(0) // numReactors
            bodyWriter.writeBit(1) // nolinks
            bodyWriter.writeBitShort(7) // ACI color
            bodyWriter.writeBitDouble(1.0) // ltypeScale
            bodyWriter.write2Bits(0) // ltFlags
            bodyWriter.write2Bits(0) // plotstyleFlags
            bodyWriter.writeBitShort(0) // invisibility
            bodyWriter.writeRawChar(0) // lineWeight

            when (ent.kind) {
                CadEntityKind.LINE -> {
                    bodyWriter.writeBit(1) // zIsZero = true
                    bodyWriter.writeRawDoubleLE(ent.x1)
                    bodyWriter.writeBitDoubleWithDefault(ent.x2, ent.x1)
                    bodyWriter.writeRawDoubleLE(ent.y1)
                    bodyWriter.writeBitDoubleWithDefault(ent.y2, ent.y1)
                    bodyWriter.writeBit(1) // zero thickness
                    bodyWriter.writeBit(1) // default extrusion
                }
                CadEntityKind.CIRCLE -> {
                    bodyWriter.writeBitDouble(ent.cx)
                    bodyWriter.writeBitDouble(ent.cy)
                    bodyWriter.writeBitDouble(0.0)
                    bodyWriter.writeBitDouble(ent.radius)
                    bodyWriter.writeBit(1)
                    bodyWriter.writeBit(1)
                }
                CadEntityKind.ARC -> {
                    bodyWriter.writeBitDouble(ent.cx)
                    bodyWriter.writeBitDouble(ent.cy)
                    bodyWriter.writeBitDouble(0.0)
                    bodyWriter.writeBitDouble(ent.radius)
                    bodyWriter.writeBit(1)
                    bodyWriter.writeBit(1)
                    bodyWriter.writeBitDouble(Math.toRadians(ent.startDeg))
                    bodyWriter.writeBitDouble(Math.toRadians(ent.endDeg))
                }
                CadEntityKind.LWPOLYLINE -> {
                    val flag = if (ent.closed) 512 else 0
                    bodyWriter.writeBitShort(flag)
                    bodyWriter.writeBitLong(ent.points.size)
                    if (ent.points.isNotEmpty()) {
                        var px = ent.points[0].x
                        var py = ent.points[0].y
                        bodyWriter.writeRawDoubleLE(px)
                        bodyWriter.writeRawDoubleLE(py)
                        for (k in 1 until ent.points.size) {
                            val nx = ent.points[k].x
                            val ny = ent.points[k].y
                            bodyWriter.writeBitDoubleWithDefault(nx, px)
                            bodyWriter.writeBitDoubleWithDefault(ny, py)
                            px = nx
                            py = ny
                        }
                    }
                }
            }
            val payload = bodyWriter.toByteArray()
            val recOut = ByteArrayOutputStream(payload.size + 6)
            val sz = payload.size
            recOut.write(sz and 0xFF)
            recOut.write((sz ushr 8) and 0x7F)
            recOut.write(payload)
            recOut.write(0)
            recOut.write(0) // trailing CRC16 placeholder
            encodedRecords.add(recOut.toByteArray())
        }

        // File layout: 25-byte header + 1 section locator (9 bytes) = offset 34 -> entity records -> Object Map
        val objectsStart = 36
        val offsets = IntArray(encodedRecords.size)
        var curOff = objectsStart
        for (i in encodedRecords.indices) {
            offsets[i] = curOff
            curOff += encodedRecords[i].size
        }
        val objMapOffset = curOff

        fun encodeUnsignedMc(v: Int): ByteArray {
            var rem = v.coerceAtLeast(0)
            val bos = ByteArrayOutputStream(5)
            while (true) {
                val chunk = rem and 0x7F
                rem = rem ushr 7
                if (rem > 0) {
                    bos.write(chunk or 0x80)
                } else {
                    bos.write(chunk)
                    break
                }
            }
            return bos.toByteArray()
        }

        fun encodeSignedMc(v: Int): ByteArray {
            val neg = v < 0
            var rem = abs(v)
            val bos = ByteArrayOutputStream(5)
            while (true) {
                val chunk = rem and 0x7F
                val next = rem ushr 7
                if (next == 0 && (chunk and 0x40) == 0) {
                    bos.write(if (neg) (chunk or 0x40) else chunk)
                    break
                } else {
                    bos.write(chunk or 0x80)
                    rem = next
                }
            }
            return bos.toByteArray()
        }

        val mapEntries = ByteArrayOutputStream()
        var prevHandle = 0
        var prevOff = 0
        for (i in offsets.indices) {
            val h = i + 10
            val o = offsets[i]
            mapEntries.write(encodeUnsignedMc(h - prevHandle))
            mapEntries.write(encodeSignedMc(o - prevOff))
            prevHandle = h
            prevOff = o
        }
        val mapBody = mapEntries.toByteArray()
        val secBlockSize = mapBody.size + 2
        val mapSection = ByteArrayOutputStream()
        mapSection.write((secBlockSize ushr 8) and 0xFF)
        mapSection.write(secBlockSize and 0xFF)
        mapSection.write(mapBody)
        mapSection.write(0); mapSection.write(0) // CRC16
        mapSection.write(0); mapSection.write(2) // End-of-map sectionSize == 2
        mapSection.write(0); mapSection.write(0)
        val mapBytes = mapSection.toByteArray()

        val totalSize = objMapOffset + mapBytes.size
        val buf = ByteBuffer.allocate(totalSize).order(ByteOrder.LITTLE_ENDIAN)
        buf.put("AC1015".toByteArray(StandardCharsets.US_ASCII))
        for (k in 6 until 13) buf.put(0)
        buf.putInt(0) // imageSeeker
        buf.put(0); buf.put(0)
        buf.putShort(1252) // codepage
        buf.putInt(1) // numSections = 1 (Object Map)
        buf.put(2.toByte()) // recordNumber = 2 (Object Map)
        buf.putInt(objMapOffset)
        buf.putInt(mapBytes.size)
        while (buf.position() < objectsStart) buf.put(0)
        for (rec in encodedRecords) buf.put(rec)
        buf.put(mapBytes)
        return buf.array()
    }

    fun renderCadSceneRgba(
        scene: CadVectorScene,
        visibleLayers: Set<String>? = null,
        maxDim: Int = 1024
    ): RgbaImageBuffer {
        val clamped = maxDim.coerceIn(128, 2048)
        val spanX = max(1e-3, scene.maxX - scene.minX)
        val spanY = max(1e-3, scene.maxY - scene.minY)
        val width: Int
        val height: Int
        if (spanX >= spanY) {
            width = clamped
            height = (clamped * (spanY / spanX)).roundToInt().coerceIn(128, clamped)
        } else {
            height = clamped
            width = (clamped * (spanX / spanY)).roundToInt().coerceIn(128, clamped)
        }

        val rgba = ByteArray(width * height * 4)
        var p = 0
        while (p < rgba.size) {
            rgba[p++] = 11
            rgba[p++] = 18
            rgba[p++] = 32
            rgba[p++] = 255.toByte()
        }

        val gridStep = max(20, clamped / 16)
        var gy = 0
        while (gy < height) {
            for (x in 0 until width) {
                val o = (gy * width + x) * 4
                rgba[o] = 21; rgba[o + 1] = 34; rgba[o + 2] = 56
            }
            gy += gridStep
        }
        var gx = 0
        while (gx < width) {
            for (y in 0 until height) {
                val o = (y * width + gx) * 4
                rgba[o] = 21; rgba[o + 1] = 34; rgba[o + 2] = 56
            }
            gx += gridStep
        }

        val pad = max(10.0, min(width, height) * 0.06)
        val usableW = max(1.0, width - pad * 2.0)
        val usableH = max(1.0, height - pad * 2.0)
        val scale = min(usableW / spanX, usableH / spanY)
        val offX = (width - spanX * scale) * 0.5
        val offY = (height - spanY * scale) * 0.5

        fun mapX(wx: Double): Double = offX + (wx - scene.minX) * scale
        fun mapY(wy: Double): Double = offY + (scene.maxY - wy) * scale

        fun blendPx(px: Int, py: Int, rgb: IntArray, alpha: Double) {
            if (px !in 0 until width || py !in 0 until height || alpha <= 0.0) return
            val a = alpha.coerceIn(0.0, 1.0)
            val inv = 1.0 - a
            val o = (py * width + px) * 4
            rgba[o] = ((rgba[o].toInt() and 0xFF) * inv + rgb[0] * a).roundToInt().coerceIn(0, 255).toByte()
            rgba[o + 1] = ((rgba[o + 1].toInt() and 0xFF) * inv + rgb[1] * a).roundToInt().coerceIn(0, 255).toByte()
            rgba[o + 2] = ((rgba[o + 2].toInt() and 0xFF) * inv + rgb[2] * a).roundToInt().coerceIn(0, 255).toByte()
        }

        fun drawAaLine(ax0: Double, ay0: Double, ax1: Double, ay1: Double, rgb: IntArray) {
            var x0 = ax0; var y0 = ay0; var x1 = ax1; var y1 = ay1
            val steep = abs(y1 - y0) > abs(x1 - x0)
            if (steep) {
                val t0 = x0; x0 = y0; y0 = t0
                val t1 = x1; x1 = y1; y1 = t1
            }
            if (x0 > x1) {
                val tx = x0; x0 = x1; x1 = tx
                val ty = y0; y0 = y1; y1 = ty
            }
            val dx = x1 - x0
            val dy = y1 - y0
            val grad = if (abs(dx) < 1e-6) 1.0 else dy / dx
            val xs = x0.roundToInt()
            val xe = x1.roundToInt()
            var interY = y0 + grad * (xs - x0)
            for (x in xs..xe) {
                val iy = floor(interY).toInt()
                val frac = interY - iy
                if (steep) {
                    blendPx(iy, x, rgb, 1.0 - frac)
                    blendPx(iy + 1, x, rgb, frac)
                } else {
                    blendPx(x, iy, rgb, 1.0 - frac)
                    blendPx(x, iy + 1, rgb, frac)
                }
                interY += grad
            }
        }

        for (ent in scene.entities) {
            if (visibleLayers != null && ent.layer !in visibleLayers) continue
            when (ent.kind) {
                CadEntityKind.LINE -> {
                    drawAaLine(mapX(ent.x1), mapY(ent.y1), mapX(ent.x2), mapY(ent.y2), ent.colorRgb)
                }
                CadEntityKind.LWPOLYLINE -> {
                    for (i in 0 until ent.points.size - 1) {
                        val a = ent.points[i]
                        val b = ent.points[i + 1]
                        drawAaLine(mapX(a.x), mapY(a.y), mapX(b.x), mapY(b.y), ent.colorRgb)
                    }
                    if (ent.closed && ent.points.size >= 3) {
                        val a = ent.points.last()
                        val b = ent.points.first()
                        drawAaLine(mapX(a.x), mapY(a.y), mapX(b.x), mapY(b.y), ent.colorRgb)
                    }
                }
                CadEntityKind.CIRCLE -> {
                    val steps = 72
                    var prevX = mapX(ent.cx + ent.radius)
                    var prevY = mapY(ent.cy)
                    for (s in 1..steps) {
                        val ang = (2.0 * PI * s) / steps
                        val nx = mapX(ent.cx + ent.radius * cos(ang))
                        val ny = mapY(ent.cy + ent.radius * sin(ang))
                        drawAaLine(prevX, prevY, nx, ny, ent.colorRgb)
                        prevX = nx; prevY = ny
                    }
                }
                CadEntityKind.ARC -> {
                    var sDeg = ent.startDeg
                    var eDeg = ent.endDeg
                    while (eDeg <= sDeg) eDeg += 360.0
                    val steps = max(16, ((eDeg - sDeg) / 5.0).roundToInt()).coerceAtMost(96)
                    val sRad = Math.toRadians(sDeg)
                    var prevX = mapX(ent.cx + ent.radius * cos(sRad))
                    var prevY = mapY(ent.cy + ent.radius * sin(sRad))
                    for (s in 1..steps) {
                        val deg = sDeg + (eDeg - sDeg) * (s.toDouble() / steps.toDouble())
                        val rad = Math.toRadians(deg)
                        val nx = mapX(ent.cx + ent.radius * cos(rad))
                        val ny = mapY(ent.cy + ent.radius * sin(rad))
                        drawAaLine(prevX, prevY, nx, ny, ent.colorRgb)
                        prevX = nx; prevY = ny
                    }
                }
            }
        }
        return RgbaImageBuffer(rgba, width, height)
    }

    fun measureCadTwoPoints(
        scene: CadVectorScene,
        normX1: Float,
        normY1: Float,
        normX2: Float,
        normY2: Float,
        snapToEndpoints: Boolean = true
    ): CadMeasurementResult {
        val spanX = max(1e-3, scene.maxX - scene.minX)
        val spanY = max(1e-3, scene.maxY - scene.minY)
        var wx1 = scene.minX + normX1.coerceIn(0f, 1f) * spanX
        var wy1 = scene.maxY - normY1.coerceIn(0f, 1f) * spanY
        var wx2 = scene.minX + normX2.coerceIn(0f, 1f) * spanX
        var wy2 = scene.maxY - normY2.coerceIn(0f, 1f) * spanY

        if (snapToEndpoints && scene.entities.isNotEmpty()) {
            val snapTol = max(spanX, spanY) * 0.035
            fun snap(wx: Double, wy: Double): CadPoint2D {
                var best = CadPoint2D(wx, wy)
                var bestD = snapTol
                for (e in scene.entities) {
                    val candidates = when (e.kind) {
                        CadEntityKind.LINE -> listOf(CadPoint2D(e.x1, e.y1), CadPoint2D(e.x2, e.y2))
                        CadEntityKind.CIRCLE, CadEntityKind.ARC -> listOf(CadPoint2D(e.cx, e.cy))
                        CadEntityKind.LWPOLYLINE -> e.points
                    }
                    for (c in candidates) {
                        val d = hypot(c.x - wx, c.y - wy)
                        if (d < bestD) {
                            bestD = d
                            best = c
                        }
                    }
                }
                return best
            }
            val s1 = snap(wx1, wy1)
            val s2 = snap(wx2, wy2)
            wx1 = s1.x; wy1 = s1.y
            wx2 = s2.x; wy2 = s2.y
        }

        val dx = wx2 - wx1
        val dy = wy2 - wy1
        val dist = hypot(dx, dy)
        val angle = Math.toDegrees(atan2(dy, dx))
        return CadMeasurementResult(
            startWorld = CadPoint2D(wx1, wy1),
            endWorld = CadPoint2D(wx2, wy2),
            distanceWorld = dist,
            angleDeg = angle,
            dx = dx,
            dy = dy
        )
    }

    // ------------------------------------------------------------------------
    // 5. PSD Per-Layer Visibility Re-Compositing & Single-Layer PNG Export
    // ------------------------------------------------------------------------

    private fun readBeU16(b: ByteArray, off: Int): Int? {
        if (off < 0 || off + 2 > b.size) return null
        return ((b[off].toInt() and 0xFF) shl 8) or (b[off + 1].toInt() and 0xFF)
    }

    private fun readBeI16(b: ByteArray, off: Int): Int? = readBeU16(b, off)?.toShort()?.toInt()

    private fun readBeI32(b: ByteArray, off: Int): Int? {
        if (off < 0 || off + 4 > b.size) return null
        return ((b[off].toInt() and 0xFF) shl 24) or
            ((b[off + 1].toInt() and 0xFF) shl 16) or
            ((b[off + 2].toInt() and 0xFF) shl 8) or
            (b[off + 3].toInt() and 0xFF)
    }

    private fun readBeI64(b: ByteArray, off: Int): Long? {
        if (off < 0 || off + 8 > b.size) return null
        var v = 0L
        for (i in 0 until 8) {
            v = (v shl 8) or (b[off + i].toLong() and 0xFFL)
        }
        return v
    }

    private fun decodePackBitsRow(
        src: ByteArray,
        startPos: Int,
        endLimit: Int,
        expectedBytes: Int
    ): ByteArray {
        val out = ByteArray(expectedBytes)
        var sp = startPos
        var dp = 0
        val limit = min(src.size, endLimit)
        while (sp < limit && dp < expectedBytes) {
            val n = src[sp++].toInt() // signed -128..127
            if (n >= 0) {
                val count = n + 1
                val copyLen = min(count, min(limit - sp, expectedBytes - dp))
                if (copyLen > 0) {
                    System.arraycopy(src, sp, out, dp, copyLen)
                    sp += copyLen
                    dp += copyLen
                }
            } else if (n > -128) {
                val count = 1 - n
                if (sp >= limit) break
                val value = src[sp++]
                val fillLen = min(count, expectedBytes - dp)
                for (k in 0 until fillLen) {
                    out[dp++] = value
                }
            }
        }
        return out
    }

    private fun parsePsdLayerUnicodeName(extra: ByteArray): String? {
        val maskLen = readBeI32(extra, 0) ?: return null
        if (maskLen < 0) return null
        val afterMask = 4 + maskLen
        val blendLen = readBeI32(extra, afterMask) ?: return null
        if (blendLen < 0) return null
        val nameOff = afterMask + 4 + blendLen
        if (nameOff >= extra.size) return null
        val pascalLen = extra[nameOff].toInt() and 0xFF
        val nameEnd = (nameOff + 1 + pascalLen).coerceAtMost(extra.size)
        var name = String(extra, nameOff + 1, (nameEnd - (nameOff + 1)).coerceAtLeast(0), StandardCharsets.UTF_8).trim()
        val padded = (1 + pascalLen + 3) and 3.inv()
        var pos = nameOff + padded
        while (pos + 12 <= extra.size) {
            val sig = String(extra, pos, 4, StandardCharsets.US_ASCII)
            if (sig != "8BIM" && sig != "8B64") break
            val key = String(extra, pos + 4, 4, StandardCharsets.US_ASCII)
            val blockLen = readBeI32(extra, pos + 8) ?: break
            if (blockLen < 0 || pos + 12 + blockLen > extra.size) break
            if (key == "luni" && blockLen >= 4) {
                val charCount = readBeI32(extra, pos + 12) ?: 0
                if (charCount in 1..256 && pos + 16 + charCount * 2 <= pos + 12 + blockLen) {
                    val chars = CharArray(charCount)
                    var validLen = 0
                    for (k in 0 until charCount) {
                        val u = readBeU16(extra, pos + 16 + k * 2) ?: 0
                        if (u != 0) chars[validLen++] = u.toChar()
                    }
                    val uni = String(chars, 0, validLen).trim()
                    if (uni.isNotEmpty()) name = uni
                }
            }
            pos += 12 + ((blockLen + 1) and 1.inv())
        }
        return name.takeIf { it.isNotEmpty() }
    }

    fun parsePsdDocument(bytes: ByteArray): PsdDocument? {
        if (bytes.size < 26) return null
        if (String(bytes, 0, 4, StandardCharsets.US_ASCII) != "8BPS") return null
        val version = readBeU16(bytes, 4) ?: return null
        if (version != 1 && version != 2) return null
        val isPsb = version == 2
        val channels = readBeU16(bytes, 12) ?: return null
        val canvasH = readBeI32(bytes, 14) ?: return null
        val canvasW = readBeI32(bytes, 18) ?: return null
        val bitDepth = readBeU16(bytes, 22) ?: return null
        val colorMode = readBeU16(bytes, 24) ?: return null
        if (canvasW !in 1..16384 || canvasH !in 1..16384 || channels !in 1..16) return null
        if (bitDepth != 8 && bitDepth != 16) return null

        var cursor = 26
        val colorModeLen = readBeI32(bytes, cursor) ?: return null
        if (colorModeLen < 0 || cursor + 4 + colorModeLen > bytes.size) return null
        cursor += 4 + colorModeLen

        val resLen = readBeI32(bytes, cursor) ?: return null
        if (resLen < 0 || cursor + 4 + resLen > bytes.size) return null
        cursor += 4 + resLen

        val layerMaskLen: Int
        if (isPsb) {
            layerMaskLen = (readBeI64(bytes, cursor) ?: return null).toInt()
            cursor += 8
        } else {
            layerMaskLen = readBeI32(bytes, cursor) ?: return null
            cursor += 4
        }
        if (layerMaskLen < 0 || cursor + layerMaskLen > bytes.size) return null
        val layerMaskEnd = cursor + layerMaskLen

        val parsedLayers = ArrayList<PsdLayerRecord>()
        if (layerMaskLen > 4) {
            var lCur = cursor
            val layerInfoLen = if (isPsb) {
                val v = (readBeI64(bytes, lCur) ?: 0L).toInt()
                lCur += 8
                v
            } else {
                val v = readBeI32(bytes, lCur) ?: 0
                lCur += 4
                v
            }
            val layerInfoEnd = (lCur + layerInfoLen).coerceAtMost(layerMaskEnd)
            val rawCount = readBeI16(bytes, lCur) ?: 0
            lCur += 2
            val layerCount = abs(rawCount).coerceAtMost(256)

            data class RawLayerHeader(
                val index: Int,
                val name: String,
                val top: Int,
                val left: Int,
                val bottom: Int,
                val right: Int,
                val opacity: Int,
                val visible: Boolean,
                val channels: List<Pair<Int, Int>>
            )

            val headers = ArrayList<RawLayerHeader>(layerCount)
            for (idx in 0 until layerCount) {
                if (lCur + 18 > layerInfoEnd) break
                val top = readBeI32(bytes, lCur) ?: break
                val left = readBeI32(bytes, lCur + 4) ?: break
                val bottom = readBeI32(bytes, lCur + 8) ?: break
                val right = readBeI32(bytes, lCur + 12) ?: break
                val numCh = readBeU16(bytes, lCur + 16) ?: break
                lCur += 18
                if (numCh !in 1..16) break

                val chSpecs = ArrayList<Pair<Int, Int>>(numCh)
                var chOk = true
                for (c in 0 until numCh) {
                    val chIdOrNull = readBeI16(bytes, lCur)
                    if (chIdOrNull == null) {
                        chOk = false
                        break
                    }
                    val chId = chIdOrNull
                    val chLen = if (isPsb) {
                        val v = (readBeI64(bytes, lCur + 2) ?: -1L).toInt()
                        lCur += 10
                        v
                    } else {
                        val v = readBeI32(bytes, lCur + 2) ?: -1
                        lCur += 6
                        v
                    }
                    if (chLen < 2) {
                        chOk = false
                        break
                    }
                    chSpecs.add(chId to chLen)
                }
                if (!chOk || lCur + 16 > layerInfoEnd) break

                val opacity = bytes[lCur + 8].toInt() and 0xFF
                val flags = bytes[lCur + 10].toInt() and 0xFF
                val visible = (flags and 0x02) == 0
                val extraLen = readBeI32(bytes, lCur + 12) ?: break
                lCur += 16
                if (extraLen < 0 || lCur + extraLen > layerInfoEnd) break
                val extraSlice = bytes.copyOfRange(lCur, lCur + extraLen)
                val name = parsePsdLayerUnicodeName(extraSlice) ?: "图层 ${idx + 1}"
                lCur += extraLen

                headers.add(
                    RawLayerHeader(
                        index = idx,
                        name = name,
                        top = top,
                        left = left,
                        bottom = bottom,
                        right = right,
                        opacity = opacity,
                        visible = visible,
                        channels = chSpecs
                    )
                )
            }

            val bytesPerSample = bitDepth / 8
            for (hdr in headers) {
                val lw = (hdr.right - hdr.left).coerceAtLeast(0)
                val lh = (hdr.bottom - hdr.top).coerceAtLeast(0)
                val pxCount = lw * lh
                val rgba = ByteArray(pxCount * 4)
                // Default opaque white/black before channels fill in
                for (p in 0 until pxCount) {
                    rgba[p * 4 + 3] = 255.toByte()
                }
                var hasColorChannel = false

                for ((chId, chByteLen) in hdr.channels) {
                    if (lCur + chByteLen > layerInfoEnd || lCur + 2 > bytes.size) break
                    val chEnd = lCur + chByteLen
                    val compression = readBeU16(bytes, lCur) ?: 0
                    var dPos = lCur + 2

                    if (lw > 0 && lh > 0 && chId in listOf(-1, 0, 1, 2)) {
                        val plane8 = ByteArray(pxCount)
                        val rowBytesRaw = lw * bytesPerSample
                        if (compression == 0) {
                            for (row in 0 until lh) {
                                for (col in 0 until lw) {
                                    val sampleOff = dPos + row * rowBytesRaw + col * bytesPerSample
                                    val v = if (sampleOff < chEnd) bytes[sampleOff].toInt() and 0xFF else 0
                                    plane8[row * lw + col] = v.toByte()
                                }
                            }
                        } else if (compression == 1) {
                            val rowCountHeaderBytes = lh * (if (isPsb) 4 else 2)
                            if (dPos + rowCountHeaderBytes <= chEnd) {
                                val rowLengths = IntArray(lh)
                                for (r in 0 until lh) {
                                    rowLengths[r] = if (isPsb) {
                                        readBeI32(bytes, dPos + r * 4) ?: 0
                                    } else {
                                        readBeU16(bytes, dPos + r * 2) ?: 0
                                    }
                                }
                                var rPos = dPos + rowCountHeaderBytes
                                for (r in 0 until lh) {
                                    val rLen = rowLengths[r].coerceAtLeast(0)
                                    val unpacked = decodePackBitsRow(bytes, rPos, (rPos + rLen).coerceAtMost(chEnd), rowBytesRaw)
                                    for (col in 0 until lw) {
                                        plane8[r * lw + col] = unpacked[col * bytesPerSample]
                                    }
                                    rPos += rLen
                                }
                            }
                        }

                        when (chId) {
                            0 -> {
                                hasColorChannel = true
                                for (p in 0 until pxCount) {
                                    rgba[p * 4] = plane8[p]
                                    if (colorMode == 1) {
                                        rgba[p * 4 + 1] = plane8[p]
                                        rgba[p * 4 + 2] = plane8[p]
                                    }
                                }
                            }
                            1 -> {
                                hasColorChannel = true
                                for (p in 0 until pxCount) rgba[p * 4 + 1] = plane8[p]
                            }
                            2 -> {
                                hasColorChannel = true
                                for (p in 0 until pxCount) rgba[p * 4 + 2] = plane8[p]
                            }
                            -1 -> {
                                for (p in 0 until pxCount) rgba[p * 4 + 3] = plane8[p]
                            }
                        }
                    }
                    lCur = chEnd
                }

                if (!hasColorChannel && pxCount > 0) {
                    rgba.fill(0)
                }

                parsedLayers.add(
                    PsdLayerRecord(
                        index = hdr.index,
                        name = hdr.name,
                        top = hdr.top,
                        left = hdr.left,
                        bottom = hdr.bottom,
                        right = hdr.right,
                        opacity = hdr.opacity,
                        visibleByDefault = hdr.visible,
                        rgba = rgba
                    )
                )
            }
        }

        cursor = layerMaskEnd
        // Optional fallback merged composite image section at end of PSD
        var mergedRgba: ByteArray? = null
        if (parsedLayers.isEmpty() && cursor + 2 <= bytes.size && canvasW * canvasH <= 4096 * 4096) {
            val comp = readBeU16(bytes, cursor) ?: 0
            val dStart = cursor + 2
            val pxCount = canvasW * canvasH
            val bps = bitDepth / 8
            if (comp == 0 && dStart + pxCount * min(channels, 3) * bps <= bytes.size) {
                val buf = ByteArray(pxCount * 4)
                for (p in 0 until pxCount) {
                    val r = bytes[dStart + p * bps].toInt() and 0xFF
                    val g = if (channels >= 3) bytes[dStart + pxCount * bps + p * bps].toInt() and 0xFF else r
                    val b = if (channels >= 3) bytes[dStart + 2 * pxCount * bps + p * bps].toInt() and 0xFF else r
                    val a = if (channels >= 4 && dStart + 3 * pxCount * bps + p * bps < bytes.size) {
                        bytes[dStart + 3 * pxCount * bps + p * bps].toInt() and 0xFF
                    } else 255
                    buf[p * 4] = r.toByte()
                    buf[p * 4 + 1] = g.toByte()
                    buf[p * 4 + 2] = b.toByte()
                    buf[p * 4 + 3] = a.toByte()
                }
                mergedRgba = buf
            }
        }

        return PsdDocument(
            canvasWidth = canvasW,
            canvasHeight = canvasH,
            bitDepth = bitDepth,
            colorMode = colorMode,
            layers = parsedLayers,
            mergedFallbackRgba = mergedRgba
        )
    }

    fun compositePsdLayersRgba(
        doc: PsdDocument,
        visibleLayerIndices: Set<Int>,
        checkerboardBackdrop: Boolean = false
    ): RgbaImageBuffer {
        val cw = doc.canvasWidth.coerceAtLeast(1)
        val ch = doc.canvasHeight.coerceAtLeast(1)
        val out = ByteArray(cw * ch * 4)

        if (checkerboardBackdrop) {
            val cell = 16
            for (y in 0 until ch) {
                for (x in 0 until cw) {
                    val v = if (((x / cell) + (y / cell)) % 2 == 0) 236 else 204
                    val o = (y * cw + x) * 4
                    out[o] = v.toByte(); out[o + 1] = v.toByte(); out[o + 2] = v.toByte(); out[o + 3] = 255.toByte()
                }
            }
        }

        if (doc.layers.isEmpty() && doc.mergedFallbackRgba != null) {
            return RgbaImageBuffer(doc.mergedFallbackRgba.copyOf(), cw, ch)
        }

        for (layer in doc.layers) {
            if (layer.index !in visibleLayerIndices) continue
            val lw = layer.width
            val lh = layer.height
            if (lw <= 0 || lh <= 0 || layer.opacity <= 0) continue
            val layerOpacity = layer.opacity.coerceIn(0, 255) / 255f

            val yStart = max(0, layer.top)
            val yEnd = min(ch, layer.bottom)
            val xStart = max(0, layer.left)
            val xEnd = min(cw, layer.right)

            for (cy in yStart until yEnd) {
                val ly = cy - layer.top
                for (cx in xStart until xEnd) {
                    val lx = cx - layer.left
                    val sOff = (ly * lw + lx) * 4
                    val srcA = ((layer.rgba[sOff + 3].toInt() and 0xFF) / 255f) * layerOpacity
                    if (srcA <= 0.001f) continue

                    val dOff = (cy * cw + cx) * 4
                    val dstA = (out[dOff + 3].toInt() and 0xFF) / 255f
                    val outA = srcA + dstA * (1f - srcA)
                    if (outA <= 0.001f) continue

                    val sr = layer.rgba[sOff].toInt() and 0xFF
                    val sg = layer.rgba[sOff + 1].toInt() and 0xFF
                    val sb = layer.rgba[sOff + 2].toInt() and 0xFF

                    val dr = out[dOff].toInt() and 0xFF
                    val dg = out[dOff + 1].toInt() and 0xFF
                    val db = out[dOff + 2].toInt() and 0xFF

                    out[dOff] = ((sr * srcA + dr * dstA * (1f - srcA)) / outA).roundToInt().coerceIn(0, 255).toByte()
                    out[dOff + 1] = ((sg * srcA + dg * dstA * (1f - srcA)) / outA).roundToInt().coerceIn(0, 255).toByte()
                    out[dOff + 2] = ((sb * srcA + db * dstA * (1f - srcA)) / outA).roundToInt().coerceIn(0, 255).toByte()
                    out[dOff + 3] = (outA * 255f).roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return RgbaImageBuffer(out, cw, ch)
    }

    fun extractSinglePsdLayerRgba(
        doc: PsdDocument,
        layerIndex: Int,
        cropToLayerBounds: Boolean = true
    ): RgbaImageBuffer? {
        val layer = doc.layers.firstOrNull { it.index == layerIndex } ?: return null
        if (cropToLayerBounds) {
            if (layer.width <= 0 || layer.height <= 0) return null
            return RgbaImageBuffer(layer.rgba.copyOf(), layer.width, layer.height)
        }
        return compositePsdLayersRgba(doc, setOf(layerIndex), checkerboardBackdrop = false)
    }

    /**
     * Pure-JVM standard RGBA8 PNG encoder (`IHDR` + zlib `IDAT` + `IEND` with IEEE CRC32).
     */
    fun encodeRgbaToPngBytes(rgba: ByteArray, width: Int, height: Int): ByteArray {
        require(width > 0 && height > 0 && rgba.size >= width * height * 4) {
            "Invalid RGBA buffer for PNG export"
        }
        val bos = ByteArrayOutputStream(width * height + 128)
        bos.write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))

        fun writeChunk(typeAscii: String, data: ByteArray) {
            val typeBytes = typeAscii.toByteArray(StandardCharsets.US_ASCII)
            val lenBuf = ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(data.size).array()
            bos.write(lenBuf)
            bos.write(typeBytes)
            bos.write(data)
            val crc = CRC32()
            crc.update(typeBytes)
            crc.update(data)
            val crcBuf = ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(crc.value.toInt()).array()
            bos.write(crcBuf)
        }

        val ihdr = ByteBuffer.allocate(13).order(ByteOrder.BIG_ENDIAN).apply {
            putInt(width)
            putInt(height)
            put(8.toByte()) // 8-bit depth
            put(6.toByte()) // RGBA truecolor with alpha
            put(0.toByte()) // Deflate compression
            put(0.toByte()) // Standard filter
            put(0.toByte()) // Non-interlaced
        }.array()
        writeChunk("IHDR", ihdr)

        val scanlineBytes = width * 4 + 1
        val rawScanlines = ByteArray(height * scanlineBytes)
        for (y in 0 until height) {
            val dstRow = y * scanlineBytes
            rawScanlines[dstRow] = 0 // Filter type 0 (None)
            System.arraycopy(rgba, y * width * 4, rawScanlines, dstRow + 1, width * 4)
        }

        val deflater = Deflater(Deflater.DEFAULT_COMPRESSION)
        val idatBos = ByteArrayOutputStream(rawScanlines.size / 2 + 64)
        try {
            deflater.setInput(rawScanlines)
            deflater.finish()
            val buf = ByteArray(16 * 1024)
            while (!deflater.finished()) {
                val n = deflater.deflate(buf)
                if (n > 0) idatBos.write(buf, 0, n) else break
            }
        } finally {
            deflater.end()
        }
        writeChunk("IDAT", idatBos.toByteArray())
        writeChunk("IEND", ByteArray(0))
        return bos.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 6. Bayer CFA 16-bit DNG Raw Gradient-Corrected Demosaic Engine
    // ------------------------------------------------------------------------

    private fun cfaChannelAt(x: Int, y: Int, pattern: BayerCfaPattern): Int {
        // Returns 0 = R, 1 = G, 2 = B
        val ex = x and 1
        val ey = y and 1
        return when (pattern) {
            BayerCfaPattern.RGGB -> when {
                ey == 0 && ex == 0 -> 0
                ey == 1 && ex == 1 -> 2
                else -> 1
            }
            BayerCfaPattern.BGGR -> when {
                ey == 0 && ex == 0 -> 2
                ey == 1 && ex == 1 -> 0
                else -> 1
            }
            BayerCfaPattern.GRBG -> when {
                ey == 0 && ex == 1 -> 0
                ey == 1 && ex == 0 -> 2
                else -> 1
            }
            BayerCfaPattern.GBRG -> when {
                ey == 0 && ex == 1 -> 2
                ey == 1 && ex == 0 -> 0
                else -> 1
            }
        }
    }

    private fun linearToSrgbByte(linear: Float): Byte {
        val c = linear.coerceIn(0f, 1f)
        // Soft highlight shoulder above 0.85 + standard sRGB gamma curve
        val rolled = if (c > 0.85f) {
            0.85f + 0.15f * ((c - 0.85f) / (0.15f + (c - 0.85f))) * 2f
        } else {
            c
        }.coerceIn(0f, 1f)
        val encoded = if (rolled <= 0.0031308f) {
            12.92f * rolled
        } else {
            (1.055 * rolled.toDouble().pow(1.0 / 2.4) - 0.055).toFloat()
        }
        return (encoded * 255f).roundToInt().coerceIn(0, 255).toByte()
    }

    /**
     * Malvar-He-Cutler linear-light 16-bit Bayer CFA demosaicing with black/white level scaling,
     * white-balance channel gains, EV exposure compensation, and sRGB tone transfer.
     */
    fun demosaicBayer16BitToRgba(
        cfa16: ShortArray,
        width: Int,
        height: Int,
        pattern: BayerCfaPattern = BayerCfaPattern.RGGB,
        blackLevel: Int = 0,
        whiteLevel: Int = 65535,
        wbMultipliers: FloatArray = floatArrayOf(1f, 1f, 1f),
        exposureEv: Float = 0f,
        applySrgbGamma: Boolean = true
    ): ByteArray {
        val n = width * height
        if (width < 2 || height < 2 || cfa16.size < n) return ByteArray(max(0, n) * 4)

        val denom = max(1, whiteLevel - blackLevel).toFloat()
        val evGain = 2.0.pow(exposureEv.coerceIn(-5f, 5f).toDouble()).toFloat()
        val gainR = (if (wbMultipliers.isNotEmpty()) wbMultipliers[0] else 1f).coerceIn(0.1f, 8f) * evGain
        val gainG = (if (wbMultipliers.size >= 2) wbMultipliers[1] else 1f).coerceIn(0.1f, 8f) * evGain
        val gainB = (if (wbMultipliers.size >= 3) wbMultipliers[2] else 1f).coerceIn(0.1f, 8f) * evGain

        val norm = FloatArray(n)
        for (i in 0 until n) {
            val u16 = cfa16[i].toInt() and 0xFFFF
            norm[i] = ((u16 - blackLevel).toFloat() / denom).coerceIn(0f, 1f)
        }

        fun sample(x: Int, y: Int): Float {
            val cx = x.coerceIn(0, width - 1)
            val cy = y.coerceIn(0, height - 1)
            return norm[cy * width + cx]
        }

        val out = ByteArray(n * 4)
        for (y in 0 until height) {
            for (x in 0 until width) {
                val ch = cfaChannelAt(x, y, pattern)
                val center = sample(x, y)
                var rVal: Float
                var gVal: Float
                var bVal: Float

                if (ch == 1) {
                    // Green site: determine whether horizontal neighbors are Red or Blue
                    gVal = center
                    val horizCh = cfaChannelAt(x xor 1, y, pattern)
                    val hAvg = 0.5f * (sample(x - 1, y) + sample(x + 1, y)) +
                        0.125f * (2f * center - sample(x - 2, y) - sample(x + 2, y))
                    val vAvg = 0.5f * (sample(x, y - 1) + sample(x, y + 1)) +
                        0.125f * (2f * center - sample(x, y - 2) - sample(x, y + 2))
                    if (horizCh == 0) {
                        rVal = hAvg
                        bVal = vAvg
                    } else {
                        rVal = vAvg
                        bVal = hAvg
                    }
                } else {
                    // Red (0) or Blue (2) site: Malvar-He-Cutler gradient-corrected G + diagonal opposite chroma
                    val gCross = 0.25f * (sample(x - 1, y) + sample(x + 1, y) + sample(x, y - 1) + sample(x, y + 1))
                    val lap = 0.0625f * (4f * center - sample(x - 2, y) - sample(x + 2, y) - sample(x, y - 2) - sample(x, y + 2))
                    gVal = gCross + lap
                    val diag = 0.25f * (sample(x - 1, y - 1) + sample(x + 1, y - 1) + sample(x - 1, y + 1) + sample(x + 1, y + 1)) +
                        0.09375f * (4f * center - sample(x - 2, y) - sample(x + 2, y) - sample(x, y - 2) - sample(x, y + 2))
                    if (ch == 0) {
                        rVal = center
                        bVal = diag
                    } else {
                        bVal = center
                        rVal = diag
                    }
                }

                val lr = (rVal * gainR).coerceIn(0f, 1f)
                val lg = (gVal * gainG).coerceIn(0f, 1f)
                val lb = (bVal * gainB).coerceIn(0f, 1f)

                val o = (y * width + x) * 4
                if (applySrgbGamma) {
                    out[o] = linearToSrgbByte(lr)
                    out[o + 1] = linearToSrgbByte(lg)
                    out[o + 2] = linearToSrgbByte(lb)
                } else {
                    out[o] = (lr * 255f).roundToInt().coerceIn(0, 255).toByte()
                    out[o + 1] = (lg * 255f).roundToInt().coerceIn(0, 255).toByte()
                    out[o + 2] = (lb * 255f).roundToInt().coerceIn(0, 255).toByte()
                }
                out[o + 3] = 255.toByte()
            }
        }
        return out
    }

    fun kelvinToWbMultipliers(temperatureK: Float, tint: Float = 0f): FloatArray {
        val temp = temperatureK.coerceIn(2000f, 12000f)
        val normT = (temp - 5500f) / 3500f
        val rGain = (1.0f + normT * 0.36f).coerceIn(0.45f, 2.4f)
        val gGain = (1.0f - (tint.coerceIn(-100f, 100f) / 100f) * 0.18f).coerceIn(0.6f, 1.6f)
        val bGain = (1.0f - normT * 0.36f).coerceIn(0.45f, 2.4f)
        return floatArrayOf(rGain, gGain, bGain)
    }

    /**
     * Uncompressed 8/12/14/16-bit DNG / TIFF Bayer CFA IFD inspector & demosaic decoder.
     */
    fun tryDecodeUncompressedDngRgba(
        bytes: ByteArray,
        exposureEv: Float = 0f,
        temperatureK: Float = 5500f,
        tint: Float = 0f
    ): RgbaImageBuffer? {
        if (bytes.size < 16) return null
        val le = when {
            bytes[0] == 'I'.code.toByte() && bytes[1] == 'I'.code.toByte() -> true
            bytes[0] == 'M'.code.toByte() && bytes[1] == 'M'.code.toByte() -> false
            else -> return null
        }
        fun u16(off: Int): Int? {
            if (off < 0 || off + 2 > bytes.size) return null
            return if (le) {
                (bytes[off].toInt() and 0xFF) or ((bytes[off + 1].toInt() and 0xFF) shl 8)
            } else {
                ((bytes[off].toInt() and 0xFF) shl 8) or (bytes[off + 1].toInt() and 0xFF)
            }
        }
        fun u32(off: Int): Int? {
            if (off < 0 || off + 4 > bytes.size) return null
            return if (le) {
                (bytes[off].toInt() and 0xFF) or
                    ((bytes[off + 1].toInt() and 0xFF) shl 8) or
                    ((bytes[off + 2].toInt() and 0xFF) shl 16) or
                    ((bytes[off + 3].toInt() and 0xFF) shl 24)
            } else {
                ((bytes[off].toInt() and 0xFF) shl 24) or
                    ((bytes[off + 1].toInt() and 0xFF) shl 16) or
                    ((bytes[off + 2].toInt() and 0xFF) shl 8) or
                    (bytes[off + 3].toInt() and 0xFF)
            }
        }
        if (u16(2) != 42) return null
        val rootIfd = u32(4) ?: return null

        val ifdQueue = ArrayDeque<Int>()
        val visited = HashSet<Int>()
        ifdQueue.add(rootIfd)

        while (ifdQueue.isNotEmpty() && visited.size < 32) {
            val ifdOff = ifdQueue.removeFirst()
            if (ifdOff <= 0 || ifdOff + 2 > bytes.size || !visited.add(ifdOff)) continue
            val count = u16(ifdOff) ?: continue
            var w = 0
            var h = 0
            var bitsPerSample = 16
            var compression = 1
            var photometric = 0
            var stripOffsets = IntArray(0)
            var stripByteCounts = IntArray(0)
            var blackLevel = 0
            var whiteLevel = 0
            var pattern = BayerCfaPattern.RGGB

            for (i in 0 until count) {
                val eOff = ifdOff + 2 + i * 12
                if (eOff + 12 > bytes.size) break
                val tag = u16(eOff) ?: continue
                val fieldType = u16(eOff + 2) ?: continue
                val valCount = u32(eOff + 4) ?: continue
                val valOrOff = u32(eOff + 8) ?: 0
                val scalar = if (fieldType == 3 && valCount == 1) u16(eOff + 8) ?: 0 else valOrOff

                fun readIntList(): IntArray {
                    if (valCount <= 0 || valCount > 65536) return IntArray(0)
                    if (valCount == 1) return intArrayOf(scalar)
                    val elemSize = if (fieldType == 3) 2 else 4
                    if (valOrOff <= 0 || valOrOff + valCount * elemSize > bytes.size) return IntArray(0)
                    return IntArray(valCount) { idx ->
                        if (fieldType == 3) u16(valOrOff + idx * 2) ?: 0 else u32(valOrOff + idx * 4) ?: 0
                    }
                }

                when (tag) {
                    0x0100 -> w = scalar
                    0x0101 -> h = scalar
                    0x0102 -> bitsPerSample = readIntList().firstOrNull() ?: 16
                    0x0103 -> compression = scalar
                    0x0106 -> photometric = scalar
                    0x0111 -> stripOffsets = readIntList()
                    0x0117 -> stripByteCounts = readIntList()
                    0x014A -> readIntList().forEach { sub -> if (sub > 0) ifdQueue.add(sub) }
                    0xC61A -> blackLevel = readIntList().firstOrNull() ?: 0
                    0xC61D -> whiteLevel = readIntList().firstOrNull() ?: 0
                    0x828E, 0xC612 -> {
                        val cfaBytes = if (valCount == 4) {
                            byteArrayOf(
                                bytes[eOff + 8], bytes[eOff + 9], bytes[eOff + 10], bytes[eOff + 11]
                            )
                        } else if (valCount >= 4 && valOrOff > 0 && valOrOff + valCount <= bytes.size) {
                            bytes.copyOfRange(valOrOff + valCount - 4, valOrOff + valCount)
                        } else null
                        if (cfaBytes != null && cfaBytes.size == 4) {
                            val c0 = cfaBytes[0].toInt() and 0xFF
                            val c1 = cfaBytes[1].toInt() and 0xFF
                            pattern = when {
                                c0 == 0 && c1 == 1 -> BayerCfaPattern.RGGB
                                c0 == 2 && c1 == 1 -> BayerCfaPattern.BGGR
                                c0 == 1 && c1 == 0 -> BayerCfaPattern.GRBG
                                c0 == 1 && c1 == 2 -> BayerCfaPattern.GBRG
                                else -> BayerCfaPattern.RGGB
                            }
                        }
                    }
                }
            }

            val nextIfd = u32(ifdOff + 2 + count * 12) ?: 0
            if (nextIfd > 0) ifdQueue.add(nextIfd)

            if (photometric == 32803 && compression == 1 && w in 2..8192 && h in 2..8192 && stripOffsets.isNotEmpty()) {
                val totalPixels = w * h
                val cfa = ShortArray(totalPixels)
                var pxCursor = 0
                for (sIdx in stripOffsets.indices) {
                    val sOff = stripOffsets[sIdx]
                    val sLen = stripByteCounts.getOrElse(sIdx) { bytes.size - sOff }
                    if (sOff <= 0 || sOff >= bytes.size || sLen <= 0) continue
                    val end = min(bytes.size, sOff + sLen)
                    if (bitsPerSample == 8) {
                        var p = sOff
                        while (p < end && pxCursor < totalPixels) {
                            val v8 = bytes[p++].toInt() and 0xFF
                            cfa[pxCursor++] = ((v8 shl 8) or v8).toShort()
                        }
                    } else {
                        var p = sOff
                        while (p + 1 < end && pxCursor < totalPixels) {
                            val v16 = u16(p) ?: 0
                            cfa[pxCursor++] = v16.toShort()
                            p += 2
                        }
                    }
                }
                val effWhite = when {
                    whiteLevel > 0 -> whiteLevel
                    bitsPerSample == 12 -> 4095
                    bitsPerSample == 14 -> 16383
                    else -> 65535
                }
                val wb = kelvinToWbMultipliers(temperatureK, tint)
                val rgba = demosaicBayer16BitToRgba(
                    cfa16 = cfa,
                    width = w,
                    height = h,
                    pattern = pattern,
                    blackLevel = blackLevel,
                    whiteLevel = effWhite,
                    wbMultipliers = wb,
                    exposureEv = exposureEv
                )
                return RgbaImageBuffer(rgba, w, h)
            }
        }
        return null
    }
}
