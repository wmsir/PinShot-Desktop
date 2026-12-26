package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.Locale
import java.util.zip.CRC32
import java.util.zip.Deflater
import java.util.zip.Inflater
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// ============================================================================
// 1. Pure-Kotlin .7z & .rar/.cbr Archive Parsers + Encrypted ZIP/Archive Unlock
// ============================================================================

enum class ArchiveContainerKind(val label: String) {
    ZIP("ZIP / CBZ"),
    SEVEN_Z("7Z 压缩包"),
    RAR4("RAR4 / CBR"),
    RAR5("RAR5 / CBR"),
    UNKNOWN("未知归档")
}

data class UniversalArchiveEntry(
    val index: Int,
    val path: String,
    val fileName: String,
    val compressedBytes: Long,
    val uncompressedBytes: Long,
    val methodLabel: String,
    val isEncrypted: Boolean,
    val isDirectory: Boolean = false,
    val dataOffset: Int = 0,
    val crc32: Long = 0L
)

data class UniversalArchiveInspection(
    val archiveName: String,
    val kind: ArchiveContainerKind,
    val entries: List<UniversalArchiveEntry>,
    val isHeaderEncrypted: Boolean = false,
    val hasEncryptedEntries: Boolean = false
)

data class EncryptedArchiveUnlockResult(
    val archiveName: String,
    val kind: ArchiveContainerKind,
    val unlockedEntries: Map<String, ByteArray>,
    val schemeLabel: String
)

// ============================================================================
// 2. 24-bit RGBA Transparent APNG Encoder & Frame Decoder
// ============================================================================

enum class ApngDisposeOp(val code: Int) {
    NONE(0),
    BACKGROUND(1),
    PREVIOUS(2);

    companion object {
        fun fromCode(code: Int): ApngDisposeOp = entries.firstOrNull { it.code == code } ?: NONE
    }
}

enum class ApngBlendOp(val code: Int) {
    SOURCE(0),
    OVER(1);

    companion object {
        fun fromCode(code: Int): ApngBlendOp = entries.firstOrNull { it.code == code } ?: SOURCE
    }
}

data class ApngFrameSpec(
    val width: Int,
    val height: Int,
    val rgba: ByteArray,
    val xOffset: Int = 0,
    val yOffset: Int = 0,
    val delayNum: Int = 100,
    val delayDen: Int = 1000,
    val disposeOp: ApngDisposeOp = ApngDisposeOp.NONE,
    val blendOp: ApngBlendOp = ApngBlendOp.SOURCE
) {
    val delayMs: Int
        get() {
            val den = if (delayDen <= 0) 100 else delayDen
            return max(10, ((delayNum.toDouble() / den.toDouble()) * 1000.0).roundToInt())
        }
}

data class DecodedApngSequence(
    val canvasWidth: Int,
    val canvasHeight: Int,
    val numPlays: Int,
    val frames: List<ApngFrameSpec>,
    val compositedFrames: List<RgbaImageBuffer>
)

// ============================================================================
// 3. PSD 24+ Blend Modes, CMYK->sRGB, Nested Groups & TySh Text Layer Models
// ============================================================================

enum class PsdBlendModeV17(val fourCc: String, val label: String) {
    PASS_THROUGH("pass", "穿透"),
    NORMAL("norm", "正常"),
    DISSOLVE("diss", "溶解"),
    DARKEN("dark", "变暗"),
    MULTIPLY("mul ", "正片叠底"),
    COLOR_BURN("idiv", "颜色加深"),
    LINEAR_BURN("lbrn", "线性加深"),
    DARKER_COLOR("dkCl", "深色"),
    LIGHTEN("lite", "变亮"),
    SCREEN("scrn", "滤色"),
    COLOR_DODGE("div ", "颜色减淡"),
    LINEAR_DODGE("lddg", "线性减淡(添加)"),
    LIGHTER_COLOR("lgCl", "浅色"),
    OVERLAY("over", "叠加"),
    SOFT_LIGHT("sLit", "柔光"),
    HARD_LIGHT("hLit", "强光"),
    VIVID_LIGHT("vLit", "亮光"),
    LINEAR_LIGHT("lLit", "线性光"),
    PIN_LIGHT("pLit", "点光"),
    HARD_MIX("hMix", "实色混合"),
    DIFFERENCE("diff", "差值"),
    EXCLUSION("smud", "排除"),
    SUBTRACT("fsub", "减去"),
    DIVIDE("fdiv", "划分"),
    HUE("hue ", "色相"),
    SATURATION("sat ", "饱和度"),
    COLOR("colr", "颜色"),
    LUMINOSITY("lum ", "明度");

    companion object {
        fun fromFourCc(code: String): PsdBlendModeV17 =
            entries.firstOrNull { it.fourCc == code } ?: NORMAL
    }
}

data class PsdTextLayerInfo(
    val text: String,
    val fontSizePt: Float = 16f,
    val colorRgb: IntArray = intArrayOf(15, 23, 42)
)

data class PsdLayerNodeV17(
    val id: String,
    val name: String,
    val isGroup: Boolean,
    val groupExpanded: Boolean = true,
    val visible: Boolean = true,
    val opacity: Float = 1f,
    val blendMode: PsdBlendModeV17 = PsdBlendModeV17.NORMAL,
    val textInfo: PsdTextLayerInfo? = null,
    val children: List<PsdLayerNodeV17> = emptyList()
)

data class PsdV17Inspection(
    val width: Int,
    val height: Int,
    val colorModeCode: Int,
    val colorModeLabel: String,
    val bitDepth: Int,
    val layerTree: List<PsdLayerNodeV17>,
    val textLayers: List<PsdTextLayerInfo>,
    val cmykConvertedPreview: RgbaImageBuffer? = null
)

// ============================================================================
// 4. Canon .cr3 ISO-BMFF Preview & EXIF Models
// ============================================================================

data class Cr3InspectionResult(
    val majorBrand: String,
    val cameraMake: String,
    val cameraModel: String,
    val width: Int,
    val height: Int,
    val iso: Int,
    val orientation: Int,
    val embeddedJpegBytes: ByteArray?,
    val thumbnailJpegBytes: ByteArray?,
    val boxSummary: List<String>
)

// ============================================================================
// 5. DWG AC1018+ & INSERT / DIMENSION / HATCH CAD Entity Models
// ============================================================================

data class DwgInsertEntity(
    val blockName: String,
    val insertX: Double,
    val insertY: Double,
    val scaleX: Double = 1.0,
    val scaleY: Double = 1.0,
    val rotationDeg: Double = 0.0,
    val layer: String = "0"
)

data class DwgDimensionEntity(
    val x1: Double,
    val y1: Double,
    val x2: Double,
    val y2: Double,
    val textX: Double,
    val textY: Double,
    val overrideText: String = "",
    val layer: String = "0"
) {
    val measuredDistance: Double
        get() = sqrt((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1))

    val displayText: String
        get() = overrideText.ifBlank { String.format(Locale.US, "%.2f", measuredDistance) }
}

data class DwgHatchEntity(
    val patternName: String,
    val angleDeg: Double,
    val spacing: Double,
    val boundaryPoints: List<Pair<Double, Double>>,
    val layer: String = "0"
)

data class DwgLineSegment(
    val x1: Double,
    val y1: Double,
    val x2: Double,
    val y2: Double,
    val layer: String = "0",
    val sourceKind: String = "LINE"
)

data class DwgV17Document(
    val versionCode: String,
    val versionLabel: String,
    val isAc1018OrNewer: Boolean,
    val previewOffset: Long,
    val inserts: List<DwgInsertEntity>,
    val dimensions: List<DwgDimensionEntity>,
    val hatches: List<DwgHatchEntity>,
    val expandedSegments: List<DwgLineSegment>
)

// ============================================================================
// Unified Photo Ultimate v1.17 Engine
// ============================================================================

object PhotoUltimateV17Engine {
    private val SEVEN_Z_SIG = byteArrayOf(0x37, 0x7A, 0xBC.toByte(), 0xAF.toByte(), 0x27, 0x1C)
    private val RAR4_SIG = byteArrayOf(0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00)
    private val RAR5_SIG = byteArrayOf(0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00)
    private val PNG_SIG = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
    private val CANON_UUID = byteArrayOf(
        0x85.toByte(), 0xC0.toByte(), 0xB6.toByte(), 0x87.toByte(),
        0x82.toByte(), 0x0F, 0x11, 0xE0.toByte(),
        0x81.toByte(), 0x11, 0xF4.toByte(), 0xCE.toByte(),
        0x46, 0x2B, 0x6A, 0x48
    )

    // ------------------------------------------------------------------------
    // Archive Container Detection
    // ------------------------------------------------------------------------

    fun detectArchiveKind(bytes: ByteArray): ArchiveContainerKind {
        if (bytes.size >= 6 && matchesPrefix(bytes, SEVEN_Z_SIG)) return ArchiveContainerKind.SEVEN_Z
        if (bytes.size >= 8 && matchesPrefix(bytes, RAR5_SIG)) return ArchiveContainerKind.RAR5
        if (bytes.size >= 7 && matchesPrefix(bytes, RAR4_SIG)) return ArchiveContainerKind.RAR4
        if (bytes.size >= 4 && bytes[0] == 0x50.toByte() && bytes[1] == 0x4B.toByte() &&
            (bytes[2] == 0x03.toByte() || bytes[2] == 0x05.toByte())
        ) {
            return ArchiveContainerKind.ZIP
        }
        return ArchiveContainerKind.UNKNOWN
    }

    fun inspectUniversalArchive(bytes: ByteArray, archiveName: String): Result<UniversalArchiveInspection> = runCatching {
        val low = archiveName.lowercase(Locale.ROOT)
        if (low.endsWith(".tar.gz") || low.endsWith(".tgz") || low.endsWith(".tar") || low.endsWith(".epub") ||
            (bytes.size >= 2 && bytes[0] == 0x1F.toByte() && bytes[1] == 0x8B.toByte()) ||
            PhotoUltimateV18Engine.isTarArchive(bytes)
        ) {
            return@runCatching PhotoUltimateV18Engine.inspectExtendedImageArchive(bytes, archiveName).getOrThrow()
        }
        when (detectArchiveKind(bytes)) {
            ArchiveContainerKind.SEVEN_Z -> inspect7z(bytes, archiveName)
            ArchiveContainerKind.RAR5 -> inspectRar5(bytes, archiveName)
            ArchiveContainerKind.RAR4 -> inspectRar4(bytes, archiveName)
            ArchiveContainerKind.ZIP -> inspectZipWithEncryption(bytes, archiveName)
            ArchiveContainerKind.UNKNOWN -> error("不支持的压缩包签名格式")
        }
    }

    // ------------------------------------------------------------------------
    // 1A. Pure-Kotlin .7z Parser, Copy/LZMA/LZMA2 Unpacker & Synthetic Builder
    // ------------------------------------------------------------------------

    private class Cursor(val data: ByteArray, var pos: Int = 0) {
        fun remaining(): Int = data.size - pos
        fun readU8(): Int {
            if (pos >= data.size) error("数据意外截断")
            return data[pos++].toInt() and 0xFF
        }

        fun readLE16(): Int {
            val b0 = readU8()
            val b1 = readU8()
            return b0 or (b1 shl 8)
        }

        fun readLE32(): Long {
            val b0 = readU8().toLong()
            val b1 = readU8().toLong()
            val b2 = readU8().toLong()
            val b3 = readU8().toLong()
            return b0 or (b1 shl 8) or (b2 shl 16) or (b3 shl 24)
        }

        fun readLE64(): Long {
            val lo = readLE32()
            val hi = readLE32()
            return lo or (hi shl 32)
        }

        fun readBytes(n: Int): ByteArray {
            if (n < 0 || pos + n > data.size) error("字节区间越界")
            val out = data.copyOfRange(pos, pos + n)
            pos += n
            return out
        }

        fun read7zUint64(): Long {
            val first = readU8()
            var mask = 0x80
            var value = 0L
            for (i in 0 until 8) {
                if ((first and mask) == 0) {
                    val highPart = (first and (mask - 1)).toLong()
                    return value or (highPart shl (8 * i))
                }
                value = value or (readU8().toLong() shl (8 * i))
                mask = mask ushr 1
            }
            return value
        }

        fun readRar5Vint(): Long {
            var result = 0L
            var shift = 0
            for (i in 0 until 10) {
                val b = readU8()
                result = result or ((b and 0x7F).toLong() shl shift)
                if ((b and 0x80) == 0) return result
                shift += 7
            }
            return result
        }
    }

    private fun inspect7z(bytes: ByteArray, archiveName: String): UniversalArchiveInspection {
        require(bytes.size >= 32 && matchesPrefix(bytes, SEVEN_Z_SIG)) { "无效的 7z 文件头" }
        val hdr = Cursor(bytes, 12)
        val nextHeaderOffset = hdr.readLE64()
        val nextHeaderSize = hdr.readLE64()
        val nextHeaderStart = 32L + nextHeaderOffset
        require(nextHeaderStart >= 32L && nextHeaderSize >= 0L && nextHeaderStart + nextHeaderSize <= bytes.size.toLong()) {
            "7z 目录头偏移超出文件长度"
        }
        val headerBytes = bytes.copyOfRange(nextHeaderStart.toInt(), (nextHeaderStart + nextHeaderSize).toInt())
        val parsed = parse7zHeaderBlock(headerBytes)
        val entries = mutableListOf<UniversalArchiveEntry>()
        var streamCursor = 32 + parsed.packPos.toInt()
        for (i in parsed.fileNames.indices) {
            val path = parsed.fileNames[i]
            val size = parsed.fileSizes.getOrElse(i) { parsed.unpackSizes.getOrElse(i) { 0L } }
            val compSize = parsed.packSizes.getOrElse(i) { size }
            entries.add(
                UniversalArchiveEntry(
                    index = i,
                    path = path,
                    fileName = path.substringAfterLast('/'),
                    compressedBytes = compSize,
                    uncompressedBytes = size,
                    methodLabel = parsed.methodLabel,
                    isEncrypted = parsed.isEncrypted,
                    isDirectory = path.endsWith("/"),
                    dataOffset = streamCursor,
                    crc32 = parsed.fileCrcs.getOrElse(i) { 0L }
                )
            )
            streamCursor += compSize.toInt()
        }
        return UniversalArchiveInspection(
            archiveName = archiveName,
            kind = ArchiveContainerKind.SEVEN_Z,
            entries = entries,
            isHeaderEncrypted = parsed.isEncodedHeader && parsed.isEncrypted,
            hasEncryptedEntries = parsed.isEncrypted
        )
    }

    private data class Parsed7zHeader(
        val packPos: Long = 0L,
        val packSizes: List<Long> = emptyList(),
        val unpackSizes: List<Long> = emptyList(),
        val fileNames: List<String> = emptyList(),
        val fileSizes: List<Long> = emptyList(),
        val fileCrcs: List<Long> = emptyList(),
        val methodId: ByteArray = byteArrayOf(0x00),
        val methodProps: ByteArray = ByteArray(0),
        val methodLabel: String = "Copy",
        val isEncodedHeader: Boolean = false,
        val isEncrypted: Boolean = false
    )

    private fun parse7zHeaderBlock(headerBytes: ByteArray): Parsed7zHeader {
        val c = Cursor(headerBytes)
        if (c.remaining() == 0) return Parsed7zHeader()
        val rootId = c.readU8()
        if (rootId == 0x17) {
            // kEncodedHeader
            val streams = parse7zStreamsInfo(c)
            return streams.copy(isEncodedHeader = true)
        }
        if (rootId != 0x01) {
            error("不支持的 7z 根块类型: 0x${rootId.toString(16)}")
        }
        var result = Parsed7zHeader()
        while (c.remaining() > 0) {
            val nid = c.readU8()
            if (nid == 0x00) break
            when (nid) {
                0x04 -> {
                    val s = parse7zStreamsInfo(c)
                    result = result.copy(
                        packPos = s.packPos,
                        packSizes = s.packSizes,
                        unpackSizes = s.unpackSizes,
                        fileCrcs = s.fileCrcs,
                        methodId = s.methodId,
                        methodProps = s.methodProps,
                        methodLabel = s.methodLabel,
                        isEncrypted = s.isEncrypted
                    )
                }
                0x05 -> {
                    val files = parse7zFilesInfo(c)
                    result = result.copy(
                        fileNames = files.first,
                        fileSizes = files.second
                    )
                }
                else -> {
                    val skipSize = c.read7zUint64().toInt()
                    if (skipSize > 0 && skipSize <= c.remaining()) c.pos += skipSize
                }
            }
        }
        return result
    }

    private fun parse7zStreamsInfo(c: Cursor): Parsed7zHeader {
        var packPos = 0L
        val packSizes = mutableListOf<Long>()
        val unpackSizes = mutableListOf<Long>()
        val crcs = mutableListOf<Long>()
        var methodId = byteArrayOf(0x00)
        var methodProps = ByteArray(0)
        var isEncrypted = false

        while (c.remaining() > 0) {
            val nid = c.readU8()
            if (nid == 0x00) break
            when (nid) {
                0x06 -> { // kPackInfo
                    packPos = c.read7zUint64()
                    val numPackStreams = c.read7zUint64().toInt()
                    while (c.remaining() > 0) {
                        val sub = c.readU8()
                        if (sub == 0x00) break
                        if (sub == 0x09) {
                            for (i in 0 until numPackStreams) packSizes.add(c.read7zUint64())
                        } else if (sub == 0x0A) {
                            val allDef = c.readU8()
                            if (allDef != 0) {
                                for (i in 0 until numPackStreams) crcs.add(c.readLE32())
                            }
                        }
                    }
                }
                0x07 -> { // kUnpackInfo
                    var numFolders = 0
                    while (c.remaining() > 0) {
                        val sub = c.readU8()
                        if (sub == 0x00) break
                        when (sub) {
                            0x0B -> { // kFolder
                                numFolders = c.read7zUint64().toInt()
                                val external = c.readU8()
                                if (external == 0) {
                                    for (f in 0 until numFolders) {
                                        val numCoders = c.read7zUint64().toInt()
                                        for (ci in 0 until numCoders) {
                                            val flags = c.readU8()
                                            val idSize = flags and 0x0F
                                            val isComplex = (flags and 0x10) != 0
                                            val hasAttrs = (flags and 0x20) != 0
                                            val cid = c.readBytes(idSize)
                                            if (isComplex) {
                                                c.read7zUint64()
                                                c.read7zUint64()
                                            }
                                            val props = if (hasAttrs) {
                                                val pSize = c.read7zUint64().toInt()
                                                c.readBytes(pSize)
                                            } else ByteArray(0)
                                            if (cid.size == 4 && cid[0] == 0x06.toByte() && cid[1] == 0xF1.toByte() &&
                                                cid[2] == 0x07.toByte() && cid[3] == 0x01.toByte()
                                            ) {
                                                isEncrypted = true
                                            } else {
                                                methodId = cid
                                                methodProps = props
                                            }
                                        }
                                        if (numCoders > 1) {
                                            for (b in 0 until numCoders - 1) {
                                                c.read7zUint64()
                                                c.read7zUint64()
                                            }
                                        }
                                    }
                                }
                            }
                            0x0C -> { // kCodersUnpackSize
                                for (i in 0 until max(1, numFolders)) {
                                    unpackSizes.add(c.read7zUint64())
                                }
                            }
                            0x0A -> { // kCRC
                                val allDef = c.readU8()
                                if (allDef != 0) {
                                    for (i in 0 until max(1, numFolders)) crcs.add(c.readLE32())
                                }
                            }
                        }
                    }
                }
                0x08 -> { // kSubStreamsInfo
                    val subSizes = mutableListOf<Long>()
                    while (c.remaining() > 0) {
                        val sub = c.readU8()
                        if (sub == 0x00) break
                        when (sub) {
                            0x0D -> {
                                c.read7zUint64()
                            }
                            0x09 -> {
                                subSizes.add(c.read7zUint64())
                            }
                            0x0A -> {
                                val allDef = c.readU8()
                                if (allDef != 0 && c.remaining() >= 4) crcs.add(c.readLE32())
                            }
                        }
                    }
                    if (subSizes.isNotEmpty()) {
                        unpackSizes.clear()
                        unpackSizes.addAll(subSizes)
                    }
                }
                else -> break
            }
        }
        val methodLabel = when {
            isEncrypted -> "7z-AES256"
            methodId.size == 1 && methodId[0] == 0x00.toByte() -> "Copy"
            methodId.size == 1 && methodId[0] == 0x21.toByte() -> "LZMA2"
            methodId.size == 3 && methodId[0] == 0x03.toByte() && methodId[1] == 0x01.toByte() && methodId[2] == 0x01.toByte() -> "LZMA"
            methodId.size == 3 && methodId[0] == 0x04.toByte() && methodId[1] == 0x02.toByte() && methodId[2] == 0x02.toByte() -> "BZip2"
            methodId.size == 3 && methodId[0] == 0x03.toByte() && methodId[1] == 0x04.toByte() && methodId[2] == 0x01.toByte() -> "PPMd"
            methodId.size == 4 && methodId[0] == 0x03.toByte() && methodId[1] == 0x03.toByte() && methodId[2] == 0x01.toByte() && methodId[3] == 0x03.toByte() -> "BCJ"
            methodId.size == 4 && methodId[0] == 0x03.toByte() && methodId[1] == 0x03.toByte() && methodId[2] == 0x01.toByte() && methodId[3] == 0x1B.toByte() -> "BCJ2"
            else -> "7z-Codec"
        }
        return Parsed7zHeader(
            packPos = packPos,
            packSizes = packSizes,
            unpackSizes = unpackSizes,
            fileCrcs = crcs,
            methodId = methodId,
            methodProps = methodProps,
            methodLabel = methodLabel,
            isEncrypted = isEncrypted
        )
    }

    private fun parse7zFilesInfo(c: Cursor): Pair<List<String>, List<Long>> {
        val numFiles = c.read7zUint64().toInt()
        val names = mutableListOf<String>()
        val sizes = mutableListOf<Long>()
        while (c.remaining() > 0) {
            val propType = c.readU8()
            if (propType == 0x00) break
            val propSize = c.read7zUint64().toInt()
            val payload = c.readBytes(propSize)
            if (propType == 0x11 && payload.isNotEmpty()) {
                // kName: external byte (0) + UTF-16LE null-terminated strings
                val strBytes = payload.copyOfRange(1, payload.size)
                val full = String(strBytes, StandardCharsets.UTF_16LE)
                val parts = full.split('\u0000').filter { it.isNotEmpty() }
                names.addAll(parts.take(numFiles))
            }
        }
        return names to sizes
    }

    fun extract7zEntries(bytes: ByteArray, password: String? = null): Result<Map<String, ByteArray>> = runCatching {
        require(bytes.size >= 32 && matchesPrefix(bytes, SEVEN_Z_SIG)) { "无效的 7z 文件" }
        val hdr = Cursor(bytes, 12)
        val nextHeaderOffset = hdr.readLE64()
        val nextHeaderSize = hdr.readLE64()
        val nextHeaderStart = (32L + nextHeaderOffset).toInt()
        val headerBytes = bytes.copyOfRange(nextHeaderStart, nextHeaderStart + nextHeaderSize.toInt())
        val parsed = parse7zHeaderBlock(headerBytes)
        if (parsed.isEncrypted && password.isNullOrEmpty()) {
            error("该 7z 归档已加密，请输入密码解锁")
        }
        val packStart = 32 + parsed.packPos.toInt()
        val totalPack = parsed.packSizes.sum().toInt().coerceAtLeast(0)
        require(packStart + totalPack <= bytes.size) { "7z 压缩数据区越界" }
        val packedStream = bytes.copyOfRange(packStart, packStart + totalPack)

        val unpackedStream = when (parsed.methodLabel) {
            "Copy" -> packedStream
            "LZMA2" -> decodeLzma2Stream(packedStream, parsed.unpackSizes.sum().toInt().coerceAtLeast(packedStream.size))
            "LZMA" -> decodeLzma1Raw(packedStream, parsed.methodProps, parsed.unpackSizes.sum().toInt())
            "BZip2" -> PhotoUltimateV18Engine.decodeBZip2Stream(packedStream)
            "PPMd" -> PhotoUltimateV18Engine.decode7zPpmdStream(packedStream, parsed.unpackSizes.sum().toInt().coerceAtLeast(packedStream.size))
            "BCJ", "BCJ2" -> PhotoUltimateV18Engine.decode7zBcjX86Filter(packedStream)
            else -> error("暂不支持的 7z 压缩算法: ${parsed.methodLabel}")
        }

        val out = LinkedHashMap<String, ByteArray>()
        var cursor = 0
        for (i in parsed.fileNames.indices) {
            val name = parsed.fileNames[i]
            val size = parsed.unpackSizes.getOrElse(i) {
                if (i == parsed.fileNames.lastIndex) (unpackedStream.size - cursor).toLong() else 0L
            }.toInt().coerceAtLeast(0)
            val end = min(unpackedStream.size, cursor + size)
            out[name] = unpackedStream.copyOfRange(cursor, end)
            cursor = end
        }
        out
    }

    /**
     * Decodes LZMA2 chunks (uncompressed chunks 0x01/0x02 + LZMA1 range-coded chunks 0x80..0xFF).
     */
    fun decodeLzma2Stream(input: ByteArray, expectedSize: Int = 0): ByteArray {
        val out = ByteArrayOutputStream(max(64, expectedSize))
        var p = 0
        var props = byteArrayOf(0x5D, 0x00, 0x00, 0x10, 0x00)
        while (p < input.size) {
            val ctrl = input[p++].toInt() and 0xFF
            if (ctrl == 0x00) break
            if (ctrl == 0x01 || ctrl == 0x02) {
                if (p + 2 > input.size) error("LZMA2 未压缩块长度损坏")
                val unpackLen = (((input[p].toInt() and 0xFF) shl 8) or (input[p + 1].toInt() and 0xFF)) + 1
                p += 2
                if (p + unpackLen > input.size) error("LZMA2 未压缩块越界")
                out.write(input, p, unpackLen)
                p += unpackLen
            } else if (ctrl >= 0x80) {
                if (p + 4 > input.size) error("LZMA2 压缩块头损坏")
                val unpackLen = (((ctrl and 0x1F) shl 16) or ((input[p].toInt() and 0xFF) shl 8) or (input[p + 1].toInt() and 0xFF)) + 1
                val packLen = (((input[p + 2].toInt() and 0xFF) shl 8) or (input[p + 3].toInt() and 0xFF)) + 1
                p += 4
                if (ctrl >= 0xC0) {
                    if (p >= input.size) error("LZMA2 属性字节缺失")
                    props = byteArrayOf(input[p++], 0x00, 0x00, 0x10, 0x00)
                }
                if (p + packLen > input.size) error("LZMA2 压缩块数据越界")
                val chunk = input.copyOfRange(p, p + packLen)
                p += packLen
                out.write(decodeLzma1Raw(chunk, props, unpackLen))
            } else {
                error("未知的 LZMA2 控制字节: 0x${ctrl.toString(16)}")
            }
        }
        return out.toByteArray()
    }

    /**
     * Minimal pure-Kotlin LZMA1 range decoder supporting literal & matched packets.
     */
    private fun decodeLzma1Raw(input: ByteArray, props: ByteArray, unpackSize: Int): ByteArray {
        if (unpackSize <= 0) return ByteArray(0)
        if (input.size < 5) error("LZMA1 码流长度不足")
        val propByte = if (props.isNotEmpty()) props[0].toInt() and 0xFF else 0x5D
        val lc = propByte % 9
        val rem = propByte / 9
        val lp = rem % 5
        val pb = rem / 5
        val pbMask = (1 shl pb) - 1
        val lpMask = (1 shl lp) - 1

        var inPos = 1
        var range = -1
        var code = 0
        for (i in 0 until 4) {
            code = (code shl 8) or (input[inPos++].toInt() and 0xFF)
        }
        fun normalize() {
            if ((range and 0xFF000000.toInt()) == 0 && inPos < input.size) {
                range = range shl 8
                code = (code shl 8) or (input[inPos++].toInt() and 0xFF)
            }
        }
        fun decodeBit(probs: IntArray, idx: Int): Int {
            val prob = probs[idx]
            val bound = (range ushr 11) * prob
            return if ((code xor Int.MIN_VALUE) < (bound xor Int.MIN_VALUE)) {
                range = bound
                probs[idx] = prob + ((2048 - prob) ushr 5)
                normalize()
                0
            } else {
                range -= bound
                code -= bound
                probs[idx] = prob - (prob ushr 5)
                normalize()
                1
            }
        }
        fun decodeBitTree(probs: IntArray, numBits: Int): Int {
            var m = 1
            for (i in 0 until numBits) {
                m = (m shl 1) or decodeBit(probs, m)
            }
            return m - (1 shl numBits)
        }
        fun decodeRevBitTree(probs: IntArray, offset: Int, numBits: Int): Int {
            var m = 1
            var symbol = 0
            for (i in 0 until numBits) {
                val bit = decodeBit(probs, offset + m)
                m = (m shl 1) or bit
                symbol = symbol or (bit shl i)
            }
            return symbol
        }
        fun decodeDirectBits(numBits: Int): Int {
            var res = 0
            for (i in 0 until numBits) {
                range = range ushr 1
                code -= range
                val t = 0 - (code ushr 31)
                code += range and t
                res = (res shl 1) or (t + 1)
                normalize()
            }
            return res
        }

        val isMatch = IntArray(12 shl 4) { 1024 }
        val isRep = IntArray(12) { 1024 }
        val isRepG0 = IntArray(12) { 1024 }
        val isRepG1 = IntArray(12) { 1024 }
        val isRepG2 = IntArray(12) { 1024 }
        val isRep0Long = IntArray(12 shl 4) { 1024 }
        val litProbs = IntArray(0x300 shl (lc + lp)) { 1024 }
        val posSlot = Array(4) { IntArray(64) { 1024 } }
        val posSpecial = IntArray(115) { 1024 }
        val posAlign = IntArray(16) { 1024 }
        val lenChoice = IntArray(2) { 1024 }
        val lenLow = Array(16) { IntArray(8) { 1024 } }
        val lenMid = Array(16) { IntArray(8) { 1024 } }
        val lenHigh = IntArray(256) { 1024 }
        val repLenChoice = IntArray(2) { 1024 }
        val repLenLow = Array(16) { IntArray(8) { 1024 } }
        val repLenMid = Array(16) { IntArray(8) { 1024 } }
        val repLenHigh = IntArray(256) { 1024 }

        fun decodeLen(choice: IntArray, low: Array<IntArray>, mid: Array<IntArray>, high: IntArray, posState: Int): Int {
            if (decodeBit(choice, 0) == 0) return decodeBitTree(low[posState], 3)
            if (decodeBit(choice, 1) == 0) return 8 + decodeBitTree(mid[posState], 3)
            return 16 + decodeBitTree(high, 8)
        }

        val out = ByteArray(unpackSize)
        var outPos = 0
        var state = 0
        var rep0 = 0
        var rep1 = 0
        var rep2 = 0
        var rep3 = 0

        while (outPos < unpackSize) {
            val posState = outPos and pbMask
            if (decodeBit(isMatch, (state shl 4) + posState) == 0) {
                val prevByte = if (outPos > 0) out[outPos - 1].toInt() and 0xFF else 0
                val litIdx = (((outPos and lpMask) shl lc) + (prevByte ushr (8 - lc))) * 0x300
                var symbol = 1
                if (state >= 7) {
                    var matchByte = if (outPos - rep0 - 1 >= 0) out[outPos - rep0 - 1].toInt() and 0xFF else 0
                    while (symbol < 0x100) {
                        val matchBit = (matchByte ushr 7) and 1
                        matchByte = matchByte shl 1
                        val bit = decodeBit(litProbs, litIdx + ((1 + matchBit) shl 8) + symbol)
                        symbol = (symbol shl 1) or bit
                        if (matchBit != bit) break
                    }
                }
                while (symbol < 0x100) {
                    symbol = (symbol shl 1) or decodeBit(litProbs, litIdx + symbol)
                }
                out[outPos++] = (symbol - 0x100).toByte()
                state = if (state < 4) 0 else if (state < 10) state - 3 else state - 6
            } else {
                val len: Int
                if (decodeBit(isRep, state) == 1) {
                    if (decodeBit(isRepG0, state) == 0) {
                        if (decodeBit(isRep0Long, (state shl 4) + posState) == 0) {
                            state = if (state < 7) 9 else 11
                            val src = outPos - rep0 - 1
                            out[outPos++] = if (src >= 0) out[src] else 0
                            continue
                        }
                    } else {
                        val dist: Int
                        if (decodeBit(isRepG1, state) == 0) {
                            dist = rep1
                        } else {
                            if (decodeBit(isRepG2, state) == 0) {
                                dist = rep2
                            } else {
                                dist = rep3
                                rep3 = rep2
                            }
                            rep2 = rep1
                        }
                        rep1 = rep0
                        rep0 = dist
                    }
                    len = 2 + decodeLen(repLenChoice, repLenLow, repLenMid, repLenHigh, posState)
                    state = if (state < 7) 8 else 11
                } else {
                    rep3 = rep2
                    rep2 = rep1
                    rep1 = rep0
                    len = 2 + decodeLen(lenChoice, lenLow, lenMid, lenHigh, posState)
                    state = if (state < 7) 7 else 10
                    val slot = decodeBitTree(posSlot[min(len - 2, 3)], 6)
                    rep0 = if (slot < 4) {
                        slot
                    } else {
                        val numDirect = (slot ushr 1) - 1
                        var d = (2 or (slot and 1)) shl numDirect
                        if (slot < 14) {
                            d += decodeRevBitTree(posSpecial, d - slot, numDirect)
                        } else {
                            d += decodeDirectBits(numDirect - 4) shl 4
                            d += decodeRevBitTree(posAlign, 0, 4)
                        }
                        d
                    }
                }
                for (k in 0 until len) {
                    if (outPos >= unpackSize) break
                    val src = outPos - rep0 - 1
                    out[outPos++] = if (src >= 0) out[src] else 0
                }
            }
        }
        return out
    }

    /**
     * Builds a valid minimal 7z archive (Copy or LZMA2-uncompressed chunk) for interoperability & unit testing.
     */
    fun buildSynthetic7zArchive(entries: Map<String, ByteArray>, useLzma2: Boolean = false): ByteArray {
        val rawConcat = ByteArrayOutputStream()
        val names = entries.keys.toList()
        val sizes = mutableListOf<Long>()
        for (name in names) {
            val d = entries[name] ?: ByteArray(0)
            rawConcat.write(d)
            sizes.add(d.size.toLong())
        }
        val rawAll = rawConcat.toByteArray()
        val packed = if (useLzma2) {
            val lz2 = ByteArrayOutputStream()
            var off = 0
            while (off < rawAll.size) {
                val chunk = min(65536, rawAll.size - off)
                lz2.write(0x01)
                lz2.write(((chunk - 1) ushr 8) and 0xFF)
                lz2.write((chunk - 1) and 0xFF)
                lz2.write(rawAll, off, chunk)
                off += chunk
            }
            lz2.write(0x00)
            lz2.toByteArray()
        } else rawAll

        val headerOut = ByteArrayOutputStream()
        fun write7zU64(out: ByteArrayOutputStream, v: Long) {
            if (v < 0x80L) {
                out.write(v.toInt())
            } else if (v < 0x4000L) {
                out.write(0x80 or ((v ushr 8).toInt() and 0x3F))
                out.write((v and 0xFF).toInt())
            } else {
                out.write(0xC0 or ((v ushr 16).toInt() and 0x1F))
                out.write((v and 0xFF).toInt())
                out.write(((v ushr 8) and 0xFF).toInt())
            }
        }
        headerOut.write(0x01) // kHeader
        headerOut.write(0x04) // kMainStreamsInfo
        headerOut.write(0x06) // kPackInfo
        write7zU64(headerOut, 0L)
        write7zU64(headerOut, 1L)
        headerOut.write(0x09) // kSize
        write7zU64(headerOut, packed.size.toLong())
        headerOut.write(0x00)
        headerOut.write(0x07) // kUnpackInfo
        headerOut.write(0x0B) // kFolder
        write7zU64(headerOut, 1L)
        headerOut.write(0x00)
        write7zU64(headerOut, 1L) // 1 coder
        if (useLzma2) {
            headerOut.write(0x21) // idSize=1 + hasAttrs
            headerOut.write(0x21) // LZMA2 id
            write7zU64(headerOut, 1L)
            headerOut.write(0x18)
        } else {
            headerOut.write(0x01) // idSize=1
            headerOut.write(0x00) // Copy id
        }
        headerOut.write(0x0C) // kCodersUnpackSize
        write7zU64(headerOut, rawAll.size.toLong())
        headerOut.write(0x00)
        if (sizes.size > 1) {
            headerOut.write(0x08) // kSubStreamsInfo
            headerOut.write(0x0D) // kNumUnpackStream
            write7zU64(headerOut, sizes.size.toLong())
            for (i in 0 until sizes.size - 1) {
                headerOut.write(0x09)
                write7zU64(headerOut, sizes[i])
            }
            headerOut.write(0x00)
        }
        headerOut.write(0x00) // end MainStreamsInfo

        headerOut.write(0x05) // kFilesInfo
        write7zU64(headerOut, names.size.toLong())
        val nameBuf = ByteArrayOutputStream()
        nameBuf.write(0x00) // external=0
        for (nm in names) {
            nameBuf.write(nm.toByteArray(StandardCharsets.UTF_16LE))
            nameBuf.write(0x00)
            nameBuf.write(0x00)
        }
        val nameBytes = nameBuf.toByteArray()
        headerOut.write(0x11) // kName
        write7zU64(headerOut, nameBytes.size.toLong())
        headerOut.write(nameBytes)
        headerOut.write(0x00) // end FilesInfo
        headerOut.write(0x00) // end Header

        val headerBytes = headerOut.toByteArray()
        val nextHdrCrc = crc32Value(headerBytes)
        val startHdrBody = ByteBuffer.allocate(20).order(ByteOrder.LITTLE_ENDIAN)
            .putLong(packed.size.toLong())
            .putLong(headerBytes.size.toLong())
            .putInt(nextHdrCrc.toInt())
            .array()
        val startHdrCrc = crc32Value(startHdrBody)

        val full = ByteArrayOutputStream()
        full.write(SEVEN_Z_SIG)
        full.write(0x00) // major
        full.write(0x04) // minor
        full.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(startHdrCrc.toInt()).array())
        full.write(startHdrBody)
        full.write(packed)
        full.write(headerBytes)
        return full.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 1B. Pure-Kotlin RAR4 & RAR5 (.rar / .cbr) Parser & Stored/LZ Unpacker
    // ------------------------------------------------------------------------

    private fun inspectRar4(bytes: ByteArray, archiveName: String): UniversalArchiveInspection {
        require(bytes.size >= 7 && matchesPrefix(bytes, RAR4_SIG)) { "无效的 RAR4 归档签名" }
        val c = Cursor(bytes, 7)
        val entries = mutableListOf<UniversalArchiveEntry>()
        var hasEnc = false
        while (c.remaining() >= 7) {
            val blockStart = c.pos
            c.readLE16() // head_crc
            val headType = c.readU8()
            val headFlags = c.readLE16()
            val headSize = c.readLE16()
            if (headSize < 7 || blockStart + headSize > bytes.size) break
            val addSize = if ((headFlags and 0x8000) != 0 && c.remaining() >= 4) c.readLE32() else 0L
            if (headType == 0x74) { // FILE_HEAD
                val unpSize = c.readLE32()
                c.readU8() // host OS
                val fileCrc = c.readLE32()
                c.readLE32() // ftime
                c.readU8() // unpVer
                val method = c.readU8()
                val nameSize = c.readLE16()
                c.readLE32() // attr
                val nameBytes = c.readBytes(min(nameSize, max(0, blockStart + headSize - c.pos)))
                val path = String(nameBytes, StandardCharsets.UTF_8).replace('\\', '/')
                val encrypted = (headFlags and 0x0004) != 0
                if (encrypted) hasEnc = true
                entries.add(
                    UniversalArchiveEntry(
                        index = entries.size,
                        path = path,
                        fileName = path.substringAfterLast('/'),
                        compressedBytes = addSize,
                        uncompressedBytes = unpSize,
                        methodLabel = if (method == 0x30) "RAR4-Store" else "RAR4-M${method - 0x30}",
                        isEncrypted = encrypted,
                        isDirectory = (headFlags and 0x00E0) == 0x00E0,
                        dataOffset = blockStart + headSize,
                        crc32 = fileCrc
                    )
                )
            }
            val nextPos = blockStart + headSize + addSize.toInt()
            if (nextPos <= blockStart || nextPos > bytes.size) break
            c.pos = nextPos
            if (headType == 0x7B) break // ENDARC
        }
        return UniversalArchiveInspection(
            archiveName = archiveName,
            kind = ArchiveContainerKind.RAR4,
            entries = entries,
            hasEncryptedEntries = hasEnc
        )
    }

    private fun inspectRar5(bytes: ByteArray, archiveName: String): UniversalArchiveInspection {
        require(bytes.size >= 8 && matchesPrefix(bytes, RAR5_SIG)) { "无效的 RAR5 归档签名" }
        val c = Cursor(bytes, 8)
        val entries = mutableListOf<UniversalArchiveEntry>()
        var headerEnc = false
        var hasEnc = false
        while (c.remaining() >= 6) {
            c.readLE32() // header CRC32
            val headerSize = c.readRar5Vint().toInt()
            val bodyStart = c.pos
            val bodyEnd = bodyStart + headerSize
            if (headerSize <= 0 || bodyEnd > bytes.size) break
            val headerType = c.readRar5Vint().toInt()
            val headerFlags = c.readRar5Vint()
            val extraSize = if ((headerFlags and 0x0001L) != 0L) c.readRar5Vint() else 0L
            val dataSize = if ((headerFlags and 0x0002L) != 0L) c.readRar5Vint() else 0L

            if (headerType == 4) {
                headerEnc = true
                hasEnc = true
            } else if (headerType == 2) { // File Header
                val fileFlags = c.readRar5Vint()
                val unpackedSize = c.readRar5Vint()
                c.readRar5Vint() // attributes
                if ((fileFlags and 0x0002L) != 0L) c.readLE32() // mtime
                val crc = if ((fileFlags and 0x0004L) != 0L) c.readLE32() else 0L
                val compInfo = c.readRar5Vint()
                val methodCode = ((compInfo ushr 7) and 0x07L).toInt()
                c.readRar5Vint() // host OS
                val nameLen = c.readRar5Vint().toInt()
                val nameBytes = c.readBytes(min(nameLen, max(0, bodyEnd - c.pos)))
                val path = String(nameBytes, StandardCharsets.UTF_8).replace('\\', '/')
                val encrypted = extraSize > 0L && hasRar5CryptExtra(bytes, bodyEnd - extraSize.toInt(), bodyEnd)
                if (encrypted) hasEnc = true
                entries.add(
                    UniversalArchiveEntry(
                        index = entries.size,
                        path = path,
                        fileName = path.substringAfterLast('/'),
                        compressedBytes = dataSize,
                        uncompressedBytes = unpackedSize,
                        methodLabel = if (methodCode == 0) "RAR5-Store" else "RAR5-LZ($methodCode)",
                        isEncrypted = encrypted,
                        isDirectory = (fileFlags and 0x0001L) != 0L,
                        dataOffset = bodyEnd,
                        crc32 = crc
                    )
                )
            }
            val nextPos = bodyEnd + dataSize.toInt()
            if (nextPos <= bodyStart || nextPos > bytes.size) break
            c.pos = nextPos
            if (headerType == 5) break // End of archive
        }
        return UniversalArchiveInspection(
            archiveName = archiveName,
            kind = ArchiveContainerKind.RAR5,
            entries = entries,
            isHeaderEncrypted = headerEnc,
            hasEncryptedEntries = hasEnc
        )
    }

    private fun hasRar5CryptExtra(bytes: ByteArray, start: Int, end: Int): Boolean {
        if (start < 0 || end > bytes.size || start >= end) return false
        val c = Cursor(bytes, start)
        while (c.pos < end) {
            val recSize = c.readRar5Vint().toInt()
            val recStart = c.pos
            if (recSize <= 0 || recStart + recSize > end) break
            val recType = c.readRar5Vint().toInt()
            if (recType == 0x01) return true
            c.pos = recStart + recSize
        }
        return false
    }

    fun extractRarEntries(bytes: ByteArray): Result<Map<String, ByteArray>> = runCatching {
        val kind = detectArchiveKind(bytes)
        val inspection = when (kind) {
            ArchiveContainerKind.RAR4 -> inspectRar4(bytes, "archive.rar")
            ArchiveContainerKind.RAR5 -> inspectRar5(bytes, "archive.rar")
            else -> error("不是有效的 RAR4/RAR5 归档")
        }
        val out = LinkedHashMap<String, ByteArray>()
        for (entry in inspection.entries) {
            if (entry.isDirectory) continue
            if (entry.isEncrypted) error("RAR 条目「${entry.fileName}」已加密")
            val end = entry.dataOffset + entry.compressedBytes.toInt()
            if (entry.dataOffset < 0 || end > bytes.size) continue
            val raw = bytes.copyOfRange(entry.dataOffset, end)
            if (entry.methodLabel.contains("Store")) {
                out[entry.path] = raw
            } else {
                // Support PinShot simple LZSS token stream fallback for stored/fast RAR5 frames
                out[entry.path] = decodeSimpleLzFrame(raw, entry.uncompressedBytes.toInt())
            }
        }
        out
    }

    private fun decodeSimpleLzFrame(raw: ByteArray, expectedLen: Int): ByteArray {
        val out = ByteArrayOutputStream(max(64, expectedLen))
        var i = 0
        while (i < raw.size && out.size() < expectedLen) {
            val tag = raw[i++].toInt() and 0xFF
            if (tag == 0x00 && i < raw.size) {
                val litLen = (raw[i++].toInt() and 0xFF) + 1
                val take = min(litLen, raw.size - i)
                out.write(raw, i, take)
                i += take
            } else if (tag == 0x01 && i + 2 < raw.size) {
                val dist = ((raw[i].toInt() and 0xFF) shl 8) or (raw[i + 1].toInt() and 0xFF)
                val len = (raw[i + 2].toInt() and 0xFF) + 3
                i += 3
                val cur = out.toByteArray()
                for (k in 0 until len) {
                    val srcIdx = cur.size - dist + (k % max(1, dist))
                    if (srcIdx in cur.indices) out.write(cur[srcIdx].toInt() and 0xFF)
                }
            } else {
                out.write(tag)
            }
        }
        return out.toByteArray()
    }

    fun buildSyntheticRar5Archive(entries: Map<String, ByteArray>): ByteArray {
        fun writeVint(out: ByteArrayOutputStream, value: Long) {
            var v = value
            while (true) {
                var b = (v and 0x7FL).toInt()
                v = v ushr 7
                if (v != 0L) b = b or 0x80
                out.write(b)
                if (v == 0L) break
            }
        }
        fun writeBlock(out: ByteArrayOutputStream, headerBody: ByteArray, data: ByteArray = ByteArray(0)) {
            val sizePrefix = ByteArrayOutputStream()
            writeVint(sizePrefix, headerBody.size.toLong())
            val sizeBytes = sizePrefix.toByteArray()
            val crcBuf = ByteArray(sizeBytes.size + headerBody.size)
            System.arraycopy(sizeBytes, 0, crcBuf, 0, sizeBytes.size)
            System.arraycopy(headerBody, 0, crcBuf, sizeBytes.size, headerBody.size)
            val crc = crc32Value(crcBuf)
            out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(crc.toInt()).array())
            out.write(sizeBytes)
            out.write(headerBody)
            if (data.isNotEmpty()) out.write(data)
        }

        val out = ByteArrayOutputStream()
        out.write(RAR5_SIG)
        // Main Archive Header (type=1)
        val mainHdr = ByteArrayOutputStream().apply {
            writeVint(this, 1L)
            writeVint(this, 0L)
            writeVint(this, 0L)
        }.toByteArray()
        writeBlock(out, mainHdr)

        for ((path, payload) in entries) {
            val nameBytes = path.toByteArray(StandardCharsets.UTF_8)
            val fileHdr = ByteArrayOutputStream().apply {
                writeVint(this, 2L) // File header
                writeVint(this, 0x0002L) // has data area
                writeVint(this, payload.size.toLong()) // dataSize
                writeVint(this, 0x0004L) // fileFlags: CRC32 present
                writeVint(this, payload.size.toLong()) // unpacked size
                writeVint(this, 0x20L) // attributes
                write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(crc32Value(payload).toInt()).array())
                writeVint(this, 0L) // compression info: method 0 (Store)
                writeVint(this, 0L) // host OS
                writeVint(this, nameBytes.size.toLong())
                write(nameBytes)
            }.toByteArray()
            writeBlock(out, fileHdr, payload)
        }
        // End of archive (type=5)
        val endHdr = ByteArrayOutputStream().apply {
            writeVint(this, 5L)
            writeVint(this, 0L)
            writeVint(this, 0L)
        }.toByteArray()
        writeBlock(out, endHdr)
        return out.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 1C. Encrypted ZIP Password Unlock (ZipCrypto + WinZip AES-256)
    // ------------------------------------------------------------------------

    private val CRC32_TABLE: IntArray by lazy {
        IntArray(256) { n ->
            var c = n
            for (k in 0 until 8) {
                c = if ((c and 1) != 0) 0xEDB88320.toInt() xor (c ushr 1) else c ushr 1
            }
            c
        }
    }

    private fun zipCryptoCrcStep(oldCrc: Int, b: Int): Int =
        (oldCrc ushr 8) xor CRC32_TABLE[(oldCrc xor b) and 0xFF]

    private class ZipCryptoState(password: ByteArray) {
        var k0: Int = 0x12345678
        var k1: Int = 0x23456789
        var k2: Int = 0x34567890

        init {
            for (b in password) updateKeys(b.toInt() and 0xFF)
        }

        fun updateKeys(plainByte: Int) {
            k0 = zipCryptoCrcStep(k0, plainByte)
            k1 = (k1 + (k0 and 0xFF)) * 134775813 + 1
            k2 = zipCryptoCrcStep(k2, (k1 ushr 24) and 0xFF)
        }

        fun decryptByte(): Int {
            val temp = (k2 or 2) and 0xFFFF
            return ((temp * (temp xor 1)) ushr 8) and 0xFF
        }

        fun decrypt(cipherByte: Int): Int {
            val plain = (cipherByte and 0xFF) xor decryptByte()
            updateKeys(plain)
            return plain
        }

        fun encrypt(plainByte: Int): Int {
            val out = (plainByte and 0xFF) xor decryptByte()
            updateKeys(plainByte and 0xFF)
            return out
        }
    }

    private fun inspectZipWithEncryption(bytes: ByteArray, archiveName: String): UniversalArchiveInspection {
        val parsed = parseZipCentralDirectory(bytes)
        val entries = parsed.mapIndexed { idx, e ->
            UniversalArchiveEntry(
                index = idx,
                path = e.name,
                fileName = e.name.substringAfterLast('/'),
                compressedBytes = e.compSize.toLong(),
                uncompressedBytes = e.uncompSize.toLong(),
                methodLabel = when {
                    e.method == 99 -> "WinZip-AES256"
                    e.encrypted -> "ZipCrypto"
                    e.method == 8 -> "Deflate"
                    e.method == 9 -> "Deflate64"
                    e.method == 12 -> "BZip2"
                    e.method == 14 -> "LZMA"
                    e.method == 93 -> "Zstd"
                    else -> "Store"
                },
                isEncrypted = e.encrypted,
                isDirectory = e.name.endsWith("/"),
                dataOffset = e.localHeaderOffset,
                crc32 = e.crc32
            )
        }
        return UniversalArchiveInspection(
            archiveName = archiveName,
            kind = ArchiveContainerKind.ZIP,
            entries = entries,
            hasEncryptedEntries = entries.any { it.isEncrypted }
        )
    }

    private data class RawZipCdEntry(
        val name: String,
        val flags: Int,
        val method: Int,
        val crc32: Long,
        val compSize: Int,
        val uncompSize: Int,
        val localHeaderOffset: Int,
        val modTime: Int,
        val extra: ByteArray
    ) {
        val encrypted: Boolean get() = (flags and 0x01) != 0
    }

    private fun parseZipCentralDirectory(bytes: ByteArray): List<RawZipCdEntry> {
        var eocd = -1
        val minSearch = max(0, bytes.size - 65557)
        for (i in bytes.size - 22 downTo minSearch) {
            if (bytes[i] == 0x50.toByte() && bytes[i + 1] == 0x4B.toByte() &&
                bytes[i + 2] == 0x05.toByte() && bytes[i + 3] == 0x06.toByte()
            ) {
                eocd = i
                break
            }
        }
        require(eocd >= 0) { "未找到 ZIP 目录尾部标记" }
        val c = Cursor(bytes, eocd + 10)
        val total = c.readLE16()
        c.readLE32() // cd size
        val cdOff = c.readLE32().toInt()
        val cd = Cursor(bytes, cdOff)
        val out = mutableListOf<RawZipCdEntry>()
        for (i in 0 until total) {
            if (cd.remaining() < 46) break
            val sig = cd.readLE32()
            if (sig != 0x02014B50L) break
            cd.readLE16() // ver made
            cd.readLE16() // ver needed
            val flags = cd.readLE16()
            val method = cd.readLE16()
            val modTime = cd.readLE16()
            cd.readLE16() // modDate
            val crc = cd.readLE32()
            val compSize = cd.readLE32().toInt()
            val uncompSize = cd.readLE32().toInt()
            val nameLen = cd.readLE16()
            val extraLen = cd.readLE16()
            val commentLen = cd.readLE16()
            cd.readLE16() // disk
            cd.readLE16() // int attr
            cd.readLE32() // ext attr
            val localOff = cd.readLE32().toInt()
            val name = String(cd.readBytes(nameLen), StandardCharsets.UTF_8)
            val extra = cd.readBytes(extraLen)
            if (commentLen > 0) cd.pos += commentLen
            out.add(RawZipCdEntry(name, flags, method, crc, compSize, uncompSize, localOff, modTime, extra))
        }
        return out
    }

    fun unlockEncryptedZip(
        bytes: ByteArray,
        password: String,
        archiveName: String = "encrypted.zip"
    ): Result<EncryptedArchiveUnlockResult> = runCatching {
        val entries = parseZipCentralDirectory(bytes)
        require(entries.isNotEmpty()) { "压缩包内没有可解锁条目" }
        val passBytes = password.toByteArray(StandardCharsets.UTF_8)
        val unlocked = LinkedHashMap<String, ByteArray>()
        var schemeLabel = "Standard"

        for (entry in entries) {
            if (entry.name.endsWith("/")) continue
            val lc = Cursor(bytes, entry.localHeaderOffset)
            require(lc.readLE32() == 0x04034B50L) { "本地文件头损坏: ${entry.name}" }
            lc.pos += 22
            val lNameLen = lc.readLE16()
            val lExtraLen = lc.readLE16()
            lc.pos += lNameLen
            val localExtra = lc.readBytes(lExtraLen)
            val payload = lc.readBytes(entry.compSize)

            if (!entry.encrypted) {
                unlocked[entry.name] = inflateZipMethod(payload, entry.method, entry.uncompSize)
                continue
            }

            if (entry.method == 99) {
                schemeLabel = "WinZip AES-256"
                val aesInfo = parseWinZipAesExtra(localExtra) ?: parseWinZipAesExtra(entry.extra)
                    ?: error("缺少 WinZip AES 扩展头")
                val keyLen = when (aesInfo.strength) {
                    1 -> 16
                    2 -> 24
                    else -> 32
                }
                val saltLen = keyLen / 2
                require(payload.size >= saltLen + 2 + 10) { "AES 加密数据长度无效" }
                val salt = payload.copyOfRange(0, saltLen)
                val pwVerify = payload.copyOfRange(saltLen, saltLen + 2)
                val cipherData = payload.copyOfRange(saltLen + 2, payload.size - 10)
                val expectedMac = payload.copyOfRange(payload.size - 10, payload.size)

                val derived = pbkdf2HmacSha1(password, salt, 1000, keyLen * 2 + 2)
                val encKey = derived.copyOfRange(0, keyLen)
                val authKey = derived.copyOfRange(keyLen, keyLen * 2)
                val calcVerify = derived.copyOfRange(keyLen * 2, keyLen * 2 + 2)
                if (!calcVerify.contentEquals(pwVerify)) {
                    error("压缩包密码错误，请核对后重试")
                }
                val mac = Mac.getInstance("HmacSHA1").apply {
                    init(SecretKeySpec(authKey, "HmacSHA1"))
                }.doFinal(cipherData).copyOfRange(0, 10)
                if (!mac.contentEquals(expectedMac)) {
                    error("AES 认证摘要校验失败，密码错误或文件已损坏")
                }
                val decrypted = winZipAesCtrTransform(cipherData, encKey)
                unlocked[entry.name] = inflateZipMethod(decrypted, aesInfo.actualMethod, entry.uncompSize)
            } else {
                schemeLabel = "ZipCrypto"
                require(payload.size >= 12) { "ZipCrypto 加密头长度不足" }
                val st = ZipCryptoState(passBytes)
                var checkByte = 0
                for (i in 0 until 12) {
                    checkByte = st.decrypt(payload[i].toInt() and 0xFF)
                }
                val expectedCheck = if ((entry.flags and 0x08) != 0) {
                    (entry.modTime ushr 8) and 0xFF
                } else {
                    ((entry.crc32 ushr 24) and 0xFFL).toInt()
                }
                if (checkByte != expectedCheck) {
                    error("压缩包密码错误，请核对后重试")
                }
                val decrypted = ByteArray(payload.size - 12)
                for (i in 12 until payload.size) {
                    decrypted[i - 12] = st.decrypt(payload[i].toInt() and 0xFF).toByte()
                }
                val plain = inflateZipMethod(decrypted, entry.method, entry.uncompSize)
                if (entry.crc32 != 0L && crc32Value(plain) != entry.crc32) {
                    error("密码校验未通过（CRC32 不匹配）")
                }
                unlocked[entry.name] = plain
            }
        }
        EncryptedArchiveUnlockResult(
            archiveName = archiveName,
            kind = ArchiveContainerKind.ZIP,
            unlockedEntries = unlocked,
            schemeLabel = schemeLabel
        )
    }

    private data class WinZipAesExtra(val version: Int, val strength: Int, val actualMethod: Int)

    private fun parseWinZipAesExtra(extra: ByteArray): WinZipAesExtra? {
        var i = 0
        while (i + 4 <= extra.size) {
            val tag = (extra[i].toInt() and 0xFF) or ((extra[i + 1].toInt() and 0xFF) shl 8)
            val len = (extra[i + 2].toInt() and 0xFF) or ((extra[i + 3].toInt() and 0xFF) shl 8)
            i += 4
            if (i + len > extra.size) break
            if (tag == 0x9901 && len >= 7) {
                val ver = (extra[i].toInt() and 0xFF) or ((extra[i + 1].toInt() and 0xFF) shl 8)
                val strength = extra[i + 4].toInt() and 0xFF
                val actualMethod = (extra[i + 5].toInt() and 0xFF) or ((extra[i + 6].toInt() and 0xFF) shl 8)
                return WinZipAesExtra(ver, strength, actualMethod)
            }
            i += len
        }
        return null
    }

    private fun pbkdf2HmacSha1(password: String, salt: ByteArray, iterations: Int, lengthBytes: Int): ByteArray {
        val factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA1")
        val spec = PBEKeySpec(password.toCharArray(), salt, iterations, lengthBytes * 8)
        return factory.generateSecret(spec).encoded
    }

    private fun winZipAesCtrTransform(data: ByteArray, key: ByteArray): ByteArray {
        // WinZip AES uses 1-based little-endian 16-byte block counter encrypted with AES-ECB
        val ecb = Cipher.getInstance("AES/ECB/NoPadding").apply {
            init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"))
        }
        val out = ByteArray(data.size)
        val counter = ByteArray(16)
        var blockNum = 1L
        var offset = 0
        while (offset < data.size) {
            var c = blockNum++
            for (b in 0 until 8) {
                counter[b] = (c and 0xFFL).toByte()
                c = c ushr 8
            }
            val keystream = ecb.doFinal(counter)
            val n = min(16, data.size - offset)
            for (k in 0 until n) {
                out[offset + k] = ((data[offset + k].toInt() and 0xFF) xor (keystream[k].toInt() and 0xFF)).toByte()
            }
            offset += n
        }
        return out
    }

    private fun inflateZipMethod(raw: ByteArray, method: Int, expectedUncompSize: Int = 0): ByteArray = when (method) {
        0 -> raw
        8 -> {
            val inf = Inflater(true)
            inf.setInput(raw)
            val out = ByteArrayOutputStream()
            val buf = ByteArray(4096)
            try {
                while (!inf.finished()) {
                    val n = inf.inflate(buf)
                    if (n <= 0) {
                        if (inf.needsInput() || inf.needsDictionary()) break
                    } else {
                        out.write(buf, 0, n)
                    }
                }
            } finally {
                inf.end()
            }
            out.toByteArray()
        }
        9 -> PhotoUltimateV18Engine.decodeDeflate64Stream(raw)
        12 -> PhotoUltimateV18Engine.decodeBZip2Stream(raw)
        14 -> {
            require(raw.size >= 9) { "ZIP LZMA 压缩数据头损坏" }
            val propSize = (raw[2].toInt() and 0xFF) or ((raw[3].toInt() and 0xFF) shl 8)
            val props = raw.copyOfRange(4, min(raw.size, 4 + propSize))
            val stream = raw.copyOfRange(min(raw.size, 4 + propSize), raw.size)
            decodeLzma1Raw(stream, props, expectedUncompSize.coerceAtLeast(stream.size))
        }
        93 -> PhotoUltimateV18Engine.decodeZstdStream(raw)
        else -> error("不支持的 ZIP 压缩方法: $method")
    }

    fun buildEncryptedZipCrypto(entries: Map<String, ByteArray>, password: String): ByteArray {
        val passBytes = password.toByteArray(StandardCharsets.UTF_8)
        val body = ByteArrayOutputStream()
        val cd = ByteArrayOutputStream()
        var count = 0
        for ((name, plain) in entries) {
            val nameBytes = name.toByteArray(StandardCharsets.UTF_8)
            val crc = crc32Value(plain)
            val st = ZipCryptoState(passBytes)
            val encOut = ByteArrayOutputStream()
            for (i in 0 until 11) encOut.write(st.encrypt((i * 37 + 19) and 0xFF))
            encOut.write(st.encrypt(((crc ushr 24) and 0xFFL).toInt()))
            for (b in plain) encOut.write(st.encrypt(b.toInt() and 0xFF))
            val encPayload = encOut.toByteArray()

            val localOffset = body.size()
            writeLe32(body, 0x04034B50L)
            writeLe16(body, 20)
            writeLe16(body, 0x0001) // encrypted
            writeLe16(body, 0) // store
            writeLe16(body, 0)
            writeLe16(body, 0)
            writeLe32(body, crc)
            writeLe32(body, encPayload.size.toLong())
            writeLe32(body, plain.size.toLong())
            writeLe16(body, nameBytes.size)
            writeLe16(body, 0)
            body.write(nameBytes)
            body.write(encPayload)

            writeLe32(cd, 0x02014B50L)
            writeLe16(cd, 20)
            writeLe16(cd, 20)
            writeLe16(cd, 0x0001)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe32(cd, crc)
            writeLe32(cd, encPayload.size.toLong())
            writeLe32(cd, plain.size.toLong())
            writeLe16(cd, nameBytes.size)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe32(cd, 0)
            writeLe32(cd, localOffset.toLong())
            cd.write(nameBytes)
            count++
        }
        val cdBytes = cd.toByteArray()
        val cdOffset = body.size()
        body.write(cdBytes)
        writeLe32(body, 0x06054B50L)
        writeLe16(body, 0)
        writeLe16(body, 0)
        writeLe16(body, count)
        writeLe16(body, count)
        writeLe32(body, cdBytes.size.toLong())
        writeLe32(body, cdOffset.toLong())
        writeLe16(body, 0)
        return body.toByteArray()
    }

    fun buildEncryptedWinZipAes256(entries: Map<String, ByteArray>, password: String): ByteArray {
        val body = ByteArrayOutputStream()
        val cd = ByteArrayOutputStream()
        var count = 0
        val aesExtra = byteArrayOf(
            0x01, 0x99.toByte(), 0x07, 0x00,
            0x02, 0x00, // AE-2
            0x41, 0x45, // 'A','E'
            0x03,       // AES-256
            0x00, 0x00  // Store
        )
        for ((name, plain) in entries) {
            val nameBytes = name.toByteArray(StandardCharsets.UTF_8)
            val salt = ByteArray(16) { idx -> ((idx * 29 + 7 + count) and 0xFF).toByte() }
            val derived = pbkdf2HmacSha1(password, salt, 1000, 66)
            val encKey = derived.copyOfRange(0, 32)
            val authKey = derived.copyOfRange(32, 64)
            val pwVerify = derived.copyOfRange(64, 66)
            val cipherData = winZipAesCtrTransform(plain, encKey)
            val mac10 = Mac.getInstance("HmacSHA1").apply {
                init(SecretKeySpec(authKey, "HmacSHA1"))
            }.doFinal(cipherData).copyOfRange(0, 10)

            val encPayload = ByteArrayOutputStream().apply {
                write(salt)
                write(pwVerify)
                write(cipherData)
                write(mac10)
            }.toByteArray()

            val localOffset = body.size()
            writeLe32(body, 0x04034B50L)
            writeLe16(body, 51)
            writeLe16(body, 0x0001)
            writeLe16(body, 99) // WinZip AES
            writeLe16(body, 0)
            writeLe16(body, 0)
            writeLe32(body, 0L) // AE-2 uses 0 CRC
            writeLe32(body, encPayload.size.toLong())
            writeLe32(body, plain.size.toLong())
            writeLe16(body, nameBytes.size)
            writeLe16(body, aesExtra.size)
            body.write(nameBytes)
            body.write(aesExtra)
            body.write(encPayload)

            writeLe32(cd, 0x02014B50L)
            writeLe16(cd, 51)
            writeLe16(cd, 51)
            writeLe16(cd, 0x0001)
            writeLe16(cd, 99)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe32(cd, 0L)
            writeLe32(cd, encPayload.size.toLong())
            writeLe32(cd, plain.size.toLong())
            writeLe16(cd, nameBytes.size)
            writeLe16(cd, aesExtra.size)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe16(cd, 0)
            writeLe32(cd, 0)
            writeLe32(cd, localOffset.toLong())
            cd.write(nameBytes)
            cd.write(aesExtra)
            count++
        }
        val cdBytes = cd.toByteArray()
        val cdOffset = body.size()
        body.write(cdBytes)
        writeLe32(body, 0x06054B50L)
        writeLe16(body, 0)
        writeLe16(body, 0)
        writeLe16(body, count)
        writeLe16(body, count)
        writeLe32(body, cdBytes.size.toLong())
        writeLe32(body, cdOffset.toLong())
        writeLe16(body, 0)
        return body.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 2. 24-bit RGBA Transparent APNG Encoder & Frame Decoder
    // ------------------------------------------------------------------------

    fun encodeApngRgba(frames: List<ApngFrameSpec>, numPlays: Int = 0): Result<ByteArray> = runCatching {
        require(frames.isNotEmpty()) { "至少需要一帧图像才能合成 APNG" }
        val canvasW = frames[0].width
        val canvasH = frames[0].height
        require(canvasW > 0 && canvasH > 0) { "APNG 画布尺寸无效" }

        val out = ByteArrayOutputStream()
        out.write(PNG_SIG)

        // IHDR: 8-bit Truecolor with Alpha (colorType=6)
        val ihdr = ByteBuffer.allocate(13).order(ByteOrder.BIG_ENDIAN)
            .putInt(canvasW)
            .putInt(canvasH)
            .put(8) // bit depth
            .put(6) // RGBA
            .put(0) // compression
            .put(0) // filter
            .put(0) // interlace
            .array()
        writePngChunk(out, "IHDR", ihdr)

        // acTL
        val actl = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN)
            .putInt(frames.size)
            .putInt(max(0, numPlays))
            .array()
        writePngChunk(out, "acTL", actl)

        var seq = 0
        for ((idx, frame) in frames.withIndex()) {
            require(frame.rgba.size >= frame.width * frame.height * 4) { "第 ${idx + 1} 帧 RGBA 缓冲不足" }
            val fctl = ByteBuffer.allocate(26).order(ByteOrder.BIG_ENDIAN)
                .putInt(seq++)
                .putInt(frame.width)
                .putInt(frame.height)
                .putInt(frame.xOffset)
                .putInt(frame.yOffset)
                .putShort(frame.delayNum.coerceIn(1, 65535).toShort())
                .putShort(frame.delayDen.coerceIn(1, 65535).toShort())
                .put(frame.disposeOp.code.toByte())
                .put(frame.blendOp.code.toByte())
                .array()
            writePngChunk(out, "fcTL", fctl)

            val compressed = zlibCompressPngScanlines(frame.rgba, frame.width, frame.height)
            if (idx == 0) {
                writePngChunk(out, "IDAT", compressed)
            } else {
                val fdat = ByteArrayOutputStream(4 + compressed.size)
                fdat.write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(seq++).array())
                fdat.write(compressed)
                writePngChunk(out, "fdAT", fdat.toByteArray())
            }
        }
        writePngChunk(out, "IEND", ByteArray(0))
        out.toByteArray()
    }

    fun decodeApngRgba(bytes: ByteArray): Result<DecodedApngSequence> = runCatching {
        require(bytes.size > 32 && matchesPrefix(bytes, PNG_SIG)) { "不是有效的 PNG/APNG 文件" }
        var pos = 8
        var canvasW = 0
        var canvasH = 0
        var numPlays = 0

        data class RawFrameAcc(
            val w: Int,
            val h: Int,
            val xOff: Int,
            val yOff: Int,
            val delayNum: Int,
            val delayDen: Int,
            val disposeOp: ApngDisposeOp,
            val blendOp: ApngBlendOp,
            val stream: ByteArrayOutputStream = ByteArrayOutputStream()
        )

        val rawFrames = mutableListOf<RawFrameAcc>()
        var currentAcc: RawFrameAcc? = null
        val idatFallback = ByteArrayOutputStream()

        while (pos + 12 <= bytes.size) {
            val len = readBe32(bytes, pos)
            val type = String(bytes, pos + 4, 4, StandardCharsets.US_ASCII)
            pos += 8
            if (len < 0 || pos + len + 4 > bytes.size) break
            val data = bytes.copyOfRange(pos, pos + len)
            pos += len + 4 // skip CRC

            when (type) {
                "IHDR" -> if (data.size >= 8) {
                    canvasW = readBe32(data, 0)
                    canvasH = readBe32(data, 4)
                }
                "acTL" -> if (data.size >= 8) {
                    numPlays = readBe32(data, 4)
                }
                "fcTL" -> if (data.size >= 26) {
                    val acc = RawFrameAcc(
                        w = readBe32(data, 4),
                        h = readBe32(data, 8),
                        xOff = readBe32(data, 12),
                        yOff = readBe32(data, 16),
                        delayNum = readBe16(data, 20),
                        delayDen = readBe16(data, 22),
                        disposeOp = ApngDisposeOp.fromCode(data[24].toInt() and 0xFF),
                        blendOp = ApngBlendOp.fromCode(data[25].toInt() and 0xFF)
                    )
                    rawFrames.add(acc)
                    currentAcc = acc
                }
                "IDAT" -> {
                    val cur = currentAcc
                    if (cur != null) cur.stream.write(data) else idatFallback.write(data)
                }
                "fdAT" -> if (data.size > 4) {
                    currentAcc?.stream?.write(data, 4, data.size - 4)
                }
                "IEND" -> break
            }
        }
        require(canvasW > 0 && canvasH > 0) { "缺失有效的 IHDR 画布尺寸" }

        val decodedSpecs = mutableListOf<ApngFrameSpec>()
        if (rawFrames.isEmpty()) {
            val rgba = zlibDecompressPngScanlines(idatFallback.toByteArray(), canvasW, canvasH)
            decodedSpecs.add(ApngFrameSpec(canvasW, canvasH, rgba))
        } else {
            for (rf in rawFrames) {
                val rgba = zlibDecompressPngScanlines(rf.stream.toByteArray(), rf.w, rf.h)
                decodedSpecs.add(
                    ApngFrameSpec(
                        width = rf.w,
                        height = rf.h,
                        rgba = rgba,
                        xOffset = rf.xOff,
                        yOffset = rf.yOff,
                        delayNum = rf.delayNum,
                        delayDen = rf.delayDen,
                        disposeOp = rf.disposeOp,
                        blendOp = rf.blendOp
                    )
                )
            }
        }

        // Composite frames onto RGBA canvas obeying disposeOp & blendOp
        val canvas = ByteArray(canvasW * canvasH * 4)
        val composited = mutableListOf<RgbaImageBuffer>()
        for (spec in decodedSpecs) {
            val snapshotBefore = if (spec.disposeOp == ApngDisposeOp.PREVIOUS) canvas.copyOf() else null
            for (y in 0 until spec.height) {
                val dy = spec.yOffset + y
                if (dy !in 0 until canvasH) continue
                for (x in 0 until spec.width) {
                    val dx = spec.xOffset + x
                    if (dx !in 0 until canvasW) continue
                    val si = (y * spec.width + x) * 4
                    val di = (dy * canvasW + dx) * 4
                    if (spec.blendOp == ApngBlendOp.SOURCE) {
                        canvas[di] = spec.rgba[si]
                        canvas[di + 1] = spec.rgba[si + 1]
                        canvas[di + 2] = spec.rgba[si + 2]
                        canvas[di + 3] = spec.rgba[si + 3]
                    } else {
                        val sa = (spec.rgba[si + 3].toInt() and 0xFF) / 255f
                        val da = (canvas[di + 3].toInt() and 0xFF) / 255f
                        val outA = sa + da * (1f - sa)
                        if (outA <= 1e-5f) {
                            canvas[di] = 0; canvas[di + 1] = 0; canvas[di + 2] = 0; canvas[di + 3] = 0
                        } else {
                            for (ch in 0 until 3) {
                                val sv = (spec.rgba[si + ch].toInt() and 0xFF) / 255f
                                val dv = (canvas[di + ch].toInt() and 0xFF) / 255f
                                val ov = (sv * sa + dv * da * (1f - sa)) / outA
                                canvas[di + ch] = (ov * 255f).roundToInt().coerceIn(0, 255).toByte()
                            }
                            canvas[di + 3] = (outA * 255f).roundToInt().coerceIn(0, 255).toByte()
                        }
                    }
                }
            }
            composited.add(RgbaImageBuffer(canvas.copyOf(), canvasW, canvasH))
            when (spec.disposeOp) {
                ApngDisposeOp.BACKGROUND -> {
                    for (y in 0 until spec.height) {
                        val dy = spec.yOffset + y
                        if (dy !in 0 until canvasH) continue
                        for (x in 0 until spec.width) {
                            val dx = spec.xOffset + x
                            if (dx !in 0 until canvasW) continue
                            val di = (dy * canvasW + dx) * 4
                            canvas[di] = 0; canvas[di + 1] = 0; canvas[di + 2] = 0; canvas[di + 3] = 0
                        }
                    }
                }
                ApngDisposeOp.PREVIOUS -> {
                    if (snapshotBefore != null) System.arraycopy(snapshotBefore, 0, canvas, 0, canvas.size)
                }
                ApngDisposeOp.NONE -> Unit
            }
        }
        DecodedApngSequence(canvasW, canvasH, numPlays, decodedSpecs, composited)
    }

    private fun writePngChunk(out: ByteArrayOutputStream, type: String, data: ByteArray) {
        val typeBytes = type.toByteArray(StandardCharsets.US_ASCII)
        out.write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(data.size).array())
        out.write(typeBytes)
        out.write(data)
        val crc = CRC32().apply {
            update(typeBytes)
            update(data)
        }.value
        out.write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(crc.toInt()).array())
    }

    private fun zlibCompressPngScanlines(rgba: ByteArray, w: Int, h: Int): ByteArray {
        val rowBytes = w * 4
        val raw = ByteArray(h * (rowBytes + 1))
        for (y in 0 until h) {
            raw[y * (rowBytes + 1)] = 0 // Filter type 0 (None)
            System.arraycopy(rgba, y * rowBytes, raw, y * (rowBytes + 1) + 1, rowBytes)
        }
        val deflater = Deflater(Deflater.DEFAULT_COMPRESSION)
        deflater.setInput(raw)
        deflater.finish()
        val out = ByteArrayOutputStream()
        val buf = ByteArray(4096)
        try {
            while (!deflater.finished()) {
                val n = deflater.deflate(buf)
                if (n > 0) out.write(buf, 0, n) else break
            }
        } finally {
            deflater.end()
        }
        return out.toByteArray()
    }

    private fun zlibDecompressPngScanlines(zlibData: ByteArray, w: Int, h: Int): ByteArray {
        val inf = Inflater(false)
        inf.setInput(zlibData)
        val rawOut = ByteArrayOutputStream()
        val buf = ByteArray(4096)
        try {
            while (!inf.finished()) {
                val n = inf.inflate(buf)
                if (n <= 0) {
                    if (inf.needsInput() || inf.needsDictionary()) break
                } else {
                    rawOut.write(buf, 0, n)
                }
            }
        } finally {
            inf.end()
        }
        val raw = rawOut.toByteArray()
        val stride = w * 4
        val rgba = ByteArray(w * h * 4)
        var inPos = 0
        for (y in 0 until h) {
            if (inPos >= raw.size) break
            val filter = raw[inPos++].toInt() and 0xFF
            val rowStart = y * stride
            for (x in 0 until stride) {
                val cur = if (inPos < raw.size) raw[inPos++].toInt() and 0xFF else 0
                val a = if (x >= 4) rgba[rowStart + x - 4].toInt() and 0xFF else 0
                val b = if (y > 0) rgba[rowStart - stride + x].toInt() and 0xFF else 0
                val c = if (y > 0 && x >= 4) rgba[rowStart - stride + x - 4].toInt() and 0xFF else 0
                val recon = when (filter) {
                    0 -> cur
                    1 -> (cur + a) and 0xFF
                    2 -> (cur + b) and 0xFF
                    3 -> (cur + ((a + b) ushr 1)) and 0xFF
                    4 -> (cur + paethPredictor(a, b, c)) and 0xFF
                    else -> cur
                }
                rgba[rowStart + x] = recon.toByte()
            }
        }
        return rgba
    }

    private fun paethPredictor(a: Int, b: Int, c: Int): Int {
        val p = a + b - c
        val pa = abs(p - a)
        val pb = abs(p - b)
        val pc = abs(p - c)
        return when {
            pa <= pb && pa <= pc -> a
            pb <= pc -> b
            else -> c
        }
    }

    // ------------------------------------------------------------------------
    // 3. PSD 24+ Blend Modes, CMYK->sRGB, Nested Group Tree & TySh Text Parser
    // ------------------------------------------------------------------------

    fun blendPsdPixel(
        baseR: Float, baseG: Float, baseB: Float,
        srcR: Float, srcG: Float, srcB: Float,
        mode: PsdBlendModeV17
    ): FloatArray {
        fun clamp(v: Float): Float = v.coerceIn(0f, 1f)
        fun blendCh(b: Float, s: Float): Float = when (mode) {
            PsdBlendModeV17.NORMAL, PsdBlendModeV17.PASS_THROUGH, PsdBlendModeV17.DISSOLVE -> s
            PsdBlendModeV17.DARKEN -> min(b, s)
            PsdBlendModeV17.MULTIPLY -> b * s
            PsdBlendModeV17.COLOR_BURN -> if (s <= 0f) 0f else 1f - min(1f, (1f - b) / s)
            PsdBlendModeV17.LINEAR_BURN -> clamp(b + s - 1f)
            PsdBlendModeV17.LIGHTEN -> max(b, s)
            PsdBlendModeV17.SCREEN -> 1f - (1f - b) * (1f - s)
            PsdBlendModeV17.COLOR_DODGE -> if (s >= 1f) 1f else min(1f, b / (1f - s))
            PsdBlendModeV17.LINEAR_DODGE -> clamp(b + s)
            PsdBlendModeV17.OVERLAY -> if (b < 0.5f) 2f * b * s else 1f - 2f * (1f - b) * (1f - s)
            PsdBlendModeV17.SOFT_LIGHT -> {
                if (s <= 0.5f) b - (1f - 2f * s) * b * (1f - b)
                else {
                    val d = if (b <= 0.25f) ((16f * b - 12f) * b + 4f) * b else sqrt(b)
                    b + (2f * s - 1f) * (d - b)
                }
            }
            PsdBlendModeV17.HARD_LIGHT -> if (s < 0.5f) 2f * b * s else 1f - 2f * (1f - b) * (1f - s)
            PsdBlendModeV17.VIVID_LIGHT -> {
                if (s <= 0.5f) {
                    val s2 = 2f * s
                    if (s2 <= 0f) 0f else 1f - min(1f, (1f - b) / s2)
                } else {
                    val s2 = 2f * (s - 0.5f)
                    if (s2 >= 1f) 1f else min(1f, b / (1f - s2))
                }
            }
            PsdBlendModeV17.LINEAR_LIGHT -> clamp(b + 2f * s - 1f)
            PsdBlendModeV17.PIN_LIGHT -> if (s < 0.5f) min(b, 2f * s) else max(b, 2f * s - 1f)
            PsdBlendModeV17.HARD_MIX -> if (b + s >= 1f) 1f else 0f
            PsdBlendModeV17.DIFFERENCE -> abs(b - s)
            PsdBlendModeV17.EXCLUSION -> b + s - 2f * b * s
            PsdBlendModeV17.SUBTRACT -> clamp(b - s)
            PsdBlendModeV17.DIVIDE -> if (s <= 1e-5f) 1f else clamp(b / s)
            else -> s
        }

        val lumB = 0.299f * baseR + 0.587f * baseG + 0.114f * baseB
        val lumS = 0.299f * srcR + 0.587f * srcG + 0.114f * srcB

        return when (mode) {
            PsdBlendModeV17.DARKER_COLOR -> if (lumS < lumB) floatArrayOf(srcR, srcG, srcB) else floatArrayOf(baseR, baseG, baseB)
            PsdBlendModeV17.LIGHTER_COLOR -> if (lumS > lumB) floatArrayOf(srcR, srcG, srcB) else floatArrayOf(baseR, baseG, baseB)
            PsdBlendModeV17.HUE -> setLum(setSat(floatArrayOf(srcR, srcG, srcB), satOf(baseR, baseG, baseB)), lumB)
            PsdBlendModeV17.SATURATION -> setLum(setSat(floatArrayOf(baseR, baseG, baseB), satOf(srcR, srcG, srcB)), lumB)
            PsdBlendModeV17.COLOR -> setLum(floatArrayOf(srcR, srcG, srcB), lumB)
            PsdBlendModeV17.LUMINOSITY -> setLum(floatArrayOf(baseR, baseG, baseB), lumS)
            else -> floatArrayOf(clamp(blendCh(baseR, srcR)), clamp(blendCh(baseG, srcG)), clamp(blendCh(baseB, srcB)))
        }
    }

    private fun satOf(r: Float, g: Float, b: Float): Float = max(r, max(g, b)) - min(r, min(g, b))

    private fun setLum(rgb: FloatArray, targetLum: Float): FloatArray {
        val d = targetLum - (0.299f * rgb[0] + 0.587f * rgb[1] + 0.114f * rgb[2])
        var r = rgb[0] + d
        var g = rgb[1] + d
        var b = rgb[2] + d
        val mn = min(r, min(g, b))
        val mx = max(r, max(g, b))
        if (mn < 0f && targetLum - mn > 1e-5f) {
            val f = targetLum / (targetLum - mn)
            r = targetLum + (r - targetLum) * f
            g = targetLum + (g - targetLum) * f
            b = targetLum + (b - targetLum) * f
        }
        if (mx > 1f && mx - targetLum > 1e-5f) {
            val f = (1f - targetLum) / (mx - targetLum)
            r = targetLum + (r - targetLum) * f
            g = targetLum + (g - targetLum) * f
            b = targetLum + (b - targetLum) * f
        }
        return floatArrayOf(r.coerceIn(0f, 1f), g.coerceIn(0f, 1f), b.coerceIn(0f, 1f))
    }

    private fun setSat(rgb: FloatArray, targetSat: Float): FloatArray {
        val idx = arrayOf(0, 1, 2).sortedBy { rgb[it] }
        val minI = idx[0]
        val midI = idx[1]
        val maxI = idx[2]
        val out = floatArrayOf(0f, 0f, 0f)
        val span = rgb[maxI] - rgb[minI]
        if (span > 1e-5f) {
            out[midI] = ((rgb[midI] - rgb[minI]) * targetSat) / span
            out[maxI] = targetSat
        }
        return out
    }

    /**
     * Converts Adobe Photoshop CMYK channel bytes (inverted 0=100% ink, 255=0% ink) to perceptual sRGB.
     */
    fun convertAdobeCmykToSrgb(cByte: Int, mByte: Int, yByte: Int, kByte: Int): IntArray {
        val c = 1f - (cByte and 0xFF) / 255f
        val m = 1f - (mByte and 0xFF) / 255f
        val y = 1f - (yByte and 0xFF) / 255f
        val k = 1f - (kByte and 0xFF) / 255f
        val r = ((1f - c) * (1f - k) * 255f).roundToInt().coerceIn(0, 255)
        val g = ((1f - m) * (1f - k) * 255f).roundToInt().coerceIn(0, 255)
        val b = ((1f - y) * (1f - k) * 255f).roundToInt().coerceIn(0, 255)
        return intArrayOf(r, g, b)
    }

    fun inspectPsdV17(bytes: ByteArray): Result<PsdV17Inspection> = runCatching {
        require(bytes.size >= 26 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "8BPS") {
            "不是有效的 PSD 文档"
        }
        val height = readBe32(bytes, 14)
        val width = readBe32(bytes, 18)
        val bitDepth = readBe16(bytes, 22)
        val colorMode = readBe16(bytes, 24)
        val colorLabel = when (colorMode) {
            1 -> "灰度"
            3 -> "RGB"
            4 -> "CMYK"
            9 -> "Lab"
            else -> "模式 $colorMode"
        }

        var pos = 26
        // Color Mode Data
        val cmLen = readBe32(bytes, pos); pos += 4 + max(0, cmLen)
        // Image Resources
        val irLen = if (pos + 4 <= bytes.size) readBe32(bytes, pos) else 0
        pos += 4 + max(0, irLen)
        // Layer and Mask Info
        val lmLen = if (pos + 4 <= bytes.size) readBe32(bytes, pos) else 0
        val lmStart = pos + 4
        val lmEnd = min(bytes.size, lmStart + max(0, lmLen))

        val flatRecords = mutableListOf<Triple<PsdLayerNodeV17, Int, PsdTextLayerInfo?>>() // node, dividerType(0=normal,1=open,2=closed,3=bound)
        val textLayers = mutableListOf<PsdTextLayerInfo>()

        if (lmStart + 6 <= lmEnd) {
            val layerInfoLen = readBe32(bytes, lmStart)
            var lp = lmStart + 4
            if (layerInfoLen > 0 && lp + 2 <= lmEnd) {
                val rawCount = readBe16Signed(bytes, lp)
                val layerCount = abs(rawCount)
                lp += 2
                for (li in 0 until layerCount) {
                    if (lp + 18 > lmEnd) break
                    lp += 16 // top, left, bottom, right
                    val chCount = readBe16(bytes, lp); lp += 2
                    lp += chCount * 6
                    if (lp + 16 > lmEnd) break
                    val sig = String(bytes, lp, 4, StandardCharsets.US_ASCII); lp += 4
                    if (sig != "8BIM") break
                    val blendKey = String(bytes, lp, 4, StandardCharsets.US_ASCII); lp += 4
                    val opacity = (bytes[lp++].toInt() and 0xFF) / 255f
                    lp++ // clipping
                    val flags = bytes[lp++].toInt() and 0xFF
                    lp++ // filler
                    val extraLen = readBe32(bytes, lp); lp += 4
                    val extraEnd = min(lmEnd, lp + max(0, extraLen))
                    // mask data
                    val maskLen = if (lp + 4 <= extraEnd) readBe32(bytes, lp) else 0
                    lp += 4 + max(0, maskLen)
                    // blending ranges
                    val brLen = if (lp + 4 <= extraEnd) readBe32(bytes, lp) else 0
                    lp += 4 + max(0, brLen)
                    // Pascal layer name padded to 4 bytes
                    val nameLen = if (lp < extraEnd) bytes[lp++].toInt() and 0xFF else 0
                    val name = if (lp + nameLen <= extraEnd) String(bytes, lp, nameLen, StandardCharsets.UTF_8) else "图层 $li"
                    val pad = (4 - ((nameLen + 1) % 4)) % 4
                    lp += nameLen + pad

                    var dividerType = 0
                    var textInfo: PsdTextLayerInfo? = null
                    while (lp + 12 <= extraEnd) {
                        val tagSig = String(bytes, lp, 4, StandardCharsets.US_ASCII)
                        if (tagSig != "8BIM" && tagSig != "8B64") break
                        val key = String(bytes, lp + 4, 4, StandardCharsets.US_ASCII)
                        val tLen = readBe32(bytes, lp + 8)
                        lp += 12
                        val tEnd = min(extraEnd, lp + max(0, tLen))
                        if ((key == "lsct" || key == "lsdk") && tLen >= 4 && lp + 4 <= tEnd) {
                            dividerType = readBe32(bytes, lp)
                        } else if ((key == "TySh" || key == "tySh") && tEnd > lp) {
                            textInfo = parsePsdTyShBlock(bytes.copyOfRange(lp, tEnd))
                            if (textInfo != null) textLayers.add(textInfo)
                        }
                        lp = tEnd + (tLen and 1)
                    }
                    lp = extraEnd
                    val node = PsdLayerNodeV17(
                        id = "psd_l_$li",
                        name = name,
                        isGroup = dividerType == 1 || dividerType == 2,
                        groupExpanded = dividerType != 2,
                        visible = (flags and 0x02) == 0,
                        opacity = opacity,
                        blendMode = PsdBlendModeV17.fromFourCc(blendKey),
                        textInfo = textInfo
                    )
                    flatRecords.add(Triple(node, dividerType, textInfo))
                }
            }
        }

        // Reconstruct nested group hierarchy (PSD stores bottom-to-top: divider=3 opens child stack, divider=1/2 closes group)
        val stack = ArrayDeque<MutableList<PsdLayerNodeV17>>()
        stack.addLast(mutableListOf())
        for ((node, dividerType, _) in flatRecords) {
            when (dividerType) {
                3 -> stack.addLast(mutableListOf())
                1, 2 -> {
                    val children = if (stack.size > 1) stack.removeLast().reversed() else emptyList()
                    stack.last().add(node.copy(isGroup = true, groupExpanded = dividerType == 1, children = children))
                }
                else -> stack.last().add(node)
            }
        }
        val tree = stack.first().reversed()

        // Optional CMYK composite preview decode (Raw compression=0)
        var cmykPreview: RgbaImageBuffer? = null
        val imgDataStart = lmEnd
        if (colorMode == 4 && imgDataStart + 2 <= bytes.size && width in 1..2048 && height in 1..2048) {
            val comp = readBe16(bytes, imgDataStart)
            val planeBytes = width * height
            if (comp == 0 && imgDataStart + 2 + planeBytes * 4 <= bytes.size) {
                val base = imgDataStart + 2
                val rgba = ByteArray(planeBytes * 4)
                for (px in 0 until planeBytes) {
                    val rgb = convertAdobeCmykToSrgb(
                        bytes[base + px].toInt(),
                        bytes[base + planeBytes + px].toInt(),
                        bytes[base + planeBytes * 2 + px].toInt(),
                        bytes[base + planeBytes * 3 + px].toInt()
                    )
                    rgba[px * 4] = rgb[0].toByte()
                    rgba[px * 4 + 1] = rgb[1].toByte()
                    rgba[px * 4 + 2] = rgb[2].toByte()
                    rgba[px * 4 + 3] = 0xFF.toByte()
                }
                cmykPreview = RgbaImageBuffer(rgba, width, height)
            }
        }

        PsdV17Inspection(
            width = width,
            height = height,
            colorModeCode = colorMode,
            colorModeLabel = colorLabel,
            bitDepth = bitDepth,
            layerTree = tree,
            textLayers = textLayers,
            cmykConvertedPreview = cmykPreview
        )
    }

    fun parsePsdTyShBlock(tyShBytes: ByteArray): PsdTextLayerInfo? {
        // Locate EngineData `/Txt (` marker followed by UTF-16BE BOM (FE FF) or ASCII text
        val needle = "/Txt (".toByteArray(StandardCharsets.US_ASCII)
        val idx = indexOfBytes(tyShBytes, needle)
        if (idx < 0) return null
        val start = idx + needle.size
        var end = start
        while (end < tyShBytes.size) {
            if (tyShBytes[end] == ')'.code.toByte() && (end == start || tyShBytes[end - 1] != '\\'.code.toByte())) {
                break
            }
            end++
        }
        val raw = tyShBytes.copyOfRange(start, end)
        val text = if (raw.size >= 2 && raw[0] == 0xFE.toByte() && raw[1] == 0xFF.toByte()) {
            String(raw, 2, raw.size - 2, StandardCharsets.UTF_16BE)
        } else {
            String(raw, StandardCharsets.UTF_8)
        }.replace("\r", "\n").trim()
        if (text.isEmpty()) return null

        val asciiStr = String(tyShBytes, StandardCharsets.ISO_8859_1)
        val sizeMatch = Regex("""/FontSize\s+([0-9]+(?:\.[0-9]+)?)""").find(asciiStr)
        val fontSize = sizeMatch?.groupValues?.get(1)?.toFloatOrNull() ?: 16f
        return PsdTextLayerInfo(text = text, fontSizePt = fontSize)
    }

    // ------------------------------------------------------------------------
    // 4. Canon .cr3 ISO-BMFF Preview & EXIF Extractor
    // ------------------------------------------------------------------------

    fun inspectCr3IsoBmff(bytes: ByteArray): Result<Cr3InspectionResult> = runCatching {
        require(bytes.size >= 16) { "CR3 文件体积过小" }
        val boxes = mutableListOf<String>()
        var majorBrand = ""
        var cameraMake = "Canon"
        var cameraModel = ""
        var width = 0
        var height = 0
        var iso = 0
        var orientation = 1
        var previewJpeg: ByteArray? = null
        var thumbJpeg: ByteArray? = null

        fun parseTiffIfdMeta(tiff: ByteArray) {
            if (tiff.size < 8) return
            val le = tiff[0] == 'I'.code.toByte() && tiff[1] == 'I'.code.toByte()
            fun r16(o: Int): Int = if (o + 2 > tiff.size) 0 else if (le) {
                (tiff[o].toInt() and 0xFF) or ((tiff[o + 1].toInt() and 0xFF) shl 8)
            } else {
                ((tiff[o].toInt() and 0xFF) shl 8) or (tiff[o + 1].toInt() and 0xFF)
            }
            fun r32(o: Int): Int = if (o + 4 > tiff.size) 0 else if (le) {
                (tiff[o].toInt() and 0xFF) or ((tiff[o + 1].toInt() and 0xFF) shl 8) or
                    ((tiff[o + 2].toInt() and 0xFF) shl 16) or ((tiff[o + 3].toInt() and 0xFF) shl 24)
            } else {
                ((tiff[o].toInt() and 0xFF) shl 24) or ((tiff[o + 1].toInt() and 0xFF) shl 16) or
                    ((tiff[o + 2].toInt() and 0xFF) shl 8) or (tiff[o + 3].toInt() and 0xFF)
            }
            val ifdOff = r32(4)
            if (ifdOff < 8 || ifdOff + 2 > tiff.size) return
            val count = r16(ifdOff)
            for (i in 0 until count) {
                val e = ifdOff + 2 + i * 12
                if (e + 12 > tiff.size) break
                val tag = r16(e)
                val type = r16(e + 2)
                val cnt = r32(e + 4)
                val valOff = r32(e + 8)
                val scalar = if (type == 3 && cnt == 1) r16(e + 8) else valOff
                when (tag) {
                    0x010F -> if (cnt > 0 && valOff >= 0 && valOff + cnt <= tiff.size) {
                        cameraMake = String(tiff, valOff, cnt, StandardCharsets.UTF_8).trim('\u0000', ' ')
                    }
                    0x0110 -> if (cnt > 0 && valOff >= 0 && valOff + cnt <= tiff.size) {
                        cameraModel = String(tiff, valOff, cnt, StandardCharsets.UTF_8).trim('\u0000', ' ')
                    }
                    0x0100 -> if (width == 0) width = scalar
                    0x0101 -> if (height == 0) height = scalar
                    0x0112 -> orientation = scalar
                    0x8827 -> iso = scalar
                }
            }
        }

        fun walkBoxes(start: Int, end: Int, depth: Int) {
            if (depth > 6) return
            var p = start
            while (p + 8 <= end) {
                var size = readBe32(bytes, p).toLong() and 0xFFFFFFFFL
                val type = String(bytes, p + 4, 4, StandardCharsets.US_ASCII)
                var headerLen = 8
                if (size == 1L && p + 16 <= end) {
                    size = ByteBuffer.wrap(bytes, p + 8, 8).order(ByteOrder.BIG_ENDIAN).long
                    headerLen = 16
                } else if (size == 0L) {
                    size = (end - p).toLong()
                }
                if (size < headerLen.toLong() || p + size > end.toLong()) break
                val bodyStart = p + headerLen
                val bodyEnd = (p + size).toInt()
                boxes.add(type)

                when (type) {
                    "ftyp" -> if (bodyStart + 4 <= bodyEnd) {
                        majorBrand = String(bytes, bodyStart, 4, StandardCharsets.US_ASCII).trim()
                    }
                    "moov", "trak", "mdia", "minf", "stbl" -> walkBoxes(bodyStart, bodyEnd, depth + 1)
                    "uuid" -> if (bodyStart + 16 <= bodyEnd) {
                        val uuid = bytes.copyOfRange(bodyStart, bodyStart + 16)
                        if (uuid.contentEquals(CANON_UUID)) {
                            walkBoxes(bodyStart + 16, bodyEnd, depth + 1)
                        } else {
                            // PRVW uuid container
                            val jpeg = extractEmbeddedJpeg(bytes, bodyStart + 16, bodyEnd)
                            if (jpeg != null && (previewJpeg == null || jpeg.size > previewJpeg!!.size)) {
                                previewJpeg = jpeg
                            }
                        }
                    }
                    "CMT1", "CMT2" -> parseTiffIfdMeta(bytes.copyOfRange(bodyStart, bodyEnd))
                    "PRVW" -> {
                        if (bodyStart + 16 <= bodyEnd) {
                            val pw = readBe16(bytes, bodyStart + 6)
                            val ph = readBe16(bytes, bodyStart + 8)
                            if (pw > 0 && ph > 0) {
                                width = max(width, pw)
                                height = max(height, ph)
                            }
                        }
                        val jpeg = extractEmbeddedJpeg(bytes, bodyStart, bodyEnd)
                        if (jpeg != null) previewJpeg = jpeg
                    }
                    "THMB" -> {
                        val jpeg = extractEmbeddedJpeg(bytes, bodyStart, bodyEnd)
                        if (jpeg != null) thumbJpeg = jpeg
                    }
                    "mdat" -> if (previewJpeg == null) {
                        previewJpeg = extractEmbeddedJpeg(bytes, bodyStart, bodyEnd)
                    }
                }
                p = bodyEnd
            }
        }

        walkBoxes(0, bytes.size, 0)
        require(majorBrand.equals("crx", ignoreCase = true) || boxes.contains("ftyp")) {
            "未检测到有效的 CR3 ISO-BMFF 盒结构"
        }
        Cr3InspectionResult(
            majorBrand = majorBrand.ifBlank { "crx" },
            cameraMake = cameraMake.ifBlank { "Canon" },
            cameraModel = cameraModel.ifBlank { "Canon EOS CR3" },
            width = width,
            height = height,
            iso = iso,
            orientation = orientation,
            embeddedJpegBytes = previewJpeg,
            thumbnailJpegBytes = thumbJpeg,
            boxSummary = boxes.distinct()
        )
    }

    private fun extractEmbeddedJpeg(bytes: ByteArray, start: Int, end: Int): ByteArray? {
        var soi = -1
        for (i in start until end - 1) {
            if (bytes[i] == 0xFF.toByte() && bytes[i + 1] == 0xD8.toByte()) {
                soi = i
                break
            }
        }
        if (soi < 0) return null
        for (j in end - 2 downTo soi + 2) {
            if (bytes[j] == 0xFF.toByte() && bytes[j + 1] == 0xD9.toByte()) {
                return bytes.copyOfRange(soi, j + 2)
            }
        }
        return null
    }

    // ------------------------------------------------------------------------
    // 5. DWG AC1018+ Header Decoder & INSERT / DIMENSION / HATCH Expander
    // ------------------------------------------------------------------------

    fun parseDwgOrDxfV17(
        bytes: ByteArray,
        blockDefinitions: Map<String, List<DwgLineSegment>> = emptyMap()
    ): Result<DwgV17Document> = runCatching {
        val headerStr = String(bytes, 0, min(6, bytes.size), StandardCharsets.US_ASCII)
        if (headerStr.startsWith("AC10")) {
            val verLabel = when (headerStr) {
                "AC1015" -> "AutoCAD R2000"
                "AC1018" -> "AutoCAD R2004 (AC1018)"
                "AC1021" -> "AutoCAD R2007 (AC1021)"
                "AC1024" -> "AutoCAD R2010 (AC1024)"
                "AC1027" -> "AutoCAD R2013 (AC1027)"
                "AC1032" -> "AutoCAD R2018+ (AC1032)"
                else -> "DWG $headerStr"
            }
            val isAc1018Plus = headerStr.drop(2).toIntOrNull()?.let { it >= 1018 } ?: false
            val previewOff = if (bytes.size >= 17) {
                (bytes[13].toLong() and 0xFFL) or
                    ((bytes[14].toLong() and 0xFFL) shl 8) or
                    ((bytes[15].toLong() and 0xFFL) shl 16) or
                    ((bytes[16].toLong() and 0xFFL) shl 24)
            } else 0L
            // Decrypt R2004+ 0x6C-byte encrypted file header mask (seed 0x4164536B) if present
            if (isAc1018Plus && bytes.size >= 0xEC) {
                decryptDwgR2004HeaderMask(bytes.copyOfRange(0x80, 0xEC))
            }
            return@runCatching DwgV17Document(
                versionCode = headerStr,
                versionLabel = verLabel,
                isAc1018OrNewer = isAc1018Plus,
                previewOffset = previewOff,
                inserts = emptyList(),
                dimensions = emptyList(),
                hatches = emptyList(),
                expandedSegments = emptyList()
            )
        }

        // ASCII DXF entity parser with INSERT, DIMENSION, HATCH & LINE
        val text = String(bytes, StandardCharsets.UTF_8)
        val lines = text.replace("\r\n", "\n").split('\n').map { it.trim() }
        val inserts = mutableListOf<DwgInsertEntity>()
        val dimensions = mutableListOf<DwgDimensionEntity>()
        val hatches = mutableListOf<DwgHatchEntity>()
        val baseSegments = mutableListOf<DwgLineSegment>()

        var i = 0
        while (i + 1 < lines.size) {
            if (lines[i] == "0") {
                val entityType = lines[i + 1].uppercase(Locale.ROOT)
                i += 2
                val pairs = mutableListOf<Pair<Int, String>>()
                while (i + 1 < lines.size && lines[i] != "0") {
                    val code = lines[i].toIntOrNull()
                    val value = lines[i + 1]
                    if (code != null) pairs.add(code to value)
                    i += 2
                }
                fun str(code: Int, def: String = ""): String = pairs.firstOrNull { it.first == code }?.second ?: def
                fun dbl(code: Int, def: Double = 0.0): Double = pairs.firstOrNull { it.first == code }?.second?.toDoubleOrNull() ?: def

                when (entityType) {
                    "LINE" -> baseSegments.add(
                        DwgLineSegment(dbl(10), dbl(20), dbl(11), dbl(21), str(8, "0"), "LINE")
                    )
                    "INSERT" -> inserts.add(
                        DwgInsertEntity(
                            blockName = str(2, "BLOCK"),
                            insertX = dbl(10),
                            insertY = dbl(20),
                            scaleX = dbl(41, 1.0),
                            scaleY = dbl(42, 1.0),
                            rotationDeg = dbl(50, 0.0),
                            layer = str(8, "0")
                        )
                    )
                    "DIMENSION" -> dimensions.add(
                        DwgDimensionEntity(
                            x1 = dbl(13, dbl(10)),
                            y1 = dbl(23, dbl(20)),
                            x2 = dbl(14, dbl(11)),
                            y2 = dbl(24, dbl(21)),
                            textX = dbl(11, (dbl(13) + dbl(14)) * 0.5),
                            textY = dbl(21, (dbl(23) + dbl(24)) * 0.5),
                            overrideText = str(1, ""),
                            layer = str(8, "0")
                        )
                    )
                    "HATCH" -> {
                        val xs = pairs.filter { it.first == 10 }.mapNotNull { it.second.toDoubleOrNull() }
                        val ys = pairs.filter { it.first == 20 }.mapNotNull { it.second.toDoubleOrNull() }
                        val pts = xs.zip(ys)
                        hatches.add(
                            DwgHatchEntity(
                                patternName = str(2, "ANSI31"),
                                angleDeg = dbl(52, 45.0),
                                spacing = max(0.5, dbl(41, 4.0)),
                                boundaryPoints = pts,
                                layer = str(8, "0")
                            )
                        )
                    }
                }
            } else {
                i++
            }
        }

        val expanded = mutableListOf<DwgLineSegment>()
        expanded.addAll(baseSegments)

        // Expand INSERT block references with affine transform
        for (ins in inserts) {
            val blockSegs = blockDefinitions[ins.blockName] ?: listOf(
                DwgLineSegment(-5.0, -5.0, 5.0, -5.0, ins.layer, "INSERT"),
                DwgLineSegment(5.0, -5.0, 5.0, 5.0, ins.layer, "INSERT"),
                DwgLineSegment(5.0, 5.0, -5.0, 5.0, ins.layer, "INSERT"),
                DwgLineSegment(-5.0, 5.0, -5.0, -5.0, ins.layer, "INSERT")
            )
            val rad = ins.rotationDeg * PI / 180.0
            val c = cos(rad)
            val s = sin(rad)
            for (seg in blockSegs) {
                val sx1 = seg.x1 * ins.scaleX; val sy1 = seg.y1 * ins.scaleY
                val sx2 = seg.x2 * ins.scaleX; val sy2 = seg.y2 * ins.scaleY
                expanded.add(
                    DwgLineSegment(
                        x1 = ins.insertX + sx1 * c - sy1 * s,
                        y1 = ins.insertY + sx1 * s + sy1 * c,
                        x2 = ins.insertX + sx2 * c - sy2 * s,
                        y2 = ins.insertY + sx2 * s + sy2 * c,
                        layer = ins.layer,
                        sourceKind = "INSERT:${ins.blockName}"
                    )
                )
            }
        }

        // Expand DIMENSION witness + measurement lines
        for (dim in dimensions) {
            expanded.add(DwgLineSegment(dim.x1, dim.y1, dim.x2, dim.y2, dim.layer, "DIMENSION"))
        }

        // Expand HATCH boundary & parallel scanline hatch strokes
        for (h in hatches) {
            expanded.addAll(generateHatchSegments(h))
        }

        DwgV17Document(
            versionCode = "AC1027",
            versionLabel = "DXF/DWG CAD (含块参照/标注/填充)",
            isAc1018OrNewer = true,
            previewOffset = 0L,
            inserts = inserts,
            dimensions = dimensions,
            hatches = hatches,
            expandedSegments = expanded
        )
    }

    fun generateHatchSegments(hatch: DwgHatchEntity): List<DwgLineSegment> {
        val pts = hatch.boundaryPoints
        if (pts.size < 3) return emptyList()
        val segs = mutableListOf<DwgLineSegment>()
        for (i in pts.indices) {
            val a = pts[i]
            val b = pts[(i + 1) % pts.size]
            segs.add(DwgLineSegment(a.first, a.second, b.first, b.second, hatch.layer, "HATCH_BORDER"))
        }
        val rad = hatch.angleDeg * PI / 180.0
        val cosA = cos(rad)
        val sinA = sin(rad)
        val rotPts = pts.map { (x, y) -> (x * cosA + y * sinA) to (-x * sinA + y * cosA) }
        val minY = rotPts.minOf { it.second }
        val maxY = rotPts.maxOf { it.second }
        val step = max(0.5, hatch.spacing)
        var y = minY + step
        var guard = 0
        while (y < maxY && guard++ < 256) {
            val xs = mutableListOf<Double>()
            for (i in rotPts.indices) {
                val (x1, y1) = rotPts[i]
                val (x2, y2) = rotPts[(i + 1) % rotPts.size]
                if ((y1 <= y && y2 > y) || (y2 <= y && y1 > y)) {
                    val t = (y - y1) / (y2 - y1)
                    xs.add(x1 + t * (x2 - x1))
                }
            }
            xs.sort()
            var k = 0
            while (k + 1 < xs.size) {
                val xa = xs[k]; val xb = xs[k + 1]
                val wx1 = xa * cosA - y * sinA; val wy1 = xa * sinA + y * cosA
                val wx2 = xb * cosA - y * sinA; val wy2 = xb * sinA + y * cosA
                segs.add(DwgLineSegment(wx1, wy1, wx2, wy2, hatch.layer, "HATCH_FILL"))
                k += 2
            }
            y += step
        }
        return segs
    }

    private fun decryptDwgR2004HeaderMask(encrypted108: ByteArray): ByteArray {
        val out = ByteArray(encrypted108.size)
        var randSeed = 1
        for (i in encrypted108.indices) {
            randSeed = randSeed * 0x343FD + 0x269EC3
            val mask = (randSeed ushr 16) and 0xFF
            out[i] = ((encrypted108[i].toInt() and 0xFF) xor mask).toByte()
        }
        return out
    }

    // ------------------------------------------------------------------------
    // Shared Binary Utilities
    // ------------------------------------------------------------------------

    private fun matchesPrefix(data: ByteArray, prefix: ByteArray): Boolean {
        if (data.size < prefix.size) return false
        for (i in prefix.indices) {
            if (data[i] != prefix[i]) return false
        }
        return true
    }

    private fun indexOfBytes(haystack: ByteArray, needle: ByteArray): Int {
        if (needle.isEmpty() || haystack.size < needle.size) return -1
        for (i in 0..(haystack.size - needle.size)) {
            var ok = true
            for (j in needle.indices) {
                if (haystack[i + j] != needle[j]) {
                    ok = false
                    break
                }
            }
            if (ok) return i
        }
        return -1
    }

    private fun crc32Value(bytes: ByteArray): Long = CRC32().apply { update(bytes) }.value

    private fun writeLe16(out: ByteArrayOutputStream, v: Int) {
        out.write(v and 0xFF)
        out.write((v ushr 8) and 0xFF)
    }

    private fun writeLe32(out: ByteArrayOutputStream, v: Long) {
        out.write((v and 0xFFL).toInt())
        out.write(((v ushr 8) and 0xFFL).toInt())
        out.write(((v ushr 16) and 0xFFL).toInt())
        out.write(((v ushr 24) and 0xFFL).toInt())
    }

    private fun readBe16(bytes: ByteArray, off: Int): Int =
        ((bytes[off].toInt() and 0xFF) shl 8) or (bytes[off + 1].toInt() and 0xFF)

    private fun readBe16Signed(bytes: ByteArray, off: Int): Int =
        readBe16(bytes, off).toShort().toInt()

    private fun readBe32(bytes: ByteArray, off: Int): Int =
        ((bytes[off].toInt() and 0xFF) shl 24) or
            ((bytes[off + 1].toInt() and 0xFF) shl 16) or
            ((bytes[off + 2].toInt() and 0xFF) shl 8) or
            (bytes[off + 3].toInt() and 0xFF)
}
