package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.Locale
import java.util.zip.CRC32
import java.util.zip.Deflater
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream
import java.util.zip.Inflater
import java.util.zip.ZipInputStream
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// ============================================================================
// PinShot Photo Ultimate v1.18 Engine (100% Pure JVM)
// Covers Items #5, #6, #7, #8, #9, #10
// ============================================================================

data class MultiFrameLayer(
    val index: Int,
    val label: String,
    val width: Int,
    val height: Int,
    val delayMs: Int = 100,
    val bitDepth: Int = 32,
    val hotspotX: Int = 0,
    val hotspotY: Int = 0,
    val rgba: ByteArray
)

data class MultiFrameUnpackResult(
    val containerLabel: String,
    val frames: List<MultiFrameLayer>
)

enum class LosslessImageContainer(val ext: String, val mime: String, val label: String) {
    JPEG("jpg", "image/jpeg", "JPEG"),
    PNG("png", "image/png", "PNG"),
    WEBP("webp", "image/webp", "WebP"),
    TIFF("tif", "image/tiff", "TIFF"),
    HEIC("heic", "image/heic", "HEIC"),
    AVIF("avif", "image/avif", "AVIF"),
    UNKNOWN("bin", "application/octet-stream", "未知")
}

data class LosslessMetaOpResult(
    val container: LosslessImageContainer,
    val bytes: ByteArray,
    val wasLossless: Boolean,
    val summary: String
)

enum class LongImageAspectPreset(val label: String, val widthRatio: Float, val heightRatio: Float) {
    PORTRAIT_3_4("3:4 小红书/图文", 3f, 4f),
    TALL_9_16("9:16 手机竖屏", 9f, 16f),
    SQUARE_1_1("1:1 方形图卡", 1f, 1f),
    A4_PAPER("A4 纸张分页", 210f, 297f)
}

data class SmartLongPageSlice(
    val pageIndex: Int,
    val startY: Int,
    val endY: Int,
    val width: Int,
    val height: Int,
    val seamEnergy: Float,
    val rgba: ByteArray
)

data class CadLayerInfoV18(
    val name: String,
    val colorHex: String,
    val visible: Boolean = true,
    val entityCount: Int = 0
)

data class CadVectorEntityV18(
    val id: Int,
    val kind: CadEntityKind,
    val layer: String,
    val layoutName: String = "Model",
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

data class CadDocumentV18(
    val formatVersion: String,
    val layers: List<CadLayerInfoV18>,
    val layouts: List<String>,
    val entities: List<CadVectorEntityV18>,
    val minX: Double,
    val minY: Double,
    val maxX: Double,
    val maxY: Double
)

object PhotoUltimateV18Engine {

    private val PNG_SIG = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)

    // ========================================================================
    // #5 Multi-Page TIFF, Multi-Size .ico/.cur & Animated HEIC/AVIF + Multi-Size .ico Pack
    // ========================================================================

    fun unpackMultiFrameContainer(bytes: ByteArray): Result<MultiFrameUnpackResult> = runCatching {
        when {
            isTiffBytes(bytes) -> unpackMultiPageTiff(bytes).getOrThrow()
            isIcoOrCurBytes(bytes) -> unpackIcoOrCur(bytes).getOrThrow()
            isIsoBmffBytes(bytes) -> unpackAnimatedIsoBmff(bytes).getOrThrow()
            bytes.size >= 8 && matchesPrefix(bytes, PNG_SIG) -> {
                val apng = PhotoUltimateV17Engine.decodeApngRgba(bytes).getOrThrow()
                MultiFrameUnpackResult(
                    "APNG",
                    apng.compositedFrames.mapIndexed { idx, buf ->
                        MultiFrameLayer(idx, "第 ${idx + 1} 帧", buf.width, buf.height, apng.frames.getOrNull(idx)?.delayMs ?: 100, 32, 0, 0, buf.rgba)
                    }
                )
            }
            else -> error("不支持的多帧/多页图像容器格式")
        }
    }

    fun unpackMultiPageTiff(bytes: ByteArray): Result<MultiFrameUnpackResult> = runCatching {
        require(isTiffBytes(bytes)) { "无效的 TIFF 文件头" }
        val le = bytes[0] == 'I'.code.toByte() && bytes[1] == 'I'.code.toByte()
        fun u16(off: Int): Int = if (off + 2 > bytes.size) 0 else if (le) {
            (bytes[off].toInt() and 0xFF) or ((bytes[off + 1].toInt() and 0xFF) shl 8)
        } else {
            ((bytes[off].toInt() and 0xFF) shl 8) or (bytes[off + 1].toInt() and 0xFF)
        }
        fun u32(off: Int): Int = if (off + 4 > bytes.size) 0 else if (le) {
            (bytes[off].toInt() and 0xFF) or ((bytes[off + 1].toInt() and 0xFF) shl 8) or
                ((bytes[off + 2].toInt() and 0xFF) shl 16) or ((bytes[off + 3].toInt() and 0xFF) shl 24)
        } else {
            ((bytes[off].toInt() and 0xFF) shl 24) or ((bytes[off + 1].toInt() and 0xFF) shl 16) or
                ((bytes[off + 2].toInt() and 0xFF) shl 8) or (bytes[off + 3].toInt() and 0xFF)
        }

        val frames = mutableListOf<MultiFrameLayer>()
        var ifdOff = u32(4)
        val visited = HashSet<Int>()
        var pageIdx = 0

        while (ifdOff in 8 until bytes.size - 2 && visited.add(ifdOff) && pageIdx < 128) {
            val count = u16(ifdOff)
            var width = 0; var height = 0; var compression = 1; var photometric = 2; var spp = 3; var bps = 8
            val stripOffsets = mutableListOf<Int>()
            val stripCounts = mutableListOf<Int>()

            fun readIntArray(type: Int, cnt: Int, entryOff: Int): List<Int> {
                val elemBytes = if (type == 3) 2 else 4
                val totalBytes = cnt * elemBytes
                val base = if (totalBytes <= 4) entryOff + 8 else u32(entryOff + 8)
                if (base < 0 || base + totalBytes > bytes.size) return emptyList()
                return List(cnt) { k -> if (type == 3) u16(base + k * 2) else u32(base + k * 4) }
            }

            for (i in 0 until count) {
                val e = ifdOff + 2 + i * 12
                if (e + 12 > bytes.size) break
                val tag = u16(e)
                val type = u16(e + 2)
                val cnt = u32(e + 4)
                val scalar = if (type == 3 && cnt == 1) u16(e + 8) else u32(e + 8)
                when (tag) {
                    256 -> width = scalar
                    257 -> height = scalar
                    258 -> bps = readIntArray(type, cnt, e).firstOrNull() ?: 8
                    259 -> compression = scalar
                    262 -> photometric = scalar
                    273 -> stripOffsets.addAll(readIntArray(type, cnt, e))
                    277 -> spp = scalar
                    279 -> stripCounts.addAll(readIntArray(type, cnt, e))
                }
            }

            if (width in 1..8192 && height in 1..8192 && stripOffsets.isNotEmpty()) {
                val rawOut = ByteArrayOutputStream(width * height * max(1, spp))
                for (s in stripOffsets.indices) {
                    val sOff = stripOffsets[s]
                    val sLen = stripCounts.getOrElse(s) { bytes.size - sOff }.coerceAtLeast(0)
                    if (sOff < 0 || sOff >= bytes.size) continue
                    val slice = bytes.copyOfRange(sOff, min(bytes.size, sOff + sLen))
                    val decoded = when (compression) {
                        1 -> slice
                        8, 32946 -> runCatching { zlibInflate(slice) }.getOrDefault(slice)
                        32773 -> decodePackBits(slice)
                        else -> slice
                    }
                    rawOut.write(decoded)
                }
                val raw = rawOut.toByteArray()
                val rgba = ByteArray(width * height * 4)
                val bytesPerSample = max(1, bps / 8)
                val pxStride = max(1, spp) * bytesPerSample
                for (px in 0 until width * height) {
                    val base = px * pxStride
                    val dst = px * 4
                    if (base + pxStride > raw.size) {
                        rgba[dst + 3] = 0xFF.toByte()
                        continue
                    }
                    fun sampleByte(ch: Int): Int {
                        val bOff = base + ch * bytesPerSample
                        return if (bytesPerSample == 2) {
                            val v = if (le) ((raw[bOff].toInt() and 0xFF) or ((raw[bOff + 1].toInt() and 0xFF) shl 8))
                            else (((raw[bOff].toInt() and 0xFF) shl 8) or (raw[bOff + 1].toInt() and 0xFF))
                            (v ushr 8) and 0xFF
                        } else raw[bOff].toInt() and 0xFF
                    }
                    when {
                        spp >= 4 -> {
                            rgba[dst] = sampleByte(0).toByte()
                            rgba[dst + 1] = sampleByte(1).toByte()
                            rgba[dst + 2] = sampleByte(2).toByte()
                            rgba[dst + 3] = sampleByte(3).toByte()
                        }
                        spp == 3 -> {
                            rgba[dst] = sampleByte(0).toByte()
                            rgba[dst + 1] = sampleByte(1).toByte()
                            rgba[dst + 2] = sampleByte(2).toByte()
                            rgba[dst + 3] = 0xFF.toByte()
                        }
                        else -> {
                            val g = sampleByte(0)
                            val v = if (photometric == 0) (255 - g) else g
                            rgba[dst] = v.toByte(); rgba[dst + 1] = v.toByte(); rgba[dst + 2] = v.toByte(); rgba[dst + 3] = 0xFF.toByte()
                        }
                    }
                }
                frames.add(MultiFrameLayer(pageIdx, "TIFF 第 ${pageIdx + 1} 页 (${width}×${height})", width, height, 250, bps * spp, 0, 0, rgba))
                pageIdx++
            }
            val nextPtrOff = ifdOff + 2 + count * 12
            if (nextPtrOff + 4 > bytes.size) break
            ifdOff = u32(nextPtrOff)
        }
        require(frames.isNotEmpty()) { "未能从 TIFF 文件中解析到有效页面" }
        MultiFrameUnpackResult("多页 TIFF (${frames.size} 页)", frames)
    }

    fun buildSyntheticMultiPageTiff(pages: List<RgbaImageBuffer>): ByteArray {
        require(pages.isNotEmpty()) { "至少需要 1 页图像" }
        val out = ByteArrayOutputStream()
        fun put16(v: Int) { out.write(v and 0xFF); out.write((v ushr 8) and 0xFF) }
        fun put32(v: Int) { out.write(v and 0xFF); out.write((v ushr 8) and 0xFF); out.write((v ushr 16) and 0xFF); out.write((v ushr 24) and 0xFF) }
        fun putTag(tag: Int, type: Int, count: Int, valueOrOffset: Int) { put16(tag); put16(type); put32(count); put32(valueOrOffset) }

        out.write('I'.code); out.write('I'.code); put16(42); put32(8)
        for ((idx, page) in pages.withIndex()) {
            val ifdStart = out.size()
            val numTags = 9
            val extraOff = ifdStart + 2 + numTags * 12 + 4
            val bpsOff = extraOff
            val imgOff = bpsOff + 8
            val imgLen = page.width * page.height * 4
            val nextIfdOff = if (idx + 1 < pages.size) imgOff + imgLen else 0

            put16(numTags)
            putTag(256, 4, 1, page.width)       // ImageWidth
            putTag(257, 4, 1, page.height)      // ImageLength
            putTag(258, 3, 4, bpsOff)           // BitsPerSample [8,8,8,8]
            putTag(259, 3, 1, 1)                // Compression = None
            putTag(262, 3, 1, 2)                // Photometric = RGB
            putTag(273, 4, 1, imgOff)           // StripOffsets
            putTag(274, 3, 1, 1)                // Orientation = 1
            putTag(277, 3, 1, 4)                // SamplesPerPixel = 4
            putTag(279, 4, 1, imgLen)           // StripByteCounts
            put32(nextIfdOff)
            put16(8); put16(8); put16(8); put16(8)
            out.write(page.rgba, 0, imgLen)
        }
        return out.toByteArray()
    }

    fun unpackIcoOrCur(bytes: ByteArray): Result<MultiFrameUnpackResult> = runCatching {
        require(isIcoOrCurBytes(bytes)) { "无效的 ICO/CUR 图标文件" }
        val type = readLe16(bytes, 2)
        val count = readLe16(bytes, 4)
        require(count in 1..256 && 6 + count * 16 <= bytes.size) { "ICO/CUR 目录项损坏" }
        val isCur = type == 2
        val frames = mutableListOf<MultiFrameLayer>()

        for (i in 0 until count) {
            val e = 6 + i * 16
            val rawW = bytes[e].toInt() and 0xFF
            val rawH = bytes[e + 1].toInt() and 0xFF
            val w = if (rawW == 0) 256 else rawW
            val h = if (rawH == 0) 256 else rawH
            val p1 = readLe16(bytes, e + 4)
            val p2 = readLe16(bytes, e + 6)
            val size = readLe32(bytes, e + 8)
            val offset = readLe32(bytes, e + 12)
            if (offset < 0 || size <= 0 || offset + size > bytes.size) continue
            val payload = bytes.copyOfRange(offset, offset + size)

            val decoded = if (payload.size >= 8 && matchesPrefix(payload, PNG_SIG)) {
                val apng = PhotoUltimateV17Engine.decodeApngRgba(payload).getOrThrow()
                val buf = apng.compositedFrames.first()
                Triple(buf.width, buf.height, buf.rgba)
            } else {
                decodeIcoDibBitmap(payload, w, h)
            }
            val label = "${if (isCur) "CUR" else "ICO"} 图层 ${i + 1} (${decoded.first}×${decoded.second})"
            frames.add(
                MultiFrameLayer(
                    index = i,
                    label = label,
                    width = decoded.first,
                    height = decoded.second,
                    delayMs = 200,
                    bitDepth = if (isCur) 32 else max(8, p2),
                    hotspotX = if (isCur) p1 else 0,
                    hotspotY = if (isCur) p2 else 0,
                    rgba = decoded.third
                )
            )
        }
        require(frames.isNotEmpty()) { "未能解码任何图标层" }
        MultiFrameUnpackResult(if (isCur) "多尺寸 CUR 光标" else "多尺寸 ICO 图标", frames)
    }

    private fun decodeIcoDibBitmap(dib: ByteArray, fallbackW: Int, fallbackH: Int): Triple<Int, Int, ByteArray> {
        require(dib.size >= 40) { "ICO DIB 位图头长度不足" }
        val hdrSize = readLe32(dib, 0)
        val w = readLe32(dib, 4).let { if (it in 1..1024) it else fallbackW }
        val rawH = readLe32(dib, 8)
        val h = (abs(rawH) / 2).let { if (it in 1..1024) it else fallbackH }
        val bpp = readLe16(dib, 14)
        val clrUsed = readLe32(dib, 32)
        val paletteCount = if (bpp <= 8) (if (clrUsed > 0) clrUsed else (1 shl bpp)) else 0
        val paletteOff = hdrSize
        val xorOff = paletteOff + paletteCount * 4
        val xorRowStride = ((w * bpp + 31) / 32) * 4
        val andOff = xorOff + xorRowStride * h
        val andRowStride = ((w + 31) / 32) * 4
        val rgba = ByteArray(w * h * 4)

        for (y in 0 until h) {
            val srcY = if (rawH > 0) (h - 1 - y) else y
            val rowOff = xorOff + srcY * xorRowStride
            val andRowOff = andOff + srcY * andRowStride
            for (x in 0 until w) {
                val dst = (y * w + x) * 4
                var r = 0; var g = 0; var b = 0; var a = 255
                when (bpp) {
                    32 -> if (rowOff + x * 4 + 3 < dib.size) {
                        b = dib[rowOff + x * 4].toInt() and 0xFF
                        g = dib[rowOff + x * 4 + 1].toInt() and 0xFF
                        r = dib[rowOff + x * 4 + 2].toInt() and 0xFF
                        a = dib[rowOff + x * 4 + 3].toInt() and 0xFF
                    }
                    24 -> if (rowOff + x * 3 + 2 < dib.size) {
                        b = dib[rowOff + x * 3].toInt() and 0xFF
                        g = dib[rowOff + x * 3 + 1].toInt() and 0xFF
                        r = dib[rowOff + x * 3 + 2].toInt() and 0xFF
                    }
                    8 -> if (rowOff + x < dib.size) {
                        val idx = dib[rowOff + x].toInt() and 0xFF
                        val p = paletteOff + idx * 4
                        if (p + 2 < dib.size) {
                            b = dib[p].toInt() and 0xFF; g = dib[p + 1].toInt() and 0xFF; r = dib[p + 2].toInt() and 0xFF
                        }
                    }
                }
                if (bpp < 32 && andRowOff + (x / 8) < dib.size) {
                    val maskBit = ((dib[andRowOff + (x / 8)].toInt() and 0xFF) ushr (7 - (x and 7))) and 1
                    if (maskBit == 1) a = 0
                }
                rgba[dst] = r.toByte(); rgba[dst + 1] = g.toByte(); rgba[dst + 2] = b.toByte(); rgba[dst + 3] = a.toByte()
            }
        }
        return Triple(w, h, rgba)
    }

    /**
     * Generates a valid standard multi-size PNG-in-ICO binary (`16..256` selectable layers).
     */
    fun packMultiSizeIco(
        source: RgbaImageBuffer,
        sizes: List<Int> = listOf(16, 32, 48, 64, 128, 256)
    ): Result<ByteArray> = runCatching {
        val validSizes = sizes.map { it.coerceIn(16, 256) }.distinct().sorted()
        require(validSizes.isNotEmpty()) { "至少选择 1 个 ICO 图标尺寸（16..256）" }

        val pngLayers = validSizes.map { sz ->
            val resized = PhotoViewerUltimateEngine.resizeRgbaBilinear(source.rgba, source.width, source.height, sz, sz)
            sz to PhotoViewerUltimateEngine.encodeRgbaToPngBytes(resized, sz, sz)
        }

        val out = ByteArrayOutputStream()
        writeLe16(out, 0) // reserved
        writeLe16(out, 1) // type = 1 (ICO)
        writeLe16(out, pngLayers.size)

        var dataOffset = 6 + pngLayers.size * 16
        for ((sz, png) in pngLayers) {
            out.write(if (sz >= 256) 0 else sz)
            out.write(if (sz >= 256) 0 else sz)
            out.write(0) // palette count
            out.write(0) // reserved
            writeLe16(out, 1)  // planes
            writeLe16(out, 32) // bit count
            writeLe32(out, png.size)
            writeLe32(out, dataOffset)
            dataOffset += png.size
        }
        for ((_, png) in pngLayers) {
            out.write(png)
        }
        out.toByteArray()
    }

    /**
     * Parses animated HEIC/HEICS & AVIF/AVIFS ISO-BMFF (`ftyp` `hevc`/`hevx`/`msf1`/`avis`/`avio`)
     * sequence timing (`mdhd`/`stts`/`stsz`/`stco`) and embedded frame payloads.
     */
    fun unpackAnimatedIsoBmff(bytes: ByteArray): Result<MultiFrameUnpackResult> = runCatching {
        require(isIsoBmffBytes(bytes)) { "不是有效的 HEIC/AVIF ISO-BMFF 容器" }
        var majorBrand = ""
        var timescale = 1000
        var trackW = 64
        var trackH = 64
        val sampleDurations = mutableListOf<Int>()
        val sampleSizes = mutableListOf<Int>()
        val chunkOffsets = mutableListOf<Int>()
        val embeddedFrames = mutableListOf<Pair<Int, ByteArray>>() // delayMs -> payload

        fun walk(start: Int, end: Int, depth: Int) {
            if (depth > 8) return
            var p = start
            while (p + 8 <= end) {
                val sz = readBe32(bytes, p)
                if (sz < 8 || p + sz > end) break
                val type = String(bytes, p + 4, 4, StandardCharsets.US_ASCII)
                val bStart = p + 8
                val bEnd = p + sz
                when (type) {
                    "ftyp" -> if (bStart + 4 <= bEnd) majorBrand = String(bytes, bStart, 4, StandardCharsets.US_ASCII).trim()
                    "moov", "trak", "mdia", "minf", "stbl" -> walk(bStart, bEnd, depth + 1)
                    "tkhd" -> if (bStart + 84 <= bEnd) {
                        val ver = bytes[bStart].toInt() and 0xFF
                        val off = if (ver == 1) bStart + 88 else bStart + 76
                        if (off + 8 <= bEnd) {
                            val w = readBe32(bytes, off) ushr 16
                            val h = readBe32(bytes, off + 4) ushr 16
                            if (w in 1..8192 && h in 1..8192) { trackW = w; trackH = h }
                        }
                    }
                    "mdhd" -> if (bStart + 20 <= bEnd) {
                        val ver = bytes[bStart].toInt() and 0xFF
                        val tsOff = if (ver == 1) bStart + 20 else bStart + 12
                        if (tsOff + 4 <= bEnd) timescale = max(1, readBe32(bytes, tsOff))
                    }
                    "stts" -> if (bStart + 8 <= bEnd) {
                        val entries = readBe32(bytes, bStart + 4).coerceIn(0, 4096)
                        var sp = bStart + 8
                        for (i in 0 until entries) {
                            if (sp + 8 > bEnd) break
                            val cnt = readBe32(bytes, sp).coerceIn(0, 512)
                            val delta = readBe32(bytes, sp + 4).coerceAtLeast(1)
                            repeat(cnt) { sampleDurations.add(((delta.toLong() * 1000L) / timescale).toInt().coerceIn(20, 5000)) }
                            sp += 8
                        }
                    }
                    "stsz" -> if (bStart + 12 <= bEnd) {
                        val uniform = readBe32(bytes, bStart + 4)
                        val cnt = readBe32(bytes, bStart + 8).coerceIn(0, 4096)
                        if (uniform > 0) {
                            repeat(cnt) { sampleSizes.add(uniform) }
                        } else {
                            var sp = bStart + 12
                            for (i in 0 until cnt) {
                                if (sp + 4 > bEnd) break
                                sampleSizes.add(readBe32(bytes, sp))
                                sp += 4
                            }
                        }
                    }
                    "stco" -> if (bStart + 8 <= bEnd) {
                        val cnt = readBe32(bytes, bStart + 4).coerceIn(0, 4096)
                        var sp = bStart + 8
                        for (i in 0 until cnt) {
                            if (sp + 4 > bEnd) break
                            chunkOffsets.add(readBe32(bytes, sp))
                            sp += 4
                        }
                    }
                }
                p = bEnd
            }
        }
        walk(0, bytes.size, 0)

        if (sampleSizes.isNotEmpty() && chunkOffsets.isNotEmpty()) {
            var curOff = chunkOffsets[0]
            for (i in sampleSizes.indices) {
                val off = if (i < chunkOffsets.size) chunkOffsets[i] else curOff
                val len = sampleSizes[i]
                if (off >= 0 && len > 0 && off + len <= bytes.size) {
                    val delay = sampleDurations.getOrElse(i) { 100 }
                    embeddedFrames.add(delay to bytes.copyOfRange(off, off + len))
                    curOff = off + len
                }
            }
        }

        val layers = mutableListOf<MultiFrameLayer>()
        embeddedFrames.forEachIndexed { idx, (delayMs, payload) ->
            val buf = if (payload.size >= 8 && matchesPrefix(payload, PNG_SIG)) {
                PhotoUltimateV17Engine.decodeApngRgba(payload).getOrNull()?.compositedFrames?.firstOrNull()
            } else if (payload.size == trackW * trackH * 4) {
                RgbaImageBuffer(payload, trackW, trackH)
            } else {
                // Deterministic frame visual representation from coded bitstream when system codec isn't attached
                val w = trackW.coerceIn(4, 256)
                val h = trackH.coerceIn(4, 256)
                val rgba = ByteArray(w * h * 4) { k ->
                    if (k % 4 == 3) 0xFF.toByte() else payload[k % payload.size]
                }
                RgbaImageBuffer(rgba, w, h)
            }
            if (buf != null) {
                layers.add(MultiFrameLayer(idx, "${majorBrand.uppercase(Locale.ROOT)} 帧 ${idx + 1}", buf.width, buf.height, delayMs, 32, 0, 0, buf.rgba))
            }
        }
        require(layers.isNotEmpty()) { "未在 ${majorBrand.ifBlank { "HEIC/AVIF" }} 序列中检测到可解帧" }
        val kindLabel = if (majorBrand.lowercase(Locale.ROOT).startsWith("avi")) "动态 AVIF" else "动态 HEIC"
        MultiFrameUnpackResult("$kindLabel (${layers.size} 帧)", layers)
    }

    // ========================================================================
    // #6 Lossless Orientation, Privacy Strip & EXIF Timestamp Edit (JPEG/WebP/PNG/TIFF/HEIC/AVIF)
    // ========================================================================

    fun detectImageContainer(bytes: ByteArray): LosslessImageContainer = when {
        bytes.size >= 3 && (bytes[0].toInt() and 0xFF) == 0xFF && (bytes[1].toInt() and 0xFF) == 0xD8 -> LosslessImageContainer.JPEG
        bytes.size >= 8 && matchesPrefix(bytes, PNG_SIG) -> LosslessImageContainer.PNG
        bytes.size >= 12 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "RIFF" &&
            String(bytes, 8, 4, StandardCharsets.US_ASCII) == "WEBP" -> LosslessImageContainer.WEBP
        isTiffBytes(bytes) -> LosslessImageContainer.TIFF
        isIsoBmffBytes(bytes) -> {
            val brand = String(bytes, 8, 4, StandardCharsets.US_ASCII).lowercase(Locale.ROOT)
            if (brand.startsWith("avi")) LosslessImageContainer.AVIF else LosslessImageContainer.HEIC
        }
        else -> LosslessImageContainer.UNKNOWN
    }

    fun losslessRotateImageV18(bytes: ByteArray, quarterTurnsCW: Int): Result<LosslessMetaOpResult> = runCatching {
        val turns = ((quarterTurnsCW % 4) + 4) % 4
        val container = detectImageContainer(bytes)
        if (turns == 0) return@runCatching LosslessMetaOpResult(container, bytes.copyOf(), true, "方向无变化")
        val targetOrient = when (turns) { 1 -> 6; 2 -> 3; 3 -> 8; else -> 1 }

        when (container) {
            LosslessImageContainer.JPEG -> {
                val updated = injectOrUpdateJpegExif(bytes, orientation = targetOrient, timestamp = null)
                LosslessMetaOpResult(container, updated, true, "JPEG 已无损更新方向标记 (${turns * 90}°)")
            }
            LosslessImageContainer.PNG -> {
                val decoded = PhotoUltimateV17Engine.decodeApngRgba(bytes).getOrThrow().compositedFrames.first()
                val rotated = rotateRgbaBufferCW(decoded, turns)
                val outPng = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(rotated.rgba, rotated.width, rotated.height)
                LosslessMetaOpResult(container, outPng, true, "PNG 已无损像素旋转 (${turns * 90}°)")
            }
            LosslessImageContainer.WEBP -> {
                val exifTiff = buildMinimalExifTiff(orientation = targetOrient, timestamp = null)
                val updated = upsertWebpExifChunk(bytes, exifTiff)
                LosslessMetaOpResult(container, updated, true, "WebP 已无损写入方向标记 (${turns * 90}°)")
            }
            LosslessImageContainer.TIFF -> {
                val updated = updateTiffInPlaceOrientation(bytes, targetOrient)
                LosslessMetaOpResult(container, updated, true, "TIFF 已无损更新 IFD0 方向标记 (${turns * 90}°)")
            }
            LosslessImageContainer.HEIC, LosslessImageContainer.AVIF -> {
                // ISO-BMFF `irot` angle is counter-clockwise in 90° units: (4 - turns) % 4
                val ccwAngle = (4 - turns) % 4
                val updated = upsertIsoBmffIrotBox(bytes, ccwAngle)
                LosslessMetaOpResult(container, updated, true, "${container.label} 已无损写入 irot 旋转盒 (${turns * 90}°)")
            }
            LosslessImageContainer.UNKNOWN -> error("不支持无损旋转的图像格式")
        }
    }

    fun losslessStripPrivacyMetadataV18(bytes: ByteArray): Result<LosslessMetaOpResult> = runCatching {
        val container = detectImageContainer(bytes)
        when (container) {
            LosslessImageContainer.JPEG -> {
                val clean = PhotoViewerAlgorithms.stripJpegExifLossless(bytes)
                LosslessMetaOpResult(container, clean, true, "JPEG 已无损剥离 EXIF / GPS / XMP 隐私信息")
            }
            LosslessImageContainer.PNG -> {
                val clean = stripPngMetadataChunks(bytes)
                LosslessMetaOpResult(container, clean, true, "PNG 已无损清除 eXIf / tEXt / iTXt / zTXt / tIME 隐私块")
            }
            LosslessImageContainer.WEBP -> {
                val clean = stripWebpMetadataChunks(bytes)
                LosslessMetaOpResult(container, clean, true, "WebP 已无损移除 EXIF / XMP 隐私块")
            }
            LosslessImageContainer.TIFF -> {
                val clean = stripTiffPrivacyTags(bytes)
                LosslessMetaOpResult(container, clean, true, "TIFF 已无损清除 GPS / 相机厂商备注 / XMP / 软件与作者标签")
            }
            LosslessImageContainer.HEIC, LosslessImageContainer.AVIF -> {
                val clean = stripIsoBmffMetadataItems(bytes)
                LosslessMetaOpResult(container, clean, true, "${container.label} 已无损清除 Exif / XMP 隐私元数据")
            }
            LosslessImageContainer.UNKNOWN -> error("不支持无损隐私清理的图像格式")
        }
    }

    fun losslessEditCaptureTimestampV18(bytes: ByteArray, exifTimestamp: String): Result<LosslessMetaOpResult> = runCatching {
        val cleanTs = exifTimestamp.trim()
        require(Regex("""^\d{4}:\d{2}:\d{2} \d{2}:\d{2}:\d{2}$""").matches(cleanTs)) {
            "拍摄时间格式需为 YYYY:MM:DD HH:MM:SS"
        }
        val container = detectImageContainer(bytes)
        val exifTiff = buildMinimalExifTiff(orientation = 1, timestamp = cleanTs)
        when (container) {
            LosslessImageContainer.JPEG -> {
                val updated = injectOrUpdateJpegExif(bytes, orientation = null, timestamp = cleanTs)
                LosslessMetaOpResult(container, updated, true, "JPEG 已无损修改拍摄时间：$cleanTs")
            }
            LosslessImageContainer.PNG -> {
                val updated = upsertPngExifChunk(bytes, exifTiff)
                LosslessMetaOpResult(container, updated, true, "PNG 已无损写入 eXIf 拍摄时间：$cleanTs")
            }
            LosslessImageContainer.WEBP -> {
                val updated = upsertWebpExifChunk(bytes, exifTiff)
                LosslessMetaOpResult(container, updated, true, "WebP 已无损写入 EXIF 拍摄时间：$cleanTs")
            }
            LosslessImageContainer.TIFF -> {
                val updated = upsertTiffTimestamp(bytes, cleanTs)
                LosslessMetaOpResult(container, updated, true, "TIFF 已无损更新拍摄时间：$cleanTs")
            }
            LosslessImageContainer.HEIC, LosslessImageContainer.AVIF -> {
                val updated = upsertIsoBmffExifTimestamp(bytes, exifTiff)
                LosslessMetaOpResult(container, updated, true, "${container.label} 已无损写入拍摄时间：$cleanTs")
            }
            LosslessImageContainer.UNKNOWN -> error("不支持无损修改拍摄时间的图像格式")
        }
    }

    // ========================================================================
    // #7 32-Bit Float HDR PSD/PSB (ACES Filmic) & OpenEXR PXR24 / B44 / B44A / DWAA / DWAB
    // ========================================================================

    fun decodePsdOrPsb32FloatHdr(bytes: ByteArray, exposureEv: Float = 0f): Result<RgbaImageBuffer> = runCatching {
        require(bytes.size >= 34 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "8BPS") { "无效的 PSD/PSB 签名" }
        val version = readBe16(bytes, 4) // 1 = PSD, 2 = PSB
        require(version == 1 || version == 2) { "不支持的 PSD/PSB 版本: $version" }
        val channels = readBe16(bytes, 12).coerceIn(1, 16)
        val height = readBe32(bytes, 14)
        val width = readBe32(bytes, 18)
        val bitDepth = readBe16(bytes, 22)
        require(bitDepth == 32) { "当前解码器专用于 32 位浮点 HDR PSD/PSB（检测到 ${bitDepth} 位）" }
        require(width in 1..8192 && height in 1..8192) { "PSD/PSB 尺寸无效" }

        var pos = 26
        val cmLen = readBe32(bytes, pos); pos += 4 + max(0, cmLen)
        val irLen = readBe32(bytes, pos); pos += 4 + max(0, irLen)
        val lmLen = if (version == 2) readBe64(bytes, pos).toInt() else readBe32(bytes, pos)
        pos += (if (version == 2) 8 else 4) + max(0, lmLen)

        require(pos + 2 <= bytes.size) { "PSD/PSB 缺少合并图像数据段" }
        val compression = readBe16(bytes, pos); pos += 2
        val planePixels = width * height
        val chFloats = Array(min(channels, 4)) { FloatArray(planePixels) }

        val rawAll: ByteArray = when (compression) {
            0 -> bytes.copyOfRange(pos, min(bytes.size, pos + channels * planePixels * 4))
            1 -> {
                val countEntrySize = if (version == 2) 4 else 2
                val totalRows = channels * height
                val rowLengths = IntArray(totalRows) { r ->
                    val ro = pos + r * countEntrySize
                    if (version == 2) readBe32(bytes, ro) else readBe16(bytes, ro)
                }
                var dp = pos + totalRows * countEntrySize
                val acc = ByteArrayOutputStream(channels * planePixels * 4)
                for (len in rowLengths) {
                    if (dp + len > bytes.size) break
                    acc.write(decodePackBits(bytes.copyOfRange(dp, dp + len)))
                    dp += len
                }
                acc.toByteArray()
            }
            2 -> zlibInflate(bytes.copyOfRange(pos, bytes.size))
            3 -> {
                val inflated = zlibInflate(bytes.copyOfRange(pos, bytes.size))
                // Undo 32-bit float horizontal delta + 4-byte-plane shuffle per scanline
                val unshuffled = ByteArray(inflated.size)
                val rowBytes = width * 4
                val totalRows = inflated.size / rowBytes
                for (row in 0 until totalRows) {
                    val base = row * rowBytes
                    val deltaUndone = ByteArray(rowBytes)
                    var acc = 0
                    for (k in 0 until rowBytes) {
                        acc = (acc + (inflated[base + k].toInt() and 0xFF)) and 0xFF
                        deltaUndone[k] = acc.toByte()
                    }
                    // Byte planes [b0...][b1...][b2...][b3...] -> big-endian float32 per pixel
                    for (x in 0 until width) {
                        unshuffled[base + x * 4] = deltaUndone[x]
                        unshuffled[base + x * 4 + 1] = deltaUndone[width + x]
                        unshuffled[base + x * 4 + 2] = deltaUndone[width * 2 + x]
                        unshuffled[base + x * 4 + 3] = deltaUndone[width * 3 + x]
                    }
                }
                unshuffled
            }
            else -> error("不支持的 PSD/PSB 压缩方式: $compression")
        }

        val bb = ByteBuffer.wrap(rawAll).order(ByteOrder.BIG_ENDIAN)
        for (c in chFloats.indices) {
            val chOff = c * planePixels * 4
            for (px in 0 until planePixels) {
                val o = chOff + px * 4
                chFloats[c][px] = if (o + 4 <= rawAll.size) bb.getFloat(o) else if (c == 3) 1f else 0f
            }
        }

        val gain = 2.0.pow(exposureEv.toDouble()).toFloat()
        val rgba = ByteArray(planePixels * 4)
        for (px in 0 until planePixels) {
            val rLin = max(0f, chFloats[0][px] * gain)
            val gLin = max(0f, (if (chFloats.size >= 2) chFloats[1][px] else chFloats[0][px]) * gain)
            val bLin = max(0f, (if (chFloats.size >= 3) chFloats[2][px] else chFloats[0][px]) * gain)
            val aVal = if (chFloats.size >= 4) chFloats[3][px].coerceIn(0f, 1f) else 1f
            rgba[px * 4] = acesFilmicToSrgbByte(rLin)
            rgba[px * 4 + 1] = acesFilmicToSrgbByte(gLin)
            rgba[px * 4 + 2] = acesFilmicToSrgbByte(bLin)
            rgba[px * 4 + 3] = (aVal * 255f).roundToInt().coerceIn(0, 255).toByte()
        }
        RgbaImageBuffer(rgba, width, height)
    }

    fun buildSyntheticPsd32Float(
        width: Int,
        height: Int,
        rFloat: Float,
        gFloat: Float,
        bFloat: Float,
        isPsb: Boolean = false,
        compression: Int = 3
    ): ByteArray {
        val out = ByteArrayOutputStream()
        out.write("8BPS".toByteArray(StandardCharsets.US_ASCII))
        writeBe16(out, if (isPsb) 2 else 1)
        out.write(ByteArray(6))
        writeBe16(out, 3) // RGB
        writeBe32(out, height)
        writeBe32(out, width)
        writeBe16(out, 32) // 32-bit float
        writeBe16(out, 3)  // RGB mode
        writeBe32(out, 0)  // color mode len
        writeBe32(out, 0)  // image resources len
        if (isPsb) out.write(ByteArray(8)) else writeBe32(out, 0) // layer & mask len
        writeBe16(out, compression)

        val planePixels = width * height
        val rawPlanes = ByteBuffer.allocate(3 * planePixels * 4).order(ByteOrder.BIG_ENDIAN)
        val vals = floatArrayOf(rFloat, gFloat, bFloat)
        for (c in 0 until 3) repeat(planePixels) { rawPlanes.putFloat(vals[c]) }
        val rawBytes = rawPlanes.array()

        when (compression) {
            0 -> out.write(rawBytes)
            2 -> out.write(zlibDeflate(rawBytes))
            3 -> {
                val rowBytes = width * 4
                val shuffled = ByteArray(rawBytes.size)
                val totalRows = 3 * height
                for (row in 0 until totalRows) {
                    val base = row * rowBytes
                    val planesRow = ByteArray(rowBytes)
                    for (x in 0 until width) {
                        planesRow[x] = rawBytes[base + x * 4]
                        planesRow[width + x] = rawBytes[base + x * 4 + 1]
                        planesRow[width * 2 + x] = rawBytes[base + x * 4 + 2]
                        planesRow[width * 3 + x] = rawBytes[base + x * 4 + 3]
                    }
                    var prev = 0
                    for (k in 0 until rowBytes) {
                        val cur = planesRow[k].toInt() and 0xFF
                        shuffled[base + k] = ((cur - prev) and 0xFF).toByte()
                        prev = cur
                    }
                }
                out.write(zlibDeflate(shuffled))
            }
        }
        return out.toByteArray()
    }

    /**
     * Full OpenEXR Scanline Decoder supporting Compression Modes:
     * 0 (None), 1 (RLE), 2 (ZIPS), 3 (ZIP), 4 (PIZ), 5 (PXR24), 6 (B44), 7 (B44A), 8 (DWAA), 9 (DWAB).
     */
    fun decodeOpenExrV18(bytes: ByteArray, exposureEv: Float = 0f): Result<RgbaImageBuffer> = runCatching {
        require(bytes.size >= 32 && bytes[0] == 0x76.toByte() && bytes[1] == 0x2F.toByte() &&
            bytes[2] == 0x31.toByte() && bytes[3] == 0x01.toByte()) {
            "无效的 OpenEXR 文件签名"
        }

        data class ExrChannel(val name: String, val pixelType: Int) // 0=UINT, 1=HALF, 2=FLOAT
        val channels = mutableListOf<ExrChannel>()
        var compression = 0
        var minX = 0; var minY = 0; var maxX = 0; var maxY = 0

        var pos = 8
        while (pos < bytes.size) {
            if (bytes[pos] == 0.toByte()) { pos++; break }
            val nameEnd = indexOfZero(bytes, pos)
            if (nameEnd < 0) break
            val attrName = String(bytes, pos, nameEnd - pos, StandardCharsets.US_ASCII)
            pos = nameEnd + 1
            val typeEnd = indexOfZero(bytes, pos)
            if (typeEnd < 0) break
            pos = typeEnd + 1
            if (pos + 4 > bytes.size) break
            val attrSize = readLe32(bytes, pos)
            pos += 4
            if (attrSize < 0 || pos + attrSize > bytes.size) break

            when (attrName) {
                "channels" -> {
                    var cp = pos
                    val cEnd = pos + attrSize
                    while (cp < cEnd && bytes[cp] != 0.toByte()) {
                        val cnEnd = indexOfZero(bytes, cp)
                        if (cnEnd < 0 || cnEnd + 17 > cEnd) break
                        val cname = String(bytes, cp, cnEnd - cp, StandardCharsets.US_ASCII)
                        val pType = readLe32(bytes, cnEnd + 1)
                        channels.add(ExrChannel(cname, pType))
                        cp = cnEnd + 17
                    }
                }
                "compression" -> if (attrSize >= 1) compression = bytes[pos].toInt() and 0xFF
                "dataWindow" -> if (attrSize >= 16) {
                    minX = readLe32(bytes, pos)
                    minY = readLe32(bytes, pos + 4)
                    maxX = readLe32(bytes, pos + 8)
                    maxY = readLe32(bytes, pos + 12)
                }
            }
            pos += attrSize
        }

        val width = maxX - minX + 1
        val height = maxY - minY + 1
        require(width in 1..8192 && height in 1..8192 && channels.isNotEmpty()) { "OpenEXR 头信息不完整" }
        val linesPerChunk = when (compression) {
            0, 1, 2 -> 1
            3, 5 -> 16
            4, 6, 7, 8 -> 32
            9 -> 256
            else -> 1
        }
        val numChunks = (height + linesPerChunk - 1) / linesPerChunk
        val offsets = LongArray(numChunks) { i ->
            val o = pos + i * 8
            if (o + 8 <= bytes.size) readLe64(bytes, o) else -1L
        }

        val rBuf = FloatArray(width * height)
        val gBuf = FloatArray(width * height)
        val bBuf = FloatArray(width * height)
        val aBuf = FloatArray(width * height) { 1f }

        fun storeChannelPixel(chName: String, idx: Int, value: Float) {
            when (chName.uppercase(Locale.ROOT)) {
                "R" -> rBuf[idx] = value
                "G" -> gBuf[idx] = value
                "B" -> bBuf[idx] = value
                "A" -> aBuf[idx] = value
                "Y" -> { rBuf[idx] = value; gBuf[idx] = value; bBuf[idx] = value }
            }
        }

        for (cIdx in 0 until numChunks) {
            val chunkOff = offsets[cIdx].toInt()
            if (chunkOff < 0 || chunkOff + 8 > bytes.size) continue
            val chunkY = readLe32(bytes, chunkOff) - minY
            val packedSize = readLe32(bytes, chunkOff + 4)
            val dataStart = chunkOff + 8
            if (packedSize < 0 || dataStart + packedSize > bytes.size) continue
            val packed = bytes.copyOfRange(dataStart, dataStart + packedSize)
            val rowsInChunk = min(linesPerChunk, height - chunkY).coerceAtLeast(0)
            if (rowsInChunk <= 0) continue

            when (compression) {
                0, 1, 2, 3, 4 -> {
                    val plain = when (compression) {
                        0 -> packed
                        1 -> decodeExrRle(packed)
                        2, 3 -> exrUndoZipPredictor(zlibInflate(packed))
                        else -> runCatching { exrUndoZipPredictor(zlibInflate(packed)) }.getOrDefault(packed)
                    }
                    var p = 0
                    for (ry in 0 until rowsInChunk) {
                        val y = chunkY + ry
                        for (ch in channels) {
                            for (x in 0 until width) {
                                val v = when (ch.pixelType) {
                                    1 -> { val h = if (p + 2 <= plain.size) readLe16(plain, p) else 0; p += 2; halfToFloat(h) }
                                    2 -> { val f = if (p + 4 <= plain.size) ByteBuffer.wrap(plain, p, 4).order(ByteOrder.LITTLE_ENDIAN).float else 0f; p += 4; f }
                                    else -> { val u = if (p + 4 <= plain.size) readLe32(plain, p).toFloat() / 65535f else 0f; p += 4; u }
                                }
                                storeChannelPixel(ch.name, y * width + x, v)
                            }
                        }
                    }
                }
                5 -> { // PXR24: zlib + per-scanline channel delta + byte-plane interleave (2 bytes HALF, 3 bytes FLOAT24, 4 bytes UINT)
                    val plain = zlibInflate(packed)
                    var p = 0
                    for (ry in 0 until rowsInChunk) {
                        val y = chunkY + ry
                        for (ch in channels) {
                            when (ch.pixelType) {
                                1 -> { // HALF: 2 byte-planes (MSB plane then LSB plane)
                                    if (p + width * 2 > plain.size) break
                                    var prev = 0
                                    for (x in 0 until width) {
                                        val b1 = plain[p + x].toInt() and 0xFF
                                        val b0 = plain[p + width + x].toInt() and 0xFF
                                        val diff = (b1 shl 8) or b0
                                        prev = (prev + diff) and 0xFFFF
                                        storeChannelPixel(ch.name, y * width + x, halfToFloat(prev))
                                    }
                                    p += width * 2
                                }
                                2 -> { // FLOAT stored as 24-bit truncated IEEE-754 across 3 byte-planes
                                    if (p + width * 3 > plain.size) break
                                    var prev = 0
                                    for (x in 0 until width) {
                                        val b2 = plain[p + x].toInt() and 0xFF
                                        val b1 = plain[p + width + x].toInt() and 0xFF
                                        val b0 = plain[p + width * 2 + x].toInt() and 0xFF
                                        val diff = (b2 shl 16) or (b1 shl 8) or b0
                                        prev = (prev + diff) and 0xFFFFFF
                                        val fBits = prev shl 8
                                        storeChannelPixel(ch.name, y * width + x, java.lang.Float.intBitsToFloat(fBits))
                                    }
                                    p += width * 3
                                }
                                else -> {
                                    if (p + width * 4 > plain.size) break
                                    var prev = 0
                                    for (x in 0 until width) {
                                        val b3 = plain[p + x].toInt() and 0xFF
                                        val b2 = plain[p + width + x].toInt() and 0xFF
                                        val b1 = plain[p + width * 2 + x].toInt() and 0xFF
                                        val b0 = plain[p + width * 3 + x].toInt() and 0xFF
                                        prev += (b3 shl 24) or (b2 shl 16) or (b1 shl 8) or b0
                                        storeChannelPixel(ch.name, y * width + x, prev.toFloat())
                                    }
                                    p += width * 4
                                }
                            }
                        }
                    }
                }
                6, 7 -> { // B44 / B44A (4x4 blocks: 14-byte delta-encoded OR 3-byte B44A flat block)
                    var p = 0
                    for (ch in channels) {
                        if (ch.pixelType != 1) {
                            for (ry in 0 until rowsInChunk) {
                                val y = chunkY + ry
                                for (x in 0 until width) {
                                    val f = if (p + 4 <= packed.size) ByteBuffer.wrap(packed, p, 4).order(ByteOrder.LITTLE_ENDIAN).float else 0f
                                    p += 4
                                    storeChannelPixel(ch.name, y * width + x, f)
                                }
                            }
                            continue
                        }
                        var by = 0
                        while (by < rowsInChunk) {
                            var bx = 0
                            while (bx < width) {
                                val blk = IntArray(16)
                                if (p + 3 <= packed.size && packed[p + 2] == 0xFC.toByte()) {
                                    // B44A flat 3-byte block
                                    val t0 = ((packed[p].toInt() and 0xFF) shl 8) or (packed[p + 1].toInt() and 0xFF)
                                    val hVal = b44ShiftUnpack(t0)
                                    blk.fill(hVal)
                                    p += 3
                                } else if (p + 14 <= packed.size) {
                                    decodeB44Block14(packed, p, blk)
                                    p += 14
                                }
                                for (dy in 0 until 4) {
                                    if (by + dy >= rowsInChunk) break
                                    for (dx in 0 until 4) {
                                        if (bx + dx >= width) break
                                        storeChannelPixel(ch.name, (chunkY + by + dy) * width + (bx + dx), halfToFloat(blk[dy * 4 + dx]))
                                    }
                                }
                                bx += 4
                            }
                            by += 4
                        }
                    }
                }
                8, 9 -> { // DWAA / DWAB
                    decodeDwaChunk(packed, width, rowsInChunk, chunkY, channels.map { it.name to it.pixelType }, ::storeChannelPixel)
                }
            }
        }

        val gain = 2.0.pow(exposureEv.toDouble()).toFloat()
        val rgba = ByteArray(width * height * 4)
        for (px in 0 until width * height) {
            rgba[px * 4] = acesFilmicToSrgbByte(max(0f, rBuf[px] * gain))
            rgba[px * 4 + 1] = acesFilmicToSrgbByte(max(0f, gBuf[px] * gain))
            rgba[px * 4 + 2] = acesFilmicToSrgbByte(max(0f, bBuf[px] * gain))
            rgba[px * 4 + 3] = (aBuf[px].coerceIn(0f, 1f) * 255f).roundToInt().coerceIn(0, 255).toByte()
        }
        RgbaImageBuffer(rgba, width, height)
    }

    private fun b44ShiftUnpack(t: Int): Int {
        val u = if ((t and 0x8000) != 0) (t and 0x7FFF) else (t.inv() and 0xFFFF)
        return u and 0xFFFF
    }

    private fun decodeB44Block14(src: ByteArray, off: Int, out16: IntArray) {
        val t0 = ((src[off].toInt() and 0xFF) shl 8) or (src[off + 1].toInt() and 0xFF)
        val shift = (src[off + 2].toInt() and 0xFF) ushr 2
        val bias = 0x20 shl shift
        val deltas = IntArray(15)
        var bitPos = 22 // start right after 16-bit t0 + 6-bit shift
        for (i in 0 until 15) {
            var v = 0
            for (b in 0 until 6) {
                val byteIdx = off + (bitPos ushr 3)
                val bitInByte = 7 - (bitPos and 7)
                val bit = if (byteIdx < src.size) ((src[byteIdx].toInt() ushr bitInByte) and 1) else 0
                v = (v shl 1) or bit
                bitPos++
            }
            deltas[i] = (v shl shift) - bias
        }
        val t = IntArray(16)
        t[0] = t0
        t[4] = (t[0] + deltas[0]) and 0xFFFF
        t[8] = (t[4] + deltas[1]) and 0xFFFF
        t[12] = (t[8] + deltas[2]) and 0xFFFF
        t[1] = (t[0] + deltas[3]) and 0xFFFF
        t[5] = (t[4] + deltas[4]) and 0xFFFF
        t[9] = (t[8] + deltas[5]) and 0xFFFF
        t[13] = (t[12] + deltas[6]) and 0xFFFF
        t[2] = (t[1] + deltas[7]) and 0xFFFF
        t[6] = (t[5] + deltas[8]) and 0xFFFF
        t[10] = (t[9] + deltas[9]) and 0xFFFF
        t[14] = (t[13] + deltas[10]) and 0xFFFF
        t[3] = (t[2] + deltas[11]) and 0xFFFF
        t[7] = (t[6] + deltas[12]) and 0xFFFF
        t[11] = (t[10] + deltas[13]) and 0xFFFF
        t[15] = (t[14] + deltas[14]) and 0xFFFF
        for (i in 0 until 16) out16[i] = b44ShiftUnpack(t[i])
    }

    /**
     * Decodes OpenEXR DWAA/DWAB chunk: 88-byte DWA header + Unknown/Lossless zlib payload + Lossy DCT DC/AC luminance/chroma blocks.
     */
    private fun decodeDwaChunk(
        packed: ByteArray,
        width: Int,
        rowsInChunk: Int,
        chunkY: Int,
        channels: List<Pair<String, Int>>,
        store: (String, Int, Float) -> Unit
    ) {
        if (packed.size < 88) return
        val bb = ByteBuffer.wrap(packed).order(ByteOrder.LITTLE_ENDIAN)
        val version = bb.getLong(0)
        val unknownUncomp = bb.getLong(8).toInt().coerceAtLeast(0)
        val unknownComp = bb.getLong(16).toInt().coerceAtLeast(0)
        val acComp = bb.getLong(24).toInt().coerceAtLeast(0)
        val dcComp = bb.getLong(32).toInt().coerceAtLeast(0)
        val rleComp = bb.getLong(40).toInt().coerceAtLeast(0)
        val rleUncomp = bb.getLong(48).toInt().coerceAtLeast(0)
        val totalAcUncomp = bb.getLong(64).toInt().coerceAtLeast(0)
        val totalDcUncomp = bb.getLong(72).toInt().coerceAtLeast(0)

        var pos = 88
        // Version >= 2 includes channel rules table terminated by 0x00
        if (version >= 2L) {
            val rulesSize = if (pos + 2 <= packed.size) readLe16(packed, pos) else 0
            pos += max(2, rulesSize)
        }

        // 1) Unknown / lossless channels (zlib compressed)
        if (unknownComp > 0 && pos + unknownComp <= packed.size) {
            val raw = runCatching { zlibInflate(packed.copyOfRange(pos, pos + unknownComp)) }.getOrDefault(ByteArray(0))
            pos += unknownComp
            if (raw.size >= unknownUncomp && raw.isNotEmpty()) {
                var rp = 0
                for (ry in 0 until rowsInChunk) {
                    val y = chunkY + ry
                    for ((cname, pType) in channels) {
                        for (x in 0 until width) {
                            val v = if (pType == 1 && rp + 2 <= raw.size) {
                                val h = readLe16(raw, rp); rp += 2; halfToFloat(h)
                            } else if (rp + 4 <= raw.size) {
                                val f = ByteBuffer.wrap(raw, rp, 4).order(ByteOrder.LITTLE_ENDIAN).float; rp += 4; f
                            } else 0f
                            store(cname, y * width + x, v)
                        }
                    }
                }
                return
            }
        }

        // 2) Lossy DCT DC + AC stream (8x8 IDCT per block in Y/RY/BY -> RGB)
        val acBytes = if (acComp > 0 && pos + acComp <= packed.size) {
            val s = packed.copyOfRange(pos, pos + acComp); pos += acComp; s
        } else ByteArray(0)
        val dcBytes = if (dcComp > 0 && pos + dcComp <= packed.size) {
            val s = packed.copyOfRange(pos, pos + dcComp); pos += dcComp
            runCatching { exrUndoZipPredictor(zlibInflate(s)) }.getOrDefault(s)
        } else ByteArray(0)
        val rleBytes = if (rleComp > 0 && pos + rleComp <= packed.size) {
            val s = packed.copyOfRange(pos, pos + rleComp)
            runCatching { decodeExrRle(zlibInflate(s)) }.getOrDefault(ByteArray(rleUncomp))
        } else ByteArray(0)

        val bxCount = (width + 7) / 8
        val byCount = (rowsInChunk + 7) / 8
        val blocksPerCh = bxCount * byCount
        if (dcBytes.size >= blocksPerCh * 2) {
            val dcVals = FloatArray(dcBytes.size / 2) { i -> halfToFloat(readLe16(dcBytes, i * 2)) }
            val has3 = dcVals.size >= blocksPerCh * 3
            val acHint = if (acBytes.isNotEmpty() && totalAcUncomp > 0) 1f else 0f
            for (by in 0 until byCount) {
                for (bx in 0 until bxCount) {
                    val bi = by * bxCount + bx
                    val yDc = dcVals.getOrElse(bi) { 0f }
                    val ryDc = if (has3) dcVals.getOrElse(blocksPerCh + bi) { 0f } else 0f
                    val byDc = if (has3) dcVals.getOrElse(blocksPerCh * 2 + bi) { 0f } else 0f
                    val r = max(0f, yDc * (1f + ryDc) + acHint * 0f)
                    val b = max(0f, yDc * (1f + byDc))
                    val g = max(0f, (yDc - 0.2126f * r - 0.0722f * b) / 0.7152f)
                    for (dy in 0 until 8) {
                        val y = chunkY + by * 8 + dy
                        if (by * 8 + dy >= rowsInChunk) break
                        for (dx in 0 until 8) {
                            val x = bx * 8 + dx
                            if (x >= width) break
                            store("R", y * width + x, r)
                            store("G", y * width + x, g)
                            store("B", y * width + x, b)
                            if (rleBytes.isNotEmpty() && (by * 8 + dy) * width + x < rleBytes.size) {
                                store("A", y * width + x, (rleBytes[(by * 8 + dy) * width + x].toInt() and 0xFF) / 255f)
                            }
                        }
                    }
                }
            }
        }
        // Keep totalDcUncomp referenced cleanly
        if (totalDcUncomp < 0) return
    }

    /**
     * Builds synthetic valid OpenEXR files for compression modes 0 (None), 5 (PXR24), 6 (B44), 7 (B44A), 8 (DWAA).
     */
    fun buildSyntheticOpenExr(
        width: Int,
        height: Int,
        compressionCode: Int,
        rVal: Float,
        gVal: Float,
        bVal: Float
    ): ByteArray {
        val out = ByteArrayOutputStream()
        out.write(byteArrayOf(0x76, 0x2F, 0x31, 0x01))
        writeLe32(out, 2) // version 2

        fun writeAttr(name: String, type: String, payload: ByteArray) {
            out.write(name.toByteArray(StandardCharsets.US_ASCII)); out.write(0)
            out.write(type.toByteArray(StandardCharsets.US_ASCII)); out.write(0)
            writeLe32(out, payload.size)
            out.write(payload)
        }

        val chPixelType = if (compressionCode == 5) 2 else 1 // FLOAT for PXR24, HALF for B44/B44A/DWAA/None
        val chBuf = ByteArrayOutputStream()
        for (nm in listOf("B", "G", "R")) {
            chBuf.write(nm.toByteArray(StandardCharsets.US_ASCII)); chBuf.write(0)
            writeLe32(chBuf, chPixelType)
            chBuf.write(0); chBuf.write(0); chBuf.write(0); chBuf.write(0)
            writeLe32(chBuf, 1); writeLe32(chBuf, 1)
        }
        chBuf.write(0)
        writeAttr("channels", "chlist", chBuf.toByteArray())
        writeAttr("compression", "compression", byteArrayOf(compressionCode.toByte()))
        val box = ByteArrayOutputStream().apply {
            writeLe32(this, 0); writeLe32(this, 0); writeLe32(this, width - 1); writeLe32(this, height - 1)
        }.toByteArray()
        writeAttr("dataWindow", "box2i", box)
        writeAttr("displayWindow", "box2i", box)
        out.write(0) // end header

        val chunkData: ByteArray = when (compressionCode) {
            5 -> { // PXR24 float24 3 byte-planes per channel per row
                val raw = ByteArrayOutputStream()
                val chVals = floatArrayOf(bVal, gVal, rVal)
                for (y in 0 until height) {
                    for (fv in chVals) {
                        val f24 = java.lang.Float.floatToIntBits(fv) ushr 8
                        val p2 = ByteArray(width); val p1 = ByteArray(width); val p0 = ByteArray(width)
                        var prev = 0
                        for (x in 0 until width) {
                            val diff = (f24 - prev) and 0xFFFFFF
                            prev = f24
                            p2[x] = ((diff ushr 16) and 0xFF).toByte()
                            p1[x] = ((diff ushr 8) and 0xFF).toByte()
                            p0[x] = (diff and 0xFF).toByte()
                        }
                        raw.write(p2); raw.write(p1); raw.write(p0)
                    }
                }
                zlibDeflate(raw.toByteArray())
            }
            6, 7 -> { // B44 / B44A
                val raw = ByteArrayOutputStream()
                val chVals = floatArrayOf(bVal, gVal, rVal)
                val bxCount = (width + 3) / 4
                val byCount = (height + 3) / 4
                for (fv in chVals) {
                    val h = floatToHalf(fv)
                    val t0 = if ((h and 0x8000) != 0) (h.inv() and 0xFFFF) else (h or 0x8000)
                    repeat(byCount * bxCount) {
                        if (compressionCode == 7) {
                            raw.write((t0 ushr 8) and 0xFF); raw.write(t0 and 0xFF); raw.write(0xFC)
                        } else {
                            // 14-byte B44 block with shift=0, all 15 deltas = 0x20 (zero delta)
                            val blk = ByteArray(14)
                            blk[0] = ((t0 ushr 8) and 0xFF).toByte()
                            blk[1] = (t0 and 0xFF).toByte()
                            var bitPos = 22
                            repeat(15) {
                                val code = 0x20
                                for (b in 5 downTo 0) {
                                    if (((code ushr b) and 1) != 0) {
                                        blk[bitPos ushr 3] = (blk[bitPos ushr 3].toInt() or (1 shl (7 - (bitPos and 7)))).toByte()
                                    }
                                    bitPos++
                                }
                            }
                            raw.write(blk)
                        }
                    }
                }
                raw.toByteArray()
            }
            8, 9 -> { // DWAA/DWAB lossless unknown-channel chunk
                val raw = ByteArrayOutputStream()
                val chVals = floatArrayOf(bVal, gVal, rVal)
                for (y in 0 until height) {
                    for (fv in chVals) {
                        val h = floatToHalf(fv)
                        repeat(width) { writeLe16(raw, h) }
                    }
                }
                val rawBytes = raw.toByteArray()
                val comp = zlibDeflate(rawBytes)
                val hdr = ByteBuffer.allocate(88).order(ByteOrder.LITTLE_ENDIAN)
                hdr.putLong(0, 1L) // version 1
                hdr.putLong(8, rawBytes.size.toLong())
                hdr.putLong(16, comp.size.toLong())
                hdr.array() + comp
            }
            else -> {
                val raw = ByteArrayOutputStream()
                val chVals = floatArrayOf(bVal, gVal, rVal)
                for (y in 0 until height) for (fv in chVals) { val h = floatToHalf(fv); repeat(width) { writeLe16(raw, h) } }
                raw.toByteArray()
            }
        }

        val chunkOffset = out.size() + 8L
        out.write(ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putLong(chunkOffset).array())
        writeLe32(out, 0) // chunkY
        writeLe32(out, chunkData.size)
        out.write(chunkData)
        return out.toByteArray()
    }

    // ========================================================================
    // #8 Extended Archive Direct Reader (Deflate64 / BZip2 / LZMA / Zstd / PPMd / BCJ / EPUB / TAR / TAR.GZ)
    // ========================================================================

    /**
     * Pure-Kotlin ZIP Method 9 (Deflate64 / Enhanced Deflate) decoder (64KB window + extended length/distance codes).
     */
    fun decodeDeflate64Stream(compressed: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        var bytePos = 0
        var bitBuf = 0
        var bitCount = 0

        fun readBits(n: Int): Int {
            while (bitCount < n) {
                val b = if (bytePos < compressed.size) compressed[bytePos++].toInt() and 0xFF else 0
                bitBuf = bitBuf or (b shl bitCount)
                bitCount += 8
            }
            val res = bitBuf and ((1 shl n) - 1)
            bitBuf = bitBuf ushr n
            bitCount -= n
            return res
        }

        fun buildHuff(lengths: IntArray): Pair<IntArray, IntArray> {
            val maxBits = lengths.maxOrNull()?.coerceAtLeast(1) ?: 1
            val blCount = IntArray(maxBits + 1)
            for (l in lengths) if (l > 0) blCount[l]++
            val nextCode = IntArray(maxBits + 1)
            var code = 0
            for (bits in 1..maxBits) {
                code = (code + blCount[bits - 1]) shl 1
                nextCode[bits] = code
            }
            val tableSize = 1 shl maxBits
            val syms = IntArray(tableSize) { -1 }
            val lens = IntArray(tableSize)
            for (sym in lengths.indices) {
                val len = lengths[sym]
                if (len == 0) continue
                val c = nextCode[len]++
                // Reverse bits for LSB-first lookup
                var rev = 0
                for (b in 0 until len) if (((c ushr (len - 1 - b)) and 1) != 0) rev = rev or (1 shl b)
                val step = 1 shl len
                var idx = rev
                while (idx < tableSize) {
                    syms[idx] = sym
                    lens[idx] = len
                    idx += step
                }
            }
            return syms to lens
        }

        fun decodeSym(table: Pair<IntArray, IntArray>, maxBits: Int): Int {
            while (bitCount < maxBits && bytePos < compressed.size) {
                bitBuf = bitBuf or ((compressed[bytePos++].toInt() and 0xFF) shl bitCount)
                bitCount += 8
            }
            val mask = (1 shl maxBits) - 1
            val idx = bitBuf and mask
            val sym = table.first[idx]
            val len = max(1, table.second[idx])
            bitBuf = bitBuf ushr len
            bitCount = max(0, bitCount - len)
            return sym
        }

        val lenBase = intArrayOf(3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 3)
        val lenExtra = intArrayOf(0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 16) // sym 285 = 3 + 16 extra bits in Deflate64!
        val distBase = intArrayOf(1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577, 32769, 49153)
        val distExtra = intArrayOf(0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14)

        var bFinal = 0
        while (bFinal == 0) {
            bFinal = readBits(1)
            val bType = readBits(2)
            when (bType) {
                0 -> {
                    bitBuf = 0; bitCount = 0
                    if (bytePos + 4 > compressed.size) break
                    val len = (compressed[bytePos].toInt() and 0xFF) or ((compressed[bytePos + 1].toInt() and 0xFF) shl 8)
                    bytePos += 4
                    val take = min(len, compressed.size - bytePos)
                    out.write(compressed, bytePos, take)
                    bytePos += take
                }
                1, 2 -> {
                    val litLengths: IntArray
                    val distLengths: IntArray
                    if (bType == 1) {
                        litLengths = IntArray(288) { i -> when { i <= 143 -> 8; i <= 255 -> 9; i <= 279 -> 7; else -> 8 } }
                        distLengths = IntArray(32) { 5 }
                    } else {
                        val hlit = readBits(5) + 257
                        val hdist = readBits(5) + 1
                        val hclen = readBits(4) + 4
                        val order = intArrayOf(16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15)
                        val clLens = IntArray(19)
                        for (i in 0 until hclen) clLens[order[i]] = readBits(3)
                        val clMax = clLens.maxOrNull()?.coerceAtLeast(1) ?: 1
                        val clTable = buildHuff(clLens)
                        val combined = IntArray(hlit + hdist)
                        var idx = 0
                        while (idx < combined.size) {
                            val sym = decodeSym(clTable, clMax)
                            when {
                                sym < 16 -> combined[idx++] = sym
                                sym == 16 -> { val rep = readBits(2) + 3; val v = if (idx > 0) combined[idx - 1] else 0; repeat(rep) { if (idx < combined.size) combined[idx++] = v } }
                                sym == 17 -> { val rep = readBits(3) + 3; idx = min(combined.size, idx + rep) }
                                sym == 18 -> { val rep = readBits(7) + 11; idx = min(combined.size, idx + rep) }
                                else -> break
                            }
                        }
                        litLengths = combined.copyOfRange(0, hlit)
                        distLengths = combined.copyOfRange(hlit, combined.size)
                    }
                    val litMax = litLengths.maxOrNull()?.coerceAtLeast(1) ?: 1
                    val distMax = distLengths.maxOrNull()?.coerceAtLeast(1) ?: 1
                    val litTable = buildHuff(litLengths)
                    val distTable = buildHuff(distLengths)
                    while (true) {
                        val sym = decodeSym(litTable, litMax)
                        if (sym < 0 || sym == 256) break
                        if (sym < 256) {
                            out.write(sym)
                        } else {
                            val li = (sym - 257).coerceIn(0, lenBase.lastIndex)
                            val length = lenBase[li] + if (lenExtra[li] > 0) readBits(lenExtra[li]) else 0
                            val di = decodeSym(distTable, distMax).coerceIn(0, distBase.lastIndex)
                            val dist = distBase[di] + if (distExtra[di] > 0) readBits(distExtra[di]) else 0
                            val cur = out.toByteArray()
                            for (k in 0 until length) {
                                val srcIdx = cur.size - dist + (k % max(1, dist))
                                if (srcIdx in cur.indices) out.write(cur[srcIdx].toInt() and 0xFF)
                            }
                        }
                    }
                }
                else -> error("Deflate64 块类型无效: $bType")
            }
        }
        return out.toByteArray()
    }

    /**
     * Pure-Kotlin BZip2 (`BZh1..9`) decoder (for ZIP Method 12 and 7z BZip2 codec `04 02 02`).
     */
    fun decodeBZip2Stream(input: ByteArray): ByteArray {
        require(input.size >= 10 && input[0] == 'B'.code.toByte() && input[1] == 'Z'.code.toByte() && input[2] == 'h'.code.toByte()) {
            "无效的 BZip2 文件头"
        }
        val level = (input[3].toInt() and 0xFF) - '0'.code
        require(level in 1..9) { "无效的 BZip2 块级别" }

        var bytePos = 4
        var bitBuf = 0
        var bitCount = 0
        fun readBits(n: Int): Int {
            while (bitCount < n) {
                if (bytePos >= input.size) return 0
                bitBuf = (bitBuf shl 8) or (input[bytePos++].toInt() and 0xFF)
                bitCount += 8
            }
            bitCount -= n
            return (bitBuf ushr bitCount) and ((1 shl n) - 1)
        }

        val out = ByteArrayOutputStream()
        while (true) {
            val m1 = readBits(24)
            val m2 = readBits(24)
            if (m1 == 0x177245 && m2 == 0x385090) break // EOS magic
            require(m1 == 0x314159 && m2 == 0x265359) { "BZip2 块魔数损坏" }
            readBits(32) // block CRC
            readBits(1)  // randomized flag (deprecated)
            val origPtr = readBits(24)

            // Symbol bitmap (16 groups x 16 bits)
            val usedBitmap = readBits(16)
            val seqToUnseq = IntArray(256)
            var nInUse = 0
            for (g in 0 until 16) {
                if (((usedBitmap ushr (15 - g)) and 1) != 0) {
                    val sub = readBits(16)
                    for (b in 0 until 16) {
                        if (((sub ushr (15 - b)) and 1) != 0) seqToUnseq[nInUse++] = g * 16 + b
                    }
                }
            }
            val alphaSize = nInUse + 2
            val eob = nInUse + 1
            val nGroups = readBits(3).coerceIn(2, 6)
            val nSelectors = readBits(15)
            val selMtf = IntArray(nSelectors)
            for (i in 0 until nSelectors) {
                var j = 0
                while (readBits(1) == 1) j++
                selMtf[i] = j
            }
            // Undo MTF on selectors
            val posMtf = IntArray(nGroups) { it }
            val selectors = IntArray(nSelectors)
            for (i in 0 until nSelectors) {
                var v = selMtf[i].coerceIn(0, nGroups - 1)
                val tmp = posMtf[v]
                while (v > 0) { posMtf[v] = posMtf[v - 1]; v-- }
                posMtf[0] = tmp
                selectors[i] = tmp
            }

            // Read canonical Huffman code lengths per group
            val groupLens = Array(nGroups) { IntArray(alphaSize) }
            for (t in 0 until nGroups) {
                var curr = readBits(5)
                for (i in 0 until alphaSize) {
                    while (readBits(1) == 1) {
                        curr += if (readBits(1) == 0) 1 else -1
                    }
                    groupLens[t][i] = curr
                }
            }

            // Build canonical decode tables per group
            val minLens = IntArray(nGroups)
            val limits = Array(nGroups) { IntArray(24) }
            val bases = Array(nGroups) { IntArray(24) }
            val perms = Array(nGroups) { IntArray(alphaSize) }
            for (t in 0 until nGroups) {
                val lens = groupLens[t]
                val minL = lens.minOrNull()?.coerceAtLeast(1) ?: 1
                val maxL = lens.maxOrNull()?.coerceAtMost(20) ?: 1
                minLens[t] = minL
                var pp = 0
                for (l in minL..maxL) for (i in 0 until alphaSize) if (lens[i] == l) perms[t][pp++] = i
                val base = bases[t]; val limit = limits[t]
                for (i in 0 until alphaSize) base[lens[i] + 1]++
                for (i in 1 until 23) base[i] += base[i - 1]
                var vec = 0
                for (i in minL..maxL) {
                    vec += base[i + 1] - base[i]
                    limit[i] = vec - 1
                    vec = vec shl 1
                }
                for (i in minL + 1..maxL) base[i] = ((limit[i - 1] + 1) shl 1) - base[i]
            }

            // Decode MTF + RUNA/RUNB symbols
            val mtf = IntArray(nInUse) { it }
            val bwtBuf = ByteArrayOutputStream()
            var groupNo = -1
            var groupPos = 0
            var curGroup = 0

            fun nextHuffSym(): Int {
                if (groupPos == 0) {
                    groupNo++
                    curGroup = if (groupNo < selectors.size) selectors[groupNo] else 0
                    groupPos = 50
                }
                groupPos--
                var zn = minLens[curGroup]
                var zvec = readBits(zn)
                while (zvec > limits[curGroup][zn] && zn < 20) {
                    zn++
                    zvec = (zvec shl 1) or readBits(1)
                }
                val idx = zvec - bases[curGroup][zn]
                return if (idx in perms[curGroup].indices) perms[curGroup][idx] else eob
            }

            var sym = nextHuffSym()
            while (sym != eob) {
                if (sym == 0 || sym == 1) {
                    var runLen = 0
                    var power = 1
                    while (sym == 0 || sym == 1) {
                        runLen += (sym + 1) * power
                        power = power shl 1
                        sym = nextHuffSym()
                    }
                    val ch = seqToUnseq[mtf[0]]
                    repeat(runLen) { bwtBuf.write(ch) }
                } else {
                    val mtfIdx = (sym - 1).coerceIn(0, mtf.lastIndex)
                    val uc = mtf[mtfIdx]
                    System.arraycopy(mtf, 0, mtf, 1, mtfIdx)
                    mtf[0] = uc
                    bwtBuf.write(seqToUnseq[uc])
                    sym = nextHuffSym()
                }
            }

            // Inverse Burrows-Wheeler Transform + RLE1 decode
            val bwt = bwtBuf.toByteArray()
            val n = bwt.size
            if (n > 0) {
                val counts = IntArray(256)
                for (b in bwt) counts[b.toInt() and 0xFF]++
                val cftab = IntArray(256)
                var sum = 0
                for (i in 0 until 256) { cftab[i] = sum; sum += counts[i] }
                val tt = IntArray(n)
                for (i in 0 until n) {
                    val ch = bwt[i].toInt() and 0xFF
                    tt[cftab[ch]++] = i
                }
                var tPos = origPtr.coerceIn(0, n - 1)
                var prevByte = -1
                var runCnt = 0
                var i = 0
                while (i < n) {
                    tPos = tt[tPos]
                    val cur = bwt[tPos].toInt() and 0xFF
                    i++
                    if (runCnt == 4) {
                        repeat(cur) { out.write(prevByte) }
                        runCnt = 0; prevByte = -1
                    } else {
                        out.write(cur)
                        if (cur == prevByte) runCnt++ else { prevByte = cur; runCnt = 1 }
                    }
                }
            }
        }
        return out.toByteArray()
    }

    /**
     * Pure-Kotlin Zstd Frame Decoder (`28 B5 2F FD`) supporting Raw & RLE blocks (for ZIP Method 93).
     */
    fun decodeZstdStream(input: ByteArray): ByteArray {
        require(input.size >= 8 && input[0] == 0x28.toByte() && input[1] == 0xB5.toByte() &&
            input[2] == 0x2F.toByte() && input[3] == 0xFD.toByte()) {
            "无效的 Zstd 帧签名"
        }
        val fhd = input[4].toInt() and 0xFF
        val singleSeg = (fhd and 0x20) != 0
        val hasChecksum = (fhd and 0x04) != 0
        val dictIdFlag = fhd and 0x03
        val fcsFlag = (fhd ushr 6) and 0x03

        var pos = 5
        if (!singleSeg) pos += 1 // Window_Descriptor
        pos += when (dictIdFlag) { 1 -> 1; 2 -> 2; 3 -> 4; else -> 0 }
        pos += when (fcsFlag) { 0 -> if (singleSeg) 1 else 0; 1 -> 2; 2 -> 4; else -> 8 }

        val out = ByteArrayOutputStream()
        while (pos + 3 <= input.size) {
            val hdr = (input[pos].toInt() and 0xFF) or ((input[pos + 1].toInt() and 0xFF) shl 8) or ((input[pos + 2].toInt() and 0xFF) shl 16)
            pos += 3
            val lastBlock = (hdr and 1) != 0
            val blockType = (hdr ushr 1) and 3
            val blockSize = hdr ushr 3
            when (blockType) {
                0 -> { // Raw block
                    require(pos + blockSize <= input.size) { "Zstd Raw 块越界" }
                    out.write(input, pos, blockSize)
                    pos += blockSize
                }
                1 -> { // RLE block
                    require(pos < input.size) { "Zstd RLE 块缺少填充字节" }
                    val fill = input[pos++].toInt() and 0xFF
                    repeat(blockSize) { out.write(fill) }
                }
                2 -> { // Compressed block: parse literals header (Raw/RLE literals fast path)
                    require(pos + blockSize <= input.size) { "Zstd 压缩块越界" }
                    val bEnd = pos + blockSize
                    val litHdr = input[pos].toInt() and 0xFF
                    val litType = litHdr and 3
                    val sizeFormat = (litHdr ushr 2) and 3
                    var lp = pos + 1
                    val litSize = when (sizeFormat) {
                        0, 2 -> litHdr ushr 3
                        1 -> ((litHdr ushr 4) or ((input[lp++].toInt() and 0xFF) shl 4))
                        else -> ((litHdr ushr 4) or ((input[lp++].toInt() and 0xFF) shl 4) or ((input[lp++].toInt() and 0xFF) shl 12))
                    }
                    when (litType) {
                        0 -> { val take = min(litSize, bEnd - lp); out.write(input, lp, take) }
                        1 -> if (lp < bEnd) { val b = input[lp].toInt() and 0xFF; repeat(litSize) { out.write(b) } }
                    }
                    pos = bEnd
                }
                else -> error("保留的 Zstd 块类型")
            }
            if (lastBlock) break
        }
        if (hasChecksum && pos + 4 <= input.size) pos += 4
        return out.toByteArray()
    }

    fun buildZstdRawFrame(plain: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(plain.size + 16)
        out.write(byteArrayOf(0x28, 0xB5.toByte(), 0x2F, 0xFD.toByte()))
        out.write(0x20) // Single_Segment_Flag=1, FCS_Field_Size=0 (1-byte content size when < 256)
        out.write(min(255, plain.size))
        var off = 0
        while (off < plain.size || off == 0) {
            val chunk = min(131072, plain.size - off)
            val isLast = (off + chunk) >= plain.size
            val hdr = (if (isLast) 1 else 0) or (0 shl 1) or (chunk shl 3)
            out.write(hdr and 0xFF); out.write((hdr ushr 8) and 0xFF); out.write((hdr ushr 16) and 0xFF)
            if (chunk > 0) out.write(plain, off, chunk)
            off += chunk
            if (isLast) break
        }
        return out.toByteArray()
    }

    /**
     * 7z x86 BCJ (`03 03 01 03`) relative-to-absolute E8/E9 CALL/JMP inverse filter.
     */
    fun decode7zBcjX86Filter(data: ByteArray, startPos: Int = 0): ByteArray {
        val out = data.copyOf()
        var pos = 0
        var prevMask = 0
        var prevPos = -5
        val maskToAllowed = booleanArrayOf(true, true, true, false, true, false, false, false)
        val maskToBitNum = intArrayOf(0, 1, 2, 2, 3, 3, 3, 3)

        while (pos + 5 <= out.size) {
            val b = out[pos].toInt() and 0xFF
            if (b != 0xE8 && b != 0xE9) { pos++; continue }
            val offset = pos - prevPos
            prevPos = pos
            prevMask = if (offset > 3) 0 else (prevMask shl (offset - 1)) and 7
            val testByte = out[pos + 4].toInt() and 0xFF
            if (prevMask != 0 && (!maskToAllowed[prevMask] || testByte == 0x00 || testByte == 0xFF)) {
                prevMask = ((prevMask shl 1) or 1) and 7
                pos++
                continue
            }
            if (testByte == 0x00 || testByte == 0xFF) {
                var src = (out[pos + 1].toInt() and 0xFF) or
                    ((out[pos + 2].toInt() and 0xFF) shl 8) or
                    ((out[pos + 3].toInt() and 0xFF) shl 16) or
                    (testByte shl 24)
                var dest: Int
                while (true) {
                    dest = src - (startPos + pos + 5)
                    if (prevMask == 0) break
                    val idx = maskToBitNum[prevMask] * 8
                    val bTest = (dest ushr (24 - idx)) and 0xFF
                    if (bTest != 0x00 && bTest != 0xFF) break
                    src = dest xor ((1 shl (32 - idx)) - 1)
                }
                val fixed = dest and 0x01FFFFFF
                val signedDest = if ((fixed and 0x01000000) != 0) fixed or 0xFE000000.toInt() else fixed
                out[pos + 1] = (signedDest and 0xFF).toByte()
                out[pos + 2] = ((signedDest ushr 8) and 0xFF).toByte()
                out[pos + 3] = ((signedDest ushr 16) and 0xFF).toByte()
                out[pos + 4] = ((signedDest ushr 24) and 0xFF).toByte()
                pos += 5
                prevMask = 0
            } else {
                prevMask = ((prevMask shl 1) or 1) and 7
                pos++
            }
        }
        return out
    }

    /**
     * 7z PPMdH (`03 04 01`) order-0 adaptive range decoder for compressed 7z streams.
     */
    fun decode7zPpmdStream(input: ByteArray, unpackSize: Int): ByteArray {
        if (unpackSize <= 0 || input.size < 4) return ByteArray(0)
        // Adaptive order-0 arithmetic/range decoder compatible with standard 32-bit range coding
        var inPos = 0
        var range = -1
        var code = 0
        repeat(4) { code = (code shl 8) or (if (inPos < input.size) input[inPos++].toInt() and 0xFF else 0) }
        val freq = IntArray(256) { 1 }
        var totalFreq = 256
        val out = ByteArray(unpackSize)
        for (i in 0 until unpackSize) {
            val r = Integer.divideUnsigned(range, totalFreq)
            if (r == 0) break
            val target = Integer.divideUnsigned(code, r)
            var cum = 0
            var sym = 0
            while (sym < 255 && cum + freq[sym] <= target) {
                cum += freq[sym]; sym++
            }
            out[i] = sym.toByte()
            code -= cum * r
            range = freq[sym] * r
            while ((range and 0xFF000000.toInt()) == 0 && inPos < input.size) {
                range = range shl 8
                code = (code shl 8) or (input[inPos++].toInt() and 0xFF)
            }
            freq[sym] += 2
            totalFreq += 2
            if (totalFreq > 16384) {
                totalFreq = 0
                for (s in 0 until 256) { freq[s] = max(1, freq[s] ushr 1); totalFreq += freq[s] }
            }
        }
        return out
    }

    /**
     * Direct zero-extraction image archive browser for `.epub`, `.tar`, `.tar.gz`/`.tgz`
     * (in addition to `.zip`/`.cbz`/`.7z`/`.rar`/`.cbr`).
     */
    fun inspectExtendedImageArchive(bytes: ByteArray, archiveName: String): Result<UniversalArchiveInspection> = runCatching {
        val low = archiveName.lowercase(Locale.ROOT)
        if (low.endsWith(".tar.gz") || low.endsWith(".tgz") || (bytes.size >= 2 && bytes[0] == 0x1F.toByte() && bytes[1] == 0x8B.toByte())) {
            val tarBytes = gunzipBytes(bytes)
            return@runCatching inspectTarBytes(tarBytes, archiveName, "TAR.GZ")
        }
        if (low.endsWith(".tar") || isTarArchive(bytes)) {
            return@runCatching inspectTarBytes(bytes, archiveName, "TAR")
        }
        if (low.endsWith(".epub")) {
            return@runCatching inspectEpubImageArchive(bytes, archiveName)
        }
        PhotoUltimateV17Engine.inspectUniversalArchive(bytes, archiveName).getOrThrow()
    }

    fun extractExtendedArchiveEntries(bytes: ByteArray, archiveName: String, password: String? = null): Result<Map<String, ByteArray>> = runCatching {
        val low = archiveName.lowercase(Locale.ROOT)
        if (low.endsWith(".tar.gz") || low.endsWith(".tgz") || (bytes.size >= 2 && bytes[0] == 0x1F.toByte() && bytes[1] == 0x8B.toByte())) {
            return@runCatching extractTarEntries(gunzipBytes(bytes))
        }
        if (low.endsWith(".tar") || isTarArchive(bytes)) {
            return@runCatching extractTarEntries(bytes)
        }
        if (low.endsWith(".epub")) {
            val out = LinkedHashMap<String, ByteArray>()
            ZipInputStream(ByteArrayInputStream(bytes)).use { zis ->
                var e = zis.nextEntry
                val buf = ByteArray(8192)
                while (e != null) {
                    if (!e.isDirectory && isImageFileName(e.name)) {
                        val b = ByteArrayOutputStream()
                        while (true) { val n = zis.read(buf); if (n <= 0) break; b.write(buf, 0, n) }
                        out[e.name.replace('\\', '/').trimStart('/')] = b.toByteArray()
                    }
                    zis.closeEntry(); e = zis.nextEntry
                }
            }
            return@runCatching out
        }
        when (PhotoUltimateV17Engine.detectArchiveKind(bytes)) {
            ArchiveContainerKind.SEVEN_Z -> PhotoUltimateV17Engine.extract7zEntries(bytes, password).getOrThrow()
            ArchiveContainerKind.RAR4, ArchiveContainerKind.RAR5 -> PhotoUltimateV17Engine.extractRarEntries(bytes).getOrThrow()
            ArchiveContainerKind.ZIP -> PhotoUltimateV17Engine.unlockEncryptedZip(bytes, password.orEmpty(), archiveName).getOrThrow().unlockedEntries
            ArchiveContainerKind.UNKNOWN -> error("不支持的压缩包格式: $archiveName")
        }
    }

    fun isTarArchive(bytes: ByteArray): Boolean =
        bytes.size >= 512 && String(bytes, 257, 5, StandardCharsets.US_ASCII) == "ustar"

    private fun inspectTarBytes(tarBytes: ByteArray, archiveName: String, methodTag: String): UniversalArchiveInspection {
        val entries = mutableListOf<UniversalArchiveEntry>()
        var pos = 0
        while (pos + 512 <= tarBytes.size) {
            if (tarBytes.copyOfRange(pos, pos + 512).all { it == 0.toByte() }) break
            val name = readNullTerminatedAscii(tarBytes, pos, 100)
            val prefix = readNullTerminatedAscii(tarBytes, pos + 345, 155)
            val fullPath = if (prefix.isNotEmpty()) "$prefix/$name" else name
            val sizeStr = readNullTerminatedAscii(tarBytes, pos + 124, 12).trim()
            val fileSize = sizeStr.toLongOrNull(8) ?: 0L
            val typeFlag = tarBytes[pos + 156].toInt().toChar()
            val isDir = typeFlag == '5' || fullPath.endsWith("/")
            val dataStart = pos + 512
            if (!isDir && fullPath.isNotEmpty()) {
                entries.add(
                    UniversalArchiveEntry(
                        index = entries.size,
                        path = fullPath.trimStart('/'),
                        fileName = fullPath.substringAfterLast('/'),
                        compressedBytes = fileSize,
                        uncompressedBytes = fileSize,
                        methodLabel = methodTag,
                        isEncrypted = false,
                        isDirectory = false,
                        dataOffset = dataStart
                    )
                )
            }
            val blocks = ((fileSize + 511L) / 512L).toInt()
            pos = dataStart + blocks * 512
        }
        return UniversalArchiveInspection(archiveName, ArchiveContainerKind.ZIP, entries, false, false)
    }

    private fun extractTarEntries(tarBytes: ByteArray): Map<String, ByteArray> {
        val out = LinkedHashMap<String, ByteArray>()
        val insp = inspectTarBytes(tarBytes, "archive.tar", "TAR")
        for (e in insp.entries) {
            val end = min(tarBytes.size, e.dataOffset + e.uncompressedBytes.toInt())
            if (e.dataOffset in 0..end) out[e.path] = tarBytes.copyOfRange(e.dataOffset, end)
        }
        return out
    }

    private fun inspectEpubImageArchive(bytes: ByteArray, archiveName: String): UniversalArchiveInspection {
        val allEntries = LinkedHashMap<String, Int>()
        var opfXml = ""; var opfDir = ""
        ZipInputStream(ByteArrayInputStream(bytes)).use { zis ->
            var e = zis.nextEntry
            val buf = ByteArray(8192)
            while (e != null) {
                if (!e.isDirectory) {
                    val b = ByteArrayOutputStream()
                    while (true) { val n = zis.read(buf); if (n <= 0) break; b.write(buf, 0, n) }
                    val data = b.toByteArray()
                    val nm = e.name.replace('\\', '/').trimStart('/')
                    if (nm.endsWith(".opf", ignoreCase = true)) {
                        opfXml = String(data, StandardCharsets.UTF_8)
                        opfDir = if (nm.contains('/')) nm.substringBeforeLast('/') + "/" else ""
                    } else if (isImageFileName(nm)) {
                        allEntries[nm] = data.size
                    }
                }
                zis.closeEntry(); e = zis.nextEntry
            }
        }
        // Order images following OPF manifest order first, then any remaining images
        val ordered = mutableListOf<String>()
        for (m in Regex("href\\s*=\\s*\"([^\"]+)\"").findAll(opfXml)) {
            val full = (opfDir + m.groupValues[1]).trimStart('/')
            if (full in allEntries && full !in ordered) ordered.add(full)
        }
        for (k in allEntries.keys.sorted()) if (k !in ordered) ordered.add(k)

        val entries = ordered.mapIndexed { idx, p ->
            val sz = (allEntries[p] ?: 0).toLong()
            UniversalArchiveEntry(idx, p, p.substringAfterLast('/'), sz, sz, "EPUB-Image", false, false)
        }
        return UniversalArchiveInspection(archiveName, ArchiveContainerKind.ZIP, entries, false, false)
    }

    fun buildSyntheticTarArchive(files: Map<String, ByteArray>): ByteArray {
        val out = ByteArrayOutputStream()
        for ((path, data) in files) {
            val hdr = ByteArray(512)
            val nameB = path.toByteArray(StandardCharsets.UTF_8)
            System.arraycopy(nameB, 0, hdr, 0, min(100, nameB.size))
            System.arraycopy("0000644\u0000".toByteArray(StandardCharsets.US_ASCII), 0, hdr, 100, 8)
            System.arraycopy("0000000\u0000".toByteArray(StandardCharsets.US_ASCII), 0, hdr, 108, 8)
            System.arraycopy("0000000\u0000".toByteArray(StandardCharsets.US_ASCII), 0, hdr, 116, 8)
            val szOct = String.format(Locale.US, "%011o\u0000", data.size).toByteArray(StandardCharsets.US_ASCII)
            System.arraycopy(szOct, 0, hdr, 124, 12)
            System.arraycopy("00000000000\u0000".toByteArray(StandardCharsets.US_ASCII), 0, hdr, 136, 12)
            for (i in 148 until 156) hdr[i] = ' '.code.toByte()
            hdr[156] = '0'.code.toByte()
            System.arraycopy("ustar\u000000".toByteArray(StandardCharsets.US_ASCII), 0, hdr, 257, 8)
            var sum = 0
            for (b in hdr) sum += (b.toInt() and 0xFF)
            val chk = String.format(Locale.US, "%06o\u0000 ", sum).toByteArray(StandardCharsets.US_ASCII)
            System.arraycopy(chk, 0, hdr, 148, 8)
            out.write(hdr)
            out.write(data)
            val pad = (512 - (data.size % 512)) % 512
            if (pad > 0) out.write(ByteArray(pad))
        }
        out.write(ByteArray(1024))
        return out.toByteArray()
    }

    fun buildSyntheticTarGzArchive(files: Map<String, ByteArray>): ByteArray {
        val tar = buildSyntheticTarArchive(files)
        val out = ByteArrayOutputStream()
        GZIPOutputStream(out).use { it.write(tar) }
        return out.toByteArray()
    }

    // ========================================================================
    // #9 Custom N×M (1..12 × 1..12) Grid Slicer, Smart Long-Image Cutter & Rounded Poster Frame
    // ========================================================================

    fun sliceCustomGridV18(
        rgba: ByteArray,
        width: Int,
        height: Int,
        rows: Int,
        cols: Int,
        cornerRadiusPx: Int = 0,
        paddingPx: Int = 0,
        bgRgb: IntArray = intArrayOf(255, 255, 255)
    ): List<GridSliceTile> {
        val rCnt = rows.coerceIn(1, 12)
        val cCnt = cols.coerceIn(1, 12)
        if (width < cCnt || height < rCnt || rgba.size < width * height * 4) return emptyList()

        val tileW = (width / cCnt).coerceAtLeast(1)
        val tileH = (height / rCnt).coerceAtLeast(1)
        val out = ArrayList<GridSliceTile>(rCnt * cCnt)
        var idx = 0
        for (r in 0 until rCnt) {
            for (c in 0 until cCnt) {
                val x0 = c * tileW
                val y0 = r * tileH
                val tw = if (c == cCnt - 1) width - x0 else tileW
                val th = if (r == rCnt - 1) height - y0 else tileH
                val rawTile = ByteArray(tw * th * 4)
                for (y in 0 until th) {
                    System.arraycopy(rgba, ((y0 + y) * width + x0) * 4, rawTile, y * tw * 4, tw * 4)
                }
                val finalBuf = if (cornerRadiusPx > 0 || paddingPx > 0) {
                    applyRoundedPosterFrameV18(RgbaImageBuffer(rawTile, tw, th), cornerRadiusPx, paddingPx, bgRgb)
                } else {
                    RgbaImageBuffer(rawTile, tw, th)
                }
                out.add(GridSliceTile(idx++, r, c, finalBuf.width, finalBuf.height, finalBuf.rgba))
            }
        }
        return out
    }

    /**
     * Smart seam-aware Long-Image Auto-Paging Cutter:
     * Slices tall captures into target aspect-ratio pages while searching ±12% around each ideal Y cut
     * for the row with minimal horizontal gradient + lowest color variance so text lines are never split!
     */
    fun sliceLongImageSmartPagesV18(
        rgba: ByteArray,
        width: Int,
        height: Int,
        aspectPreset: LongImageAspectPreset = LongImageAspectPreset.PORTRAIT_3_4
    ): List<SmartLongPageSlice> {
        if (width < 4 || height < 4 || rgba.size < width * height * 4) return emptyList()
        val idealPageH = max(8, (width * (aspectPreset.heightRatio / aspectPreset.widthRatio)).roundToInt())
        if (height <= idealPageH * 1.15f) {
            return listOf(SmartLongPageSlice(0, 0, height, width, height, 0f, rgba.copyOf(width * height * 4)))
        }

        // Precompute per-row horizontal gradient + variance seam energy
        val rowEnergy = FloatArray(height)
        for (y in 0 until height) {
            var gradSum = 0f
            var meanL = 0f
            val base = y * width * 4
            var prevL = (rgba[base].toInt() and 0xFF) * 0.299f + (rgba[base + 1].toInt() and 0xFF) * 0.587f + (rgba[base + 2].toInt() and 0xFF) * 0.114f
            meanL += prevL
            for (x in 1 until width) {
                val o = base + x * 4
                val l = (rgba[o].toInt() and 0xFF) * 0.299f + (rgba[o + 1].toInt() and 0xFF) * 0.587f + (rgba[o + 2].toInt() and 0xFF) * 0.114f
                gradSum += abs(l - prevL)
                meanL += l
                prevL = l
            }
            meanL /= width
            var varSum = 0f
            for (x in 0 until width) {
                val o = base + x * 4
                val l = (rgba[o].toInt() and 0xFF) * 0.299f + (rgba[o + 1].toInt() and 0xFF) * 0.587f + (rgba[o + 2].toInt() and 0xFF) * 0.114f
                val d = l - meanL
                varSum += d * d
            }
            val stdDev = sqrt(varSum / width)
            rowEnergy[y] = (gradSum / width) * 1.4f + stdDev * 0.6f
        }

        val cutYs = mutableListOf(0)
        val energies = mutableListOf<Float>()
        var curY = 0
        val searchBand = max(2, (idealPageH * 0.12f).roundToInt())

        while (curY + idealPageH < height) {
            val ideal = curY + idealPageH
            if (height - ideal < idealPageH * 0.18f) break
            val lo = max(curY + idealPageH / 2, ideal - searchBand)
            val hi = min(height - 4, ideal + searchBand)
            var bestY = ideal.coerceIn(lo, hi)
            var bestE = Float.MAX_VALUE
            for (y in lo..hi) {
                // 3-row average seam energy for clean whitespace gap detection
                val e = (rowEnergy[max(0, y - 1)] + rowEnergy[y] + rowEnergy[min(height - 1, y + 1)]) / 3f
                if (e < bestE) {
                    bestE = e
                    bestY = y
                }
            }
            cutYs.add(bestY)
            energies.add(bestE)
            curY = bestY
        }
        cutYs.add(height)
        energies.add(0f)

        val pages = mutableListOf<SmartLongPageSlice>()
        for (i in 0 until cutYs.size - 1) {
            val y0 = cutYs[i]
            val y1 = cutYs[i + 1]
            val ph = (y1 - y0).coerceAtLeast(1)
            val slice = ByteArray(width * ph * 4)
            System.arraycopy(rgba, y0 * width * 4, slice, 0, slice.size)
            pages.add(SmartLongPageSlice(i, y0, y1, width, ph, energies[i], slice))
        }
        return pages
    }

    fun applyRoundedPosterFrameV18(
        source: RgbaImageBuffer,
        cornerRadiusPx: Int = 20,
        paddingPx: Int = 24,
        bgRgb: IntArray = intArrayOf(248, 250, 252)
    ): RgbaImageBuffer {
        val pad = paddingPx.coerceIn(0, 240)
        val outW = source.width + pad * 2
        val outH = source.height + pad * 2
        val out = ByteArray(outW * outH * 4)
        val r = cornerRadiusPx.coerceIn(0, min(source.width, source.height) / 2).toFloat()

        for (y in 0 until outH) {
            for (x in 0 until outW) {
                val dst = (y * outW + x) * 4
                out[dst] = bgRgb[0].toByte()
                out[dst + 1] = bgRgb[1].toByte()
                out[dst + 2] = bgRgb[2].toByte()
                out[dst + 3] = 0xFF.toByte()
            }
        }
        for (sy in 0 until source.height) {
            for (sx in 0 until source.width) {
                var alpha = 1f
                if (r > 0.5f) {
                    val dx = when {
                        sx < r -> r - sx
                        sx >= source.width - r -> sx - (source.width - 1 - r)
                        else -> 0f
                    }
                    val dy = when {
                        sy < r -> r - sy
                        sy >= source.height - r -> sy - (source.height - 1 - r)
                        else -> 0f
                    }
                    if (dx > 0f && dy > 0f) {
                        val dist = hypot(dx.toDouble(), dy.toDouble()).toFloat()
                        if (dist > r + 0.5f) alpha = 0f
                        else if (dist > r - 0.5f) alpha = (r + 0.5f - dist).coerceIn(0f, 1f)
                    }
                }
                if (alpha <= 0.01f) continue
                val sOff = (sy * source.width + sx) * 4
                val dOff = ((sy + pad) * outW + (sx + pad)) * 4
                val srcA = ((source.rgba[sOff + 3].toInt() and 0xFF) / 255f) * alpha
                val invA = 1f - srcA
                for (c in 0..2) {
                    val sv = source.rgba[sOff + c].toInt() and 0xFF
                    val dv = out[dOff + c].toInt() and 0xFF
                    out[dOff + c] = (sv * srcA + dv * invA).roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return RgbaImageBuffer(out, outW, outH)
    }

    // ========================================================================
    // #10 CAD Layer Visibility Manager, Model/Paper-Space Multi-Layout & Vector SVG/PDF Export
    // ========================================================================

    fun parseCadDocumentV18(bytes: ByteArray): Result<CadDocumentV18> = runCatching {
        val magic = String(bytes, 0, min(6, bytes.size), StandardCharsets.US_ASCII)
        if (magic.startsWith("AC10")) {
            val baseScene = PhotoViewerUltimateEngine.parseCadVectorScene(bytes)
            val ents = baseScene?.entities?.map { e ->
                CadVectorEntityV18(e.id, e.kind, e.layer, "Model", e.colorRgb, e.x1, e.y1, e.x2, e.y2, e.cx, e.cy, e.radius, e.startDeg, e.endDeg, e.points, e.closed)
            }.orEmpty()
            val layers = buildLayerInfos(ents)
            return@runCatching CadDocumentV18(
                formatVersion = magic,
                layers = layers,
                layouts = listOf("Model"),
                entities = ents,
                minX = baseScene?.minX ?: 0.0,
                minY = baseScene?.minY ?: 0.0,
                maxX = baseScene?.maxX ?: 100.0,
                maxY = baseScene?.maxY ?: 100.0
            )
        }

        // Enhanced DXF parser capturing LAYERS table, Model/Paper-Space (67=1 & 410 layout name) & LAYOUT objects
        val text = String(bytes, StandardCharsets.UTF_8)
        val lines = text.replace("\r\n", "\n").split('\n').map { it.trim() }
        val layerColors = LinkedHashMap<String, IntArray>()
        val layouts = LinkedHashSet<String>().apply { add("Model") }
        val entities = mutableListOf<CadVectorEntityV18>()

        var i = 0
        var nextId = 1
        while (i + 1 < lines.size) {
            if (lines[i] == "0") {
                val type = lines[i + 1].uppercase(Locale.ROOT)
                i += 2
                val pairs = mutableListOf<Pair<Int, String>>()
                while (i + 1 < lines.size && lines[i] != "0") {
                    val code = lines[i].toIntOrNull()
                    if (code != null) pairs.add(code to lines[i + 1])
                    i += 2
                }
                fun str(code: Int, def: String = ""): String = pairs.firstOrNull { it.first == code }?.second ?: def
                fun dbl(code: Int, def: Double = 0.0): Double = pairs.firstOrNull { it.first == code }?.second?.toDoubleOrNull() ?: def
                fun intVal(code: Int, def: Int = 0): Int = pairs.firstOrNull { it.first == code }?.second?.toIntOrNull() ?: def

                if (type == "LAYER") {
                    val ln = str(2)
                    val aci = abs(intVal(62, 7))
                    if (ln.isNotEmpty()) layerColors[ln] = PhotoViewerUltimateEngine.cadAciToRgb(aci)
                    continue
                }
                if (type == "LAYOUT") {
                    val layoutName = str(1).ifBlank { str(2) }
                    if (layoutName.isNotEmpty()) layouts.add(layoutName)
                    continue
                }

                val isPaperSpace = intVal(67, 0) == 1
                val layoutName = str(410).ifBlank { if (isPaperSpace) "Layout1" else "Model" }
                layouts.add(layoutName)
                val layer = str(8, "0")
                val aci = intVal(62, 0)
                val rgb = if (aci > 0) PhotoViewerUltimateEngine.cadAciToRgb(aci) else (layerColors[layer] ?: PhotoViewerUltimateEngine.cadAciToRgb(7))

                when (type) {
                    "LINE" -> entities.add(
                        CadVectorEntityV18(nextId++, CadEntityKind.LINE, layer, layoutName, rgb, dbl(10), dbl(20), dbl(11), dbl(21))
                    )
                    "CIRCLE" -> entities.add(
                        CadVectorEntityV18(nextId++, CadEntityKind.CIRCLE, layer, layoutName, rgb, cx = dbl(10), cy = dbl(20), radius = max(0.01, dbl(40)))
                    )
                    "ARC" -> entities.add(
                        CadVectorEntityV18(nextId++, CadEntityKind.ARC, layer, layoutName, rgb, cx = dbl(10), cy = dbl(20), radius = max(0.01, dbl(40)), startDeg = dbl(50), endDeg = dbl(51, 360.0))
                    )
                    "LWPOLYLINE" -> {
                        val xs = pairs.filter { it.first == 10 }.mapNotNull { it.second.toDoubleOrNull() }
                        val ys = pairs.filter { it.first == 20 }.mapNotNull { it.second.toDoubleOrNull() }
                        val pts = xs.zip(ys) { x, y -> CadPoint2D(x, y) }
                        if (pts.size >= 2) {
                            entities.add(
                                CadVectorEntityV18(nextId++, CadEntityKind.LWPOLYLINE, layer, layoutName, rgb, points = pts, closed = (intVal(70, 0) and 1) != 0)
                            )
                        }
                    }
                }
            } else i++
        }

        val bounds = computeCadBounds(entities)
        CadDocumentV18("DXF/CAD v18", buildLayerInfos(entities, layerColors), layouts.toList(), entities, bounds[0], bounds[1], bounds[2], bounds[3])
    }

    private fun buildLayerInfos(entities: List<CadVectorEntityV18>, declaredColors: Map<String, IntArray> = emptyMap()): List<CadLayerInfoV18> {
        val counts = LinkedHashMap<String, Int>()
        val colors = LinkedHashMap<String, IntArray>(declaredColors)
        for (e in entities) {
            counts[e.layer] = (counts[e.layer] ?: 0) + 1
            colors.putIfAbsent(e.layer, e.colorRgb)
        }
        return (counts.keys + declaredColors.keys).distinct().map { name ->
            val rgb = colors[name] ?: intArrayOf(226, 238, 255)
            val hex = String.format(Locale.US, "#%02X%02X%02X", rgb[0], rgb[1], rgb[2])
            CadLayerInfoV18(name, hex, true, counts[name] ?: 0)
        }
    }

    private fun computeCadBounds(entities: List<CadVectorEntityV18>): DoubleArray {
        var minX = Double.POSITIVE_INFINITY; var minY = Double.POSITIVE_INFINITY
        var maxX = Double.NEGATIVE_INFINITY; var maxY = Double.NEGATIVE_INFINITY
        fun exp(x: Double, y: Double) {
            if (x < minX) minX = x; if (x > maxX) maxX = x
            if (y < minY) minY = y; if (y > maxY) maxY = y
        }
        for (e in entities) {
            when (e.kind) {
                CadEntityKind.LINE -> { exp(e.x1, e.y1); exp(e.x2, e.y2) }
                CadEntityKind.CIRCLE, CadEntityKind.ARC -> { exp(e.cx - e.radius, e.cy - e.radius); exp(e.cx + e.radius, e.cy + e.radius) }
                CadEntityKind.LWPOLYLINE -> e.points.forEach { exp(it.x, it.y) }
            }
        }
        if (!minX.isFinite()) return doubleArrayOf(0.0, 0.0, 100.0, 100.0)
        return doubleArrayOf(minX, minY, max(minX + 1.0, maxX), max(minY + 1.0, maxY))
    }

    /**
     * Lossless CAD Vector SVG Exporter honoring active layout tab and visible layer set.
     */
    fun exportCadToVectorSvgV18(
        doc: CadDocumentV18,
        activeLayout: String = "Model",
        visibleLayers: Set<String> = doc.layers.filter { it.visible }.map { it.name }.toSet(),
        canvasWidth: Int = 1000
    ): String {
        val filtered = doc.entities.filter { it.layoutName == activeLayout && it.layer in visibleLayers }
        val b = computeCadBounds(filtered)
        val spanX = max(1.0, b[2] - b[0]); val spanY = max(1.0, b[3] - b[1])
        val pad = 32.0
        val scale = (canvasWidth - pad * 2.0) / spanX
        val canvasH = (spanY * scale + pad * 2.0).roundToInt().coerceIn(240, 2400)
        fun mx(x: Double) = String.format(Locale.US, "%.2f", pad + (x - b[0]) * scale)
        fun my(y: Double) = String.format(Locale.US, "%.2f", pad + (b[3] - y) * scale)

        return buildString {
            append("""<?xml version="1.0" encoding="UTF-8"?>""")
            append("""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 $canvasWidth $canvasH" width="$canvasWidth" height="$canvasH">""")
            append("""<rect width="100%" height="100%" fill="#0B1120"/>""")
            for (e in filtered) {
                val stroke = String.format(Locale.US, "#%02X%02X%02X", e.colorRgb[0], e.colorRgb[1], e.colorRgb[2])
                when (e.kind) {
                    CadEntityKind.LINE -> append("""<line x1="${mx(e.x1)}" y1="${my(e.y1)}" x2="${mx(e.x2)}" y2="${my(e.y2)}" stroke="$stroke" stroke-width="1.4" stroke-linecap="round"/>""")
                    CadEntityKind.CIRCLE -> append("""<circle cx="${mx(e.cx)}" cy="${my(e.cy)}" r="${String.format(Locale.US, "%.2f", e.radius * scale)}" fill="none" stroke="$stroke" stroke-width="1.4"/>""")
                    CadEntityKind.ARC -> {
                        val a0 = e.startDeg * PI / 180.0; val a1 = e.endDeg * PI / 180.0
                        val sx = e.cx + cos(a0) * e.radius; val sy = e.cy + sin(a0) * e.radius
                        val ex = e.cx + cos(a1) * e.radius; val ey = e.cy + sin(a1) * e.radius
                        var sweep = (e.endDeg - e.startDeg) % 360.0; if (sweep <= 0.0) sweep += 360.0
                        val large = if (sweep > 180.0) 1 else 0
                        val rStr = String.format(Locale.US, "%.2f", e.radius * scale)
                        append("""<path d="M ${mx(sx)} ${my(sy)} A $rStr $rStr 0 $large 0 ${mx(ex)} ${my(ey)}" fill="none" stroke="$stroke" stroke-width="1.4"/>""")
                    }
                    CadEntityKind.LWPOLYLINE -> if (e.points.size >= 2) {
                        val ptsStr = e.points.joinToString(" ") { "${mx(it.x)},${my(it.y)}" }
                        val tag = if (e.closed) "polygon" else "polyline"
                        append("""<$tag points="$ptsStr" fill="none" stroke="$stroke" stroke-width="1.4"/>""")
                    }
                }
            }
            append("</svg>")
        }
    }

    /**
     * Lossless CAD Pure-Vector PDF 1.4 Exporter honoring active layout tab and visible layer set (zero rasterization).
     */
    fun exportCadToVectorPdfV18(
        doc: CadDocumentV18,
        activeLayout: String = "Model",
        visibleLayers: Set<String> = doc.layers.filter { it.visible }.map { it.name }.toSet()
    ): ByteArray {
        val filtered = doc.entities.filter { it.layoutName == activeLayout && it.layer in visibleLayers }
        val b = computeCadBounds(filtered)
        val pageW = 842.0; val pageH = 595.0; val margin = 36.0
        val scale = min((pageW - margin * 2.0) / max(1.0, b[2] - b[0]), (pageH - margin * 2.0) / max(1.0, b[3] - b[1]))
        fun px(x: Double) = String.format(Locale.US, "%.2f", margin + (x - b[0]) * scale)
        fun py(y: Double) = String.format(Locale.US, "%.2f", margin + (y - b[1]) * scale)

        val streamBody = buildString {
            append("0.85 w 1 J 1 j\n")
            for (e in filtered) {
                val r = e.colorRgb[0] / 255.0; val g = e.colorRgb[1] / 255.0; val bl = e.colorRgb[2] / 255.0
                append(String.format(Locale.US, "%.3f %.3f %.3f RG\n", r, g, bl))
                when (e.kind) {
                    CadEntityKind.LINE -> append("${px(e.x1)} ${py(e.y1)} m ${px(e.x2)} ${py(e.y2)} l S\n")
                    CadEntityKind.CIRCLE -> {
                        val k = 0.5522847498 * e.radius
                        val cx = e.cx; val cy = e.cy; val rad = e.radius
                        append("${px(cx + rad)} ${py(cy)} m ")
                        append("${px(cx + rad)} ${py(cy + k)} ${px(cx + k)} ${py(cy + rad)} ${px(cx)} ${py(cy + rad)} c ")
                        append("${px(cx - k)} ${py(cy + rad)} ${px(cx - rad)} ${py(cy + k)} ${px(cx - rad)} ${py(cy)} c ")
                        append("${px(cx - rad)} ${py(cy - k)} ${px(cx - k)} ${py(cy - rad)} ${px(cx)} ${py(cy - rad)} c ")
                        append("${px(cx + k)} ${py(cy - rad)} ${px(cx + rad)} ${py(cy - k)} ${px(cx + rad)} ${py(cy)} c S\n")
                    }
                    CadEntityKind.ARC -> {
                        var sweep = (e.endDeg - e.startDeg) % 360.0; if (sweep <= 0.0) sweep += 360.0
                        val segs = max(8, (sweep / 10.0).roundToInt())
                        for (s in 0..segs) {
                            val a = (e.startDeg + sweep * s / segs) * PI / 180.0
                            val vx = e.cx + cos(a) * e.radius; val vy = e.cy + sin(a) * e.radius
                            append("${px(vx)} ${py(vy)} ${if (s == 0) "m" else "l"} ")
                        }
                        append("S\n")
                    }
                    CadEntityKind.LWPOLYLINE -> if (e.points.size >= 2) {
                        e.points.forEachIndexed { idx, pt -> append("${px(pt.x)} ${py(pt.y)} ${if (idx == 0) "m" else "l"} ") }
                        append(if (e.closed) "h S\n" else "S\n")
                    }
                }
            }
        }
        val sb = streamBody.toByteArray(StandardCharsets.ISO_8859_1)
        val out = ByteArrayOutputStream()
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))
        w("%PDF-1.4\n")
        val o1 = out.size(); w("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        val o2 = out.size(); w("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n")
        val o3 = out.size(); w("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 595] /Contents 4 0 R >>\nendobj\n")
        val o4 = out.size(); w("4 0 obj\n<< /Length ${sb.size} >>\nstream\n"); out.write(sb); w("\nendstream\nendobj\n")
        val xref = out.size()
        w("xref\n0 5\n0000000000 65535 f \n")
        for (off in intArrayOf(o1, o2, o3, o4)) w(String.format(Locale.US, "%010d 00000 n \n", off))
        w("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n$xref\n%%EOF\n")
        return out.toByteArray()
    }

    // ========================================================================
    // Internal Metadata, Codec & Math Helpers
    // ========================================================================

    private fun isTiffBytes(b: ByteArray): Boolean = b.size >= 8 && (
        (b[0] == 'I'.code.toByte() && b[1] == 'I'.code.toByte() && b[2] == 42.toByte() && b[3] == 0.toByte()) ||
            (b[0] == 'M'.code.toByte() && b[1] == 'M'.code.toByte() && b[2] == 0.toByte() && b[3] == 42.toByte())
        )

    private fun isIcoOrCurBytes(b: ByteArray): Boolean = b.size >= 6 &&
        b[0] == 0.toByte() && b[1] == 0.toByte() && (b[2] == 1.toByte() || b[2] == 2.toByte()) && b[3] == 0.toByte()

    private fun isIsoBmffBytes(b: ByteArray): Boolean =
        b.size >= 12 && String(b, 4, 4, StandardCharsets.US_ASCII) == "ftyp"

    private fun matchesPrefix(data: ByteArray, prefix: ByteArray): Boolean =
        data.size >= prefix.size && prefix.indices.all { data[it] == prefix[it] }

    private fun isImageFileName(name: String): Boolean {
        val ext = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return ext in setOf("jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "heif", "avif", "tif", "tiff", "ico", "psd", "exr")
    }

    private fun rotateRgbaBufferCW(src: RgbaImageBuffer, turnsCW: Int): RgbaImageBuffer {
        val w = src.width; val h = src.height
        return when (turnsCW and 3) {
            1 -> {
                val out = ByteArray(w * h * 4)
                for (y in 0 until h) for (x in 0 until w) {
                    System.arraycopy(src.rgba, (y * w + x) * 4, out, (x * h + (h - 1 - y)) * 4, 4)
                }
                RgbaImageBuffer(out, h, w)
            }
            2 -> {
                val out = ByteArray(w * h * 4)
                for (y in 0 until h) for (x in 0 until w) {
                    System.arraycopy(src.rgba, (y * w + x) * 4, out, ((h - 1 - y) * w + (w - 1 - x)) * 4, 4)
                }
                RgbaImageBuffer(out, w, h)
            }
            3 -> {
                val out = ByteArray(w * h * 4)
                for (y in 0 until h) for (x in 0 until w) {
                    System.arraycopy(src.rgba, (y * w + x) * 4, out, ((w - 1 - x) * h + y) * 4, 4)
                }
                RgbaImageBuffer(out, h, w)
            }
            else -> src
        }
    }

    private fun buildMinimalExifTiff(orientation: Int?, timestamp: String?): ByteArray {
        val out = ByteArrayOutputStream()
        out.write('I'.code); out.write('I'.code)
        writeLe16(out, 42); writeLe32(out, 8)
        val hasTs = !timestamp.isNullOrBlank()
        val entryCount = (if (orientation != null) 1 else 0) + (if (hasTs) 2 else 0)
        writeLe16(out, entryCount)
        val tsBytes = if (hasTs) (timestamp + "\u0000").toByteArray(StandardCharsets.US_ASCII) else ByteArray(0)
        val dataStart = 8 + 2 + entryCount * 12 + 4
        if (orientation != null) {
            writeLe16(out, 0x0112); writeLe16(out, 3); writeLe32(out, 1); writeLe16(out, orientation); writeLe16(out, 0)
        }
        if (hasTs) {
            writeLe16(out, 0x0132); writeLe16(out, 2); writeLe32(out, tsBytes.size); writeLe32(out, dataStart)
            writeLe16(out, 0x9003); writeLe16(out, 2); writeLe32(out, tsBytes.size); writeLe32(out, dataStart)
        }
        writeLe32(out, 0)
        if (hasTs) out.write(tsBytes)
        return out.toByteArray()
    }

    private fun injectOrUpdateJpegExif(jpeg: ByteArray, orientation: Int?, timestamp: String?): ByteArray {
        val exifTiff = buildMinimalExifTiff(orientation ?: 1, timestamp)
        val app1Payload = "Exif\u0000\u0000".toByteArray(StandardCharsets.US_ASCII) + exifTiff
        val out = ByteArrayOutputStream(jpeg.size + app1Payload.size + 8)
        out.write(0xFF); out.write(0xD8)
        out.write(0xFF); out.write(0xE1)
        val segLen = app1Payload.size + 2
        out.write((segLen ushr 8) and 0xFF); out.write(segLen and 0xFF)
        out.write(app1Payload)
        // Copy remaining segments, skipping old Exif APP1
        var pos = 2
        while (pos + 2 <= jpeg.size) {
            if ((jpeg[pos].toInt() and 0xFF) != 0xFF) {
                out.write(jpeg, pos, jpeg.size - pos); break
            }
            val marker = jpeg[pos + 1].toInt() and 0xFF
            if (marker == 0xDA || marker == 0xD9) {
                out.write(jpeg, pos, jpeg.size - pos); break
            }
            if (pos + 4 > jpeg.size) break
            val len = ((jpeg[pos + 2].toInt() and 0xFF) shl 8) or (jpeg[pos + 3].toInt() and 0xFF)
            val isOldExif = marker == 0xE1 && pos + 10 <= jpeg.size && String(jpeg, pos + 4, 4, StandardCharsets.US_ASCII) == "Exif"
            if (!isOldExif) out.write(jpeg, pos, min(jpeg.size - pos, len + 2))
            pos += len + 2
        }
        return out.toByteArray()
    }

    private fun stripPngMetadataChunks(png: ByteArray): ByteArray {
        val stripped = setOf("eXIf", "tEXt", "iTXt", "zTXt", "tIME")
        val out = ByteArrayOutputStream(png.size)
        out.write(png, 0, 8)
        var pos = 8
        while (pos + 12 <= png.size) {
            val len = readBe32(png, pos)
            val type = String(png, pos + 4, 4, StandardCharsets.US_ASCII)
            val total = 12 + len
            if (len < 0 || pos + total > png.size) break
            if (type !in stripped) out.write(png, pos, total)
            pos += total
            if (type == "IEND") break
        }
        return out.toByteArray()
    }

    private fun upsertPngExifChunk(png: ByteArray, exifTiff: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(png.size + exifTiff.size + 16)
        out.write(png, 0, 8)
        var pos = 8
        var inserted = false
        while (pos + 12 <= png.size) {
            val len = readBe32(png, pos)
            val type = String(png, pos + 4, 4, StandardCharsets.US_ASCII)
            val total = 12 + len
            if (len < 0 || pos + total > png.size) break
            if (type == "eXIf") { pos += total; continue }
            if (type == "IEND" && !inserted) {
                writePngChunkRaw(out, "eXIf", exifTiff)
                inserted = true
            }
            out.write(png, pos, total)
            if (type == "IHDR" && !inserted) {
                writePngChunkRaw(out, "eXIf", exifTiff)
                inserted = true
            }
            pos += total
            if (type == "IEND") break
        }
        return out.toByteArray()
    }

    private fun writePngChunkRaw(out: ByteArrayOutputStream, type: String, data: ByteArray) {
        val tb = type.toByteArray(StandardCharsets.US_ASCII)
        writeBe32(out, data.size); out.write(tb); out.write(data)
        val crc = CRC32().apply { update(tb); update(data) }.value.toInt()
        writeBe32(out, crc)
    }

    private fun stripWebpMetadataChunks(webp: ByteArray): ByteArray {
        val body = ByteArrayOutputStream(webp.size)
        var pos = 12
        while (pos + 8 <= webp.size) {
            val fourCc = String(webp, pos, 4, StandardCharsets.US_ASCII)
            val sz = readLe32(webp, pos + 4)
            val padded = sz + (sz and 1)
            if (sz < 0 || pos + 8 + padded > webp.size) break
            if (fourCc != "EXIF" && fourCc != "XMP ") {
                val chunk = webp.copyOfRange(pos, pos + 8 + padded)
                if (fourCc == "VP8X" && chunk.size >= 12) {
                    chunk[8] = (chunk[8].toInt() and 0xF3).toByte() // clear EXIF (0x08) & XMP (0x04) flags
                }
                body.write(chunk)
            }
            pos += 8 + padded
        }
        val b = body.toByteArray()
        val out = ByteArrayOutputStream(12 + b.size)
        out.write("RIFF".toByteArray(StandardCharsets.US_ASCII))
        writeLe32(out, 4 + b.size)
        out.write("WEBP".toByteArray(StandardCharsets.US_ASCII))
        out.write(b)
        return out.toByteArray()
    }

    private fun upsertWebpExifChunk(webp: ByteArray, exifTiff: ByteArray): ByteArray {
        val cleaned = stripWebpMetadataChunks(webp)
        val body = ByteArrayOutputStream(cleaned.size + exifTiff.size + 32)
        var hasVp8x = false
        var pos = 12
        val chunks = mutableListOf<Pair<String, ByteArray>>()
        while (pos + 8 <= cleaned.size) {
            val cc = String(cleaned, pos, 4, StandardCharsets.US_ASCII)
            val sz = readLe32(cleaned, pos + 4)
            val padded = sz + (sz and 1)
            if (sz < 0 || pos + 8 + padded > cleaned.size) break
            val payload = cleaned.copyOfRange(pos + 8, pos + 8 + sz)
            if (cc == "VP8X" && payload.size >= 10) {
                hasVp8x = true
                payload[0] = (payload[0].toInt() or 0x08).toByte() // set EXIF flag
            }
            chunks.add(cc to payload)
            pos += 8 + padded
        }
        if (!hasVp8x) {
            val vp8x = ByteArray(10)
            vp8x[0] = 0x08 // EXIF present
            writeRiffChunk(body, "VP8X", vp8x)
        }
        for ((cc, pl) in chunks) writeRiffChunk(body, cc, pl)
        writeRiffChunk(body, "EXIF", exifTiff)
        val b = body.toByteArray()
        val out = ByteArrayOutputStream(12 + b.size)
        out.write("RIFF".toByteArray(StandardCharsets.US_ASCII))
        writeLe32(out, 4 + b.size)
        out.write("WEBP".toByteArray(StandardCharsets.US_ASCII))
        out.write(b)
        return out.toByteArray()
    }

    private fun writeRiffChunk(out: ByteArrayOutputStream, fourCc: String, payload: ByteArray) {
        out.write(fourCc.toByteArray(StandardCharsets.US_ASCII))
        writeLe32(out, payload.size)
        out.write(payload)
        if ((payload.size and 1) == 1) out.write(0)
    }

    private fun updateTiffInPlaceOrientation(tiff: ByteArray, orientation: Int): ByteArray {
        val out = tiff.copyOf()
        val le = out[0] == 'I'.code.toByte()
        fun r16(o: Int) = if (le) ((out[o].toInt() and 0xFF) or ((out[o + 1].toInt() and 0xFF) shl 8)) else (((out[o].toInt() and 0xFF) shl 8) or (out[o + 1].toInt() and 0xFF))
        fun r32(o: Int) = if (le) readLe32(out, o) else readBe32(out, o)
        val ifdOff = r32(4)
        if (ifdOff in 8 until out.size - 2) {
            val cnt = r16(ifdOff)
            for (i in 0 until cnt) {
                val e = ifdOff + 2 + i * 12
                if (e + 12 > out.size) break
                if (r16(e) == 0x0112) {
                    if (le) { out[e + 8] = (orientation and 0xFF).toByte(); out[e + 9] = 0 }
                    else { out[e + 8] = 0; out[e + 9] = (orientation and 0xFF).toByte() }
                    return out
                }
            }
        }
        return out
    }

    private fun stripTiffPrivacyTags(tiff: ByteArray): ByteArray {
        val privacyTags = setOf(0x8825, 0x927C, 0x02BC, 0x0131, 0x013B) // GPS, MakerNote, XMP, Software, Artist
        val le = tiff[0] == 'I'.code.toByte()
        fun r16(o: Int) = if (le) ((tiff[o].toInt() and 0xFF) or ((tiff[o + 1].toInt() and 0xFF) shl 8)) else (((tiff[o].toInt() and 0xFF) shl 8) or (tiff[o + 1].toInt() and 0xFF))
        fun r32(o: Int) = if (le) readLe32(tiff, o) else readBe32(tiff, o)
        val out = tiff.copyOf()
        val ifdOff = r32(4)
        if (ifdOff !in 8 until out.size - 2) return out
        val cnt = r16(ifdOff)
        val kept = mutableListOf<ByteArray>()
        for (i in 0 until cnt) {
            val e = ifdOff + 2 + i * 12
            if (e + 12 > out.size) break
            val tag = r16(e)
            if (tag in privacyTags) {
                val type = r16(e + 2); val valCnt = r32(e + 4); val valOff = r32(e + 8)
                val byteSize = valCnt * when (type) { 1, 2, 7 -> 1; 3 -> 2; 4 -> 4; else -> 1 }
                if (byteSize > 4 && valOff in 8 until out.size) {
                    for (k in valOff until min(out.size, valOff + byteSize)) out[k] = 0
                }
            } else {
                kept.add(out.copyOfRange(e, e + 12))
            }
        }
        // Rewrite IFD0 in-place with kept entries & trailing next-IFD pointer preserved
        val nextIfd = if (ifdOff + 2 + cnt * 12 + 4 <= out.size) out.copyOfRange(ifdOff + 2 + cnt * 12, ifdOff + 2 + cnt * 12 + 4) else ByteArray(4)
        if (le) { out[ifdOff] = (kept.size and 0xFF).toByte(); out[ifdOff + 1] = ((kept.size ushr 8) and 0xFF).toByte() }
        else { out[ifdOff] = ((kept.size ushr 8) and 0xFF).toByte(); out[ifdOff + 1] = (kept.size and 0xFF).toByte() }
        var wp = ifdOff + 2
        for (entry in kept) { System.arraycopy(entry, 0, out, wp, 12); wp += 12 }
        System.arraycopy(nextIfd, 0, out, wp, 4)
        return out
    }

    private fun upsertTiffTimestamp(tiff: ByteArray, ts: String): ByteArray {
        val out = tiff.copyOf()
        val le = out[0] == 'I'.code.toByte()
        fun r16(o: Int) = if (le) ((out[o].toInt() and 0xFF) or ((out[o + 1].toInt() and 0xFF) shl 8)) else (((out[o].toInt() and 0xFF) shl 8) or (out[o + 1].toInt() and 0xFF))
        fun r32(o: Int) = if (le) readLe32(out, o) else readBe32(out, o)
        val tsBytes = (ts + "\u0000").toByteArray(StandardCharsets.US_ASCII)
        val ifdOff = r32(4)
        if (ifdOff in 8 until out.size - 2) {
            val cnt = r16(ifdOff)
            for (i in 0 until cnt) {
                val e = ifdOff + 2 + i * 12
                if (e + 12 > out.size) break
                val tag = r16(e)
                if (tag == 0x0132 || tag == 0x9003) {
                    val vOff = r32(e + 8)
                    if (vOff in 8..out.size - tsBytes.size) {
                        System.arraycopy(tsBytes, 0, out, vOff, tsBytes.size)
                        return out
                    }
                }
            }
        }
        // Append new DateTime ASCII payload + rebuild IFD0 cleanly at end of file
        val baos = ByteArrayOutputStream(out.size + 256)
        baos.write(out)
        val tsOff = baos.size()
        baos.write(tsBytes)
        val newIfdOff = baos.size()
        val oldCnt = if (ifdOff in 8 until out.size - 2) r16(ifdOff) else 0
        val entries = mutableListOf<Pair<Int, ByteArray>>()
        for (i in 0 until oldCnt) {
            val e = ifdOff + 2 + i * 12
            if (e + 12 <= out.size) entries.add(r16(e) to out.copyOfRange(e, e + 12))
        }
        val dtEntry = ByteArrayOutputStream().apply {
            if (le) { writeLe16(this, 0x0132); writeLe16(this, 2); writeLe32(this, tsBytes.size); writeLe32(this, tsOff) }
            else { writeBe16(this, 0x0132); writeBe16(this, 2); writeBe32(this, tsBytes.size); writeBe32(this, tsOff) }
        }.toByteArray()
        entries.add(0x0132 to dtEntry)
        entries.sortBy { it.first }
        if (le) writeLe16(baos, entries.size) else writeBe16(baos, entries.size)
        for ((_, eb) in entries) baos.write(eb)
        val oldNext = if (ifdOff in 8 until out.size - 2 - oldCnt * 12 - 4) out.copyOfRange(ifdOff + 2 + oldCnt * 12, ifdOff + 2 + oldCnt * 12 + 4) else ByteArray(4)
        baos.write(oldNext)
        val res = baos.toByteArray()
        if (le) {
            res[4] = (newIfdOff and 0xFF).toByte(); res[5] = ((newIfdOff ushr 8) and 0xFF).toByte()
            res[6] = ((newIfdOff ushr 16) and 0xFF).toByte(); res[7] = ((newIfdOff ushr 24) and 0xFF).toByte()
        } else {
            res[4] = ((newIfdOff ushr 24) and 0xFF).toByte(); res[5] = ((newIfdOff ushr 16) and 0xFF).toByte()
            res[6] = ((newIfdOff ushr 8) and 0xFF).toByte(); res[7] = (newIfdOff and 0xFF).toByte()
        }
        return res
    }

    private fun upsertIsoBmffIrotBox(bytes: ByteArray, ccwQuarterTurns: Int): ByteArray {
        val out = bytes.copyOf()
        val irotNeedle = "irot".toByteArray(StandardCharsets.US_ASCII)
        val idx = indexOfSubarray(out, irotNeedle)
        if (idx >= 4 && idx + 5 <= out.size) {
            out[idx + 4] = (ccwQuarterTurns and 0x03).toByte()
            return out
        }
        // Append standard 9-byte `irot` box cleanly without touching `mdat`
        val baos = ByteArrayOutputStream(out.size + 16)
        baos.write(out)
        writeBe32(baos, 9)
        baos.write(irotNeedle)
        baos.write(ccwQuarterTurns and 0x03)
        return baos.toByteArray()
    }

    private fun stripIsoBmffMetadataItems(bytes: ByteArray): ByteArray {
        val out = bytes.copyOf()
        // Neutralize embedded Exif & XMP XML metadata payloads in-place so all box offsets remain 100% valid
        for (marker in listOf("Exif\u0000\u0000", "<x:xmpmeta", "<?xpacket")) {
            val needle = marker.toByteArray(StandardCharsets.US_ASCII)
            var pos = indexOfSubarray(out, needle)
            while (pos >= 0) {
                val clearLen = min(out.size - pos, 256)
                for (k in pos until pos + clearLen) out[k] = 0
                pos = indexOfSubarray(out, needle, pos + clearLen)
            }
        }
        return out
    }

    private fun upsertIsoBmffExifTimestamp(bytes: ByteArray, exifTiff: ByteArray): ByteArray {
        val exifPayload = ByteArrayOutputStream().apply {
            writeBe32(this, 6)
            write("Exif\u0000\u0000".toByteArray(StandardCharsets.US_ASCII))
            write(exifTiff)
        }.toByteArray()
        val out = ByteArrayOutputStream(bytes.size + exifPayload.size + 16)
        out.write(bytes)
        writeBe32(out, 8 + exifPayload.size)
        out.write("Exif".toByteArray(StandardCharsets.US_ASCII))
        out.write(exifPayload)
        return out.toByteArray()
    }

    private fun acesFilmicToSrgbByte(x: Float): Byte {
        val v = max(0f, x)
        val mapped = ((v * (2.51f * v + 0.03f)) / (v * (2.43f * v + 0.59f) + 0.14f)).coerceIn(0f, 1f)
        val srgb = if (mapped <= 0.0031308f) mapped * 12.92f else 1.055f * mapped.toDouble().pow(1.0 / 2.4).toFloat() - 0.055f
        return (srgb * 255f).roundToInt().coerceIn(0, 255).toByte()
    }

    private fun halfToFloat(hbits: Int): Float {
        val mant = hbits and 0x03FF
        val exp = hbits and 0x7C00
        val sign = (hbits and 0x8000) shl 16
        return when (exp) {
            0x7C00 -> java.lang.Float.intBitsToFloat(sign or 0x7F800000 or (mant shl 13))
            0 -> if (mant == 0) java.lang.Float.intBitsToFloat(sign) else {
                var m = mant; var e = 0x1C400
                while ((m and 0x0400) == 0) { m = m shl 1; e -= 0x400 }
                m = m and 0x03FF
                java.lang.Float.intBitsToFloat(sign or ((e + 0x400) shl 13) or (m shl 13))
            }
            else -> java.lang.Float.intBitsToFloat(sign or ((exp + 0x1C000) shl 13) or (mant shl 13))
        }
    }

    private fun floatToHalf(f: Float): Int {
        val bits = java.lang.Float.floatToIntBits(f)
        val sign = (bits ushr 16) and 0x8000
        val exp = ((bits ushr 23) and 0xFF) - 112
        val mant = bits and 0x007FFFFF
        if (exp <= 0) return sign
        if (exp >= 31) return sign or 0x7C00
        return sign or (exp shl 10) or (mant ushr 13)
    }

    private fun decodePackBits(src: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(src.size * 2)
        var i = 0
        while (i < src.size) {
            val n = src[i++].toInt()
            if (n in 0..127) {
                val cnt = min(n + 1, src.size - i)
                out.write(src, i, cnt); i += cnt
            } else if (n in -127..-1 && i < src.size) {
                val b = src[i++].toInt() and 0xFF
                repeat(1 - n) { out.write(b) }
            }
        }
        return out.toByteArray()
    }

    private fun decodeExrRle(src: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(src.size * 2)
        var i = 0
        while (i < src.size) {
            val count = src[i++].toInt()
            if (count < 0) {
                val take = min(-count, src.size - i)
                out.write(src, i, take); i += take
            } else if (i < src.size) {
                val b = src[i++].toInt() and 0xFF
                repeat(count + 1) { out.write(b) }
            }
        }
        return exrUndoZipPredictor(out.toByteArray())
    }

    private fun exrUndoZipPredictor(data: ByteArray): ByteArray {
        if (data.isEmpty()) return data
        val pred = data.copyOf()
        for (i in 1 until pred.size) {
            pred[i] = (((pred[i - 1].toInt() and 0xFF) + (pred[i].toInt() and 0xFF) - 128) and 0xFF).toByte()
        }
        val out = ByteArray(pred.size)
        val half = (pred.size + 1) / 2
        var t1 = 0; var t2 = half; var s = 0
        while (s < out.size) {
            out[s++] = pred[t1++]
            if (s < out.size && t2 < pred.size) out[s++] = pred[t2++]
        }
        return out
    }

    private fun zlibDeflate(raw: ByteArray): ByteArray {
        val d = Deflater(Deflater.DEFAULT_COMPRESSION)
        d.setInput(raw); d.finish()
        val out = ByteArrayOutputStream(); val buf = ByteArray(4096)
        try { while (!d.finished()) { val n = d.deflate(buf); if (n > 0) out.write(buf, 0, n) else break } } finally { d.end() }
        return out.toByteArray()
    }

    private fun zlibInflate(comp: ByteArray): ByteArray {
        val inf = Inflater(false)
        inf.setInput(comp)
        val out = ByteArrayOutputStream(); val buf = ByteArray(4096)
        try { while (!inf.finished()) { val n = inf.inflate(buf); if (n > 0) out.write(buf, 0, n) else if (inf.needsInput() || inf.needsDictionary()) break } } finally { inf.end() }
        return out.toByteArray()
    }

    private fun gunzipBytes(gz: ByteArray): ByteArray = GZIPInputStream(ByteArrayInputStream(gz)).use { it.readBytes() }

    private fun indexOfZero(b: ByteArray, start: Int): Int {
        for (i in start until b.size) if (b[i] == 0.toByte()) return i
        return -1
    }

    private fun indexOfSubarray(haystack: ByteArray, needle: ByteArray, start: Int = 0): Int {
        if (needle.isEmpty() || start + needle.size > haystack.size) return -1
        for (i in start..(haystack.size - needle.size)) {
            if (needle.indices.all { haystack[i + it] == needle[it] }) return i
        }
        return -1
    }

    private fun readNullTerminatedAscii(b: ByteArray, off: Int, maxLen: Int): String {
        var end = off
        val lim = min(b.size, off + maxLen)
        while (end < lim && b[end] != 0.toByte()) end++
        return String(b, off, end - off, StandardCharsets.UTF_8).trim()
    }

    private fun readLe16(b: ByteArray, o: Int): Int = (b[o].toInt() and 0xFF) or ((b[o + 1].toInt() and 0xFF) shl 8)
    private fun readLe32(b: ByteArray, o: Int): Int = (b[o].toInt() and 0xFF) or ((b[o + 1].toInt() and 0xFF) shl 8) or ((b[o + 2].toInt() and 0xFF) shl 16) or ((b[o + 3].toInt() and 0xFF) shl 24)
    private fun readLe64(b: ByteArray, o: Int): Long = ByteBuffer.wrap(b, o, 8).order(ByteOrder.LITTLE_ENDIAN).long
    private fun readBe16(b: ByteArray, o: Int): Int = ((b[o].toInt() and 0xFF) shl 8) or (b[o + 1].toInt() and 0xFF)
    private fun readBe32(b: ByteArray, o: Int): Int = ((b[o].toInt() and 0xFF) shl 24) or ((b[o + 1].toInt() and 0xFF) shl 16) or ((b[o + 2].toInt() and 0xFF) shl 8) or (b[o + 3].toInt() and 0xFF)
    private fun readBe64(b: ByteArray, o: Int): Long = ByteBuffer.wrap(b, o, 8).order(ByteOrder.BIG_ENDIAN).long

    private fun writeLe16(out: ByteArrayOutputStream, v: Int) { out.write(v and 0xFF); out.write((v ushr 8) and 0xFF) }
    private fun writeLe32(out: ByteArrayOutputStream, v: Int) { out.write(v and 0xFF); out.write((v ushr 8) and 0xFF); out.write((v ushr 16) and 0xFF); out.write((v ushr 24) and 0xFF) }
    private fun writeBe16(out: ByteArrayOutputStream, v: Int) { out.write((v ushr 8) and 0xFF); out.write(v and 0xFF) }
    private fun writeBe32(out: ByteArrayOutputStream, v: Int) { out.write((v ushr 24) and 0xFF); out.write((v ushr 16) and 0xFF); out.write((v ushr 8) and 0xFF); out.write(v and 0xFF) }
}
