package cn.fwpt.pinshot.mobile.core

import android.app.WallpaperManager
import android.content.ContentUris
import android.content.Context
import android.content.SharedPreferences
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.pdf.PdfDocument
import android.graphics.pdf.PdfRenderer
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.provider.MediaStore
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.FileOutputStream
import java.security.MessageDigest
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

data class AnimatedGifSequence(
    val frames: List<Bitmap>,
    val delaysMs: List<Int>
)

enum class AndroidBatchMode(val label: String) {
    CONVERT_COMPRESS("批量转格式 / 压体积 / 水印"),
    COLLAGE_GRID("创意宫格拼图"),
    STITCH_VERTICAL("纵向长拼图"),
    STITCH_HORIZONTAL("横向拼图"),
    MERGE_PDF("合并多页 PDF"),
    MAKE_GIF("多图合成 GIF")
}

data class AndroidBatchResult(
    val succeeded: Int,
    val failed: Int,
    val summaryMessage: String
)

/**
 * Android native bridge powering the standalone PinShot Photo Viewer:
 * MediaStore albums, ExifInterface metadata, PdfRenderer multi-page PDF viewing,
 * WallpaperManager, multi-up PrintManager, target-KB compression, creative collage,
 * watermark stamping, duplicate scan, and batch conversion/GIF/PDF export.
 */
object AndroidPhotoViewerBridge {

    fun scanDeviceAlbums(context: Context, limit: Int = 400): List<PhotoViewerAlbumItem> {
        val out = mutableListOf<PhotoViewerAlbumItem>()
        val projection = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DISPLAY_NAME,
            MediaStore.Images.Media.BUCKET_DISPLAY_NAME,
            MediaStore.Images.Media.SIZE,
            MediaStore.Images.Media.DATE_MODIFIED,
            MediaStore.Images.Media.WIDTH,
            MediaStore.Images.Media.HEIGHT
        )
        runCatching {
            context.contentResolver.query(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                projection,
                null,
                null,
                "${MediaStore.Images.Media.DATE_MODIFIED} DESC"
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media._ID)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DISPLAY_NAME)
                val bucketCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.BUCKET_DISPLAY_NAME)
                val sizeCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.SIZE)
                val modCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DATE_MODIFIED)
                val wCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.WIDTH)
                val hCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.HEIGHT)
                while (cursor.moveToNext() && out.size < limit) {
                    val id = cursor.getLong(idCol)
                    val name = cursor.getString(nameCol) ?: "IMG_$id.jpg"
                    val bucket = cursor.getString(bucketCol)?.takeIf { it.isNotBlank() } ?: "相册"
                    val uri = ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)
                    val ext = name.substringAfterLast('.', "JPG").uppercase()
                    out.add(
                        PhotoViewerAlbumItem(
                            id = "ms_$id",
                            uriString = uri.toString(),
                            displayName = name,
                            bucketName = bucket,
                            formatLabel = ext,
                            sizeBytes = cursor.getLong(sizeCol).coerceAtLeast(0L),
                            modifiedSec = cursor.getLong(modCol).coerceAtLeast(0L),
                            width = cursor.getInt(wCol).coerceAtLeast(0),
                            height = cursor.getInt(hCol).coerceAtLeast(0),
                            isPdf = false
                        )
                    )
                }
            }
        }
        return out
    }

    fun readExifFromUri(context: Context, uri: Uri): PhotoExifInfo {
        return runCatching {
            context.contentResolver.openInputStream(uri)?.use { stream ->
                val exif = ExifInterface(stream)
                val make = exif.getAttribute(ExifInterface.TAG_MAKE)?.trim().orEmpty()
                val model = exif.getAttribute(ExifInterface.TAG_MODEL)?.trim().orEmpty()
                val date = exif.getAttribute(ExifInterface.TAG_DATETIME_ORIGINAL)?.trim()
                    ?: exif.getAttribute(ExifInterface.TAG_DATETIME)?.trim().orEmpty()
                val expRaw = exif.getAttribute(ExifInterface.TAG_EXPOSURE_TIME)?.toDoubleOrNull()
                val exposure = when {
                    expRaw == null || expRaw <= 0.0 -> ""
                    expRaw >= 1.0 -> String.format(java.util.Locale.US, "%.1f s", expRaw)
                    else -> "1/${(1.0 / expRaw).roundToInt().coerceAtLeast(1)} s"
                }
                val fRaw = exif.getAttribute(ExifInterface.TAG_F_NUMBER)?.toDoubleOrNull()
                val fNum = if (fRaw != null && fRaw > 0.0) String.format(java.util.Locale.US, "f/%.1f", fRaw) else ""
                val iso = exif.getAttribute(ExifInterface.TAG_ISO_SPEED_RATINGS)?.trim().orEmpty()
                val focalRaw = exif.getAttributeDouble(ExifInterface.TAG_FOCAL_LENGTH, -1.0)
                val focal = if (focalRaw > 0.0) "${focalRaw.roundToInt()} mm" else ""
                val flash = exif.getAttribute(ExifInterface.TAG_FLASH)?.let {
                    if ((it.toIntOrNull() ?: 0) and 1 == 1) "已闪光" else "未闪光"
                }.orEmpty()
                val wb = exif.getAttribute(ExifInterface.TAG_WHITE_BALANCE)?.let {
                    if (it == "0") "自动白平衡" else "手动白平衡"
                }.orEmpty()
                val latLong = FloatArray(2)
                @Suppress("DEPRECATION")
                val hasGps = exif.getLatLong(latLong)
                val hasAny = listOf(make, model, date, exposure, fNum, iso, focal).any { it.isNotBlank() } || hasGps
                PhotoExifInfo(
                    hasExif = hasAny,
                    cameraMake = make,
                    cameraModel = model,
                    dateTaken = date,
                    exposureTime = exposure,
                    fNumber = fNum,
                    iso = iso,
                    focalLength = focal,
                    flash = flash,
                    whiteBalance = wb,
                    gpsLat = if (hasGps) latLong[0].toDouble() else null,
                    gpsLon = if (hasGps) latLong[1].toDouble() else null
                )
            } ?: PhotoExifInfo()
        }.getOrDefault(PhotoExifInfo())
    }

    /**
     * Decodes an animated GIF (using exact per-frame GIF89a timing from `inspectGifFrames` + Movie)
     * or animated WebP (via API 28+ ImageDecoder + AnimatedImageDrawable) into stepped frames so
     * users can play/pause, step prev/next, and extract individual or all frames as PNG.
     */
    @Suppress("DEPRECATION")
    fun decodeAnimatedImageFrames(context: Context, uri: Uri, maxFrames: Int = 48): AnimatedGifSequence? {
        return runCatching {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return null
            val isGif = bytes.size >= 6 &&
                bytes[0] == 'G'.code.toByte() &&
                bytes[1] == 'I'.code.toByte() &&
                bytes[2] == 'F'.code.toByte()
            if (isGif) {
                val frameMeta = PhotoViewerAlgorithms.inspectGifFrames(bytes)
                val movie = android.graphics.Movie.decodeByteArray(bytes, 0, bytes.size) ?: return null
                val dur = movie.duration()
                val w = movie.width().coerceIn(1, 1080)
                val h = movie.height().coerceIn(1, 1080)
                if (w <= 1 || h <= 1) return null

                val count = if (frameMeta.size > 1) {
                    frameMeta.size.coerceAtMost(maxFrames)
                } else {
                    if (dur <= 0) return null
                    (dur / 100).coerceIn(2, maxFrames)
                }
                val frames = ArrayList<Bitmap>(count)
                val delays = ArrayList<Int>(count)
                var elapsedMs = 0
                val fallbackStep = if (dur > 0) max(40, dur / count) else 100
                for (i in 0 until count) {
                    val delayMs = frameMeta.getOrNull(i)?.delayMs ?: fallbackStep
                    val sampleTime = if (dur > 0) elapsedMs.coerceIn(0, max(0, dur - 1)) else 0
                    movie.setTime(sampleTime)
                    val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                    val canvas = Canvas(bmp)
                    movie.draw(canvas, 0f, 0f)
                    frames.add(bmp)
                    delays.add(delayMs.coerceIn(20, 10_000))
                    elapsedMs += delayMs
                }
                return@runCatching if (frames.size > 1) AnimatedGifSequence(frames, delays) else null
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && PhotoViewerAlgorithms.isAnimatedWebp(bytes)) {
                val source = ImageDecoder.createSource(context.contentResolver, uri)
                val drawable = ImageDecoder.decodeDrawable(source)
                if (drawable is AnimatedImageDrawable) {
                    val rawW = drawable.intrinsicWidth.coerceAtLeast(1)
                    val rawH = drawable.intrinsicHeight.coerceAtLeast(1)
                    val scale = min(1f, 960f / max(rawW, rawH).toFloat())
                    val tw = (rawW * scale).roundToInt().coerceIn(1, 960)
                    val th = (rawH * scale).roundToInt().coerceIn(1, 960)
                    drawable.setBounds(0, 0, tw, th)
                    val frames = ArrayList<Bitmap>(12)
                    val delays = ArrayList<Int>(12)
                    val sampleStepMs = 90L
                    val maxSamples = min(maxFrames, 14)
                    try {
                        drawable.start()
                        var prevHash = 0L
                        for (i in 0 until maxSamples) {
                            val bmp = Bitmap.createBitmap(tw, th, Bitmap.Config.ARGB_8888)
                            val canvas = Canvas(bmp)
                            drawable.draw(canvas)
                            val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bmp)
                            val hash = PhotoViewerAlgorithms.computeRgbaDhash(rgba, tw, th)
                            if (i == 0 || hash != prevHash) {
                                frames.add(bmp)
                                delays.add(sampleStepMs.toInt())
                                prevHash = hash
                            } else {
                                bmp.recycle()
                            }
                            if (i + 1 < maxSamples) {
                                Thread.sleep(sampleStepMs)
                            }
                        }
                    } finally {
                        drawable.stop()
                    }
                    if (frames.size > 1) {
                        return@runCatching AnimatedGifSequence(frames, delays)
                    }
                    frames.forEach { it.recycle() }
                }
            }

            // v1.18 Multi-Frame Container Unpack: Multi-Page TIFF, Multi-Size .ico/.cur, Animated HEIC/AVIF & APNG (#5)
            val unpacked = PhotoUltimateV18Engine.unpackMultiFrameContainer(bytes).getOrNull()
            if (unpacked != null && unpacked.frames.size > 1) {
                val capped = unpacked.frames.take(maxFrames)
                val frames = ArrayList<Bitmap>(capped.size)
                val delays = ArrayList<Int>(capped.size)
                for (layer in capped) {
                    frames.add(StudioBitmapEngine.rgbaBytesToBitmap(layer.rgba, layer.width, layer.height))
                    delays.add(layer.delayMs.coerceIn(30, 10_000))
                }
                return@runCatching AnimatedGifSequence(frames, delays)
            }
            null
        }.getOrNull()
    }

    // =========================================================================
    // v1.18 Multi-Frame Unpack (#5), 32-Bit HDR PSD/PSB & OpenEXR (#7),
    // CAD Layer/Layout & Vector SVG/PDF (#10), and Universal Audio Studio (#21)
    // =========================================================================

    fun unpackMultiFrameContainerBytes(
        bytes: ByteArray,
        fileNameHint: String = ""
    ): Result<MultiFrameUnpackResult> {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(java.util.Locale.ROOT)
        return when {
            ext == "tif" || ext == "tiff" -> PhotoUltimateV18Engine.unpackMultiPageTiff(bytes)
                .recoverCatching { PhotoUltimateV18Engine.unpackMultiFrameContainer(bytes).getOrThrow() }
            ext == "ico" || ext == "cur" -> PhotoUltimateV18Engine.unpackIcoOrCur(bytes)
                .recoverCatching { PhotoUltimateV18Engine.unpackMultiFrameContainer(bytes).getOrThrow() }
            ext in setOf("heic", "heif", "heics", "avif", "avifs") -> PhotoUltimateV18Engine.unpackAnimatedIsoBmff(bytes)
                .recoverCatching { PhotoUltimateV18Engine.unpackMultiFrameContainer(bytes).getOrThrow() }
            else -> PhotoUltimateV18Engine.unpackMultiFrameContainer(bytes)
        }
    }

    fun unpackMultiFrameFromUri(
        context: Context,
        uri: Uri,
        fileNameHint: String = ""
    ): Result<Pair<MultiFrameUnpackResult, List<Bitmap>>> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取多帧图像文件")
        val unpack = unpackMultiFrameContainerBytes(raw, fileNameHint).getOrThrow()
        val bitmaps = unpack.frames.map { layer ->
            StudioBitmapEngine.rgbaBytesToBitmap(layer.rgba, layer.width, layer.height)
        }
        unpack to bitmaps
    }

    fun exportSingleUnpackedFrameToGallery(
        context: Context,
        layer: MultiFrameLayer,
        prefix: String = "PinShot_Layer"
    ): Result<String> = runCatching {
        val pngBytes = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(layer.rgba, layer.width, layer.height)
        val fname = "${prefix}_F${(layer.index + 1).toString().padStart(2, '0')}_${layer.width}x${layer.height}_${System.currentTimeMillis() / 1000L}.png"
        StudioBitmapEngine.saveImageToGallery(context, pngBytes, fname, "image/png").getOrThrow()
        fname
    }

    fun exportAllUnpackedFramesToGallery(
        context: Context,
        unpack: MultiFrameUnpackResult,
        prefix: String = "PinShot_Unpack"
    ): AndroidBatchResult {
        if (unpack.frames.isEmpty()) return AndroidBatchResult(0, 0, "没有可导出的图层或帧")
        val stamp = System.currentTimeMillis() / 1000L
        var ok = 0
        var fail = 0
        for (layer in unpack.frames) {
            val pngBytes = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(layer.rgba, layer.width, layer.height)
            val fname = "${prefix}_${stamp}_${(layer.index + 1).toString().padStart(2, '0')}_${layer.width}x${layer.height}.png"
            if (StudioBitmapEngine.saveImageToGallery(context, pngBytes, fname, "image/png").isSuccess) ok++ else fail++
        }
        return AndroidBatchResult(ok, fail, "${unpack.containerLabel} 拆解完成：已导出 $ok 张高清 PNG 至相册")
    }

    fun isOpenExrBytes(bytes: ByteArray): Boolean =
        bytes.size >= 4 &&
            bytes[0] == 0x76.toByte() &&
            bytes[1] == 0x2F.toByte() &&
            bytes[2] == 0x31.toByte() &&
            bytes[3] == 0x01.toByte()

    fun isPsdOrPsbBytes(bytes: ByteArray): Boolean =
        bytes.size >= 26 &&
            bytes[0] == '8'.code.toByte() &&
            bytes[1] == 'B'.code.toByte() &&
            bytes[2] == 'P'.code.toByte() &&
            bytes[3] == 'S'.code.toByte()

    fun isPsdOrPsb32BitHdr(bytes: ByteArray): Boolean {
        if (!isPsdOrPsbBytes(bytes)) return false
        val bitDepth = ((bytes[22].toInt() and 0xFF) shl 8) or (bytes[23].toInt() and 0xFF)
        return bitDepth == 32
    }

    /**
     * Primary 32-bit Float HDR PSD/PSB (ACES Filmic) & compressed EXR decoder (#7),
     * falling back to v1.16 standard 8/16-bit PSD layer compositor only when bitDepth != 32.
     */
    fun decodeHdrPsdOrOpenExrRgbaV18(
        bytes: ByteArray,
        fileNameHint: String = "",
        exposureEv: Float = 0f
    ): Result<Pair<RgbaImageBuffer, String>> = runCatching {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(java.util.Locale.ROOT)
        when {
            isOpenExrBytes(bytes) || ext == "exr" -> {
                val buf = PhotoUltimateV18Engine.decodeOpenExrV18(bytes, exposureEv).getOrThrow()
                buf to "高动态 EXR 浮点影像 (${buf.width}×${buf.height} · ACES 色调映射)"
            }
            isPsdOrPsb32BitHdr(bytes) -> {
                val isPsb = (((bytes[4].toInt() and 0xFF) shl 8) or (bytes[5].toInt() and 0xFF)) == 2 || ext == "psb"
                val buf = PhotoUltimateV18Engine.decodePsdOrPsb32FloatHdr(bytes, exposureEv).getOrThrow()
                buf to "32 位高动态 ${if (isPsb) "PSB" else "PSD"} (${buf.width}×${buf.height} · ACES 色调映射)"
            }
            isPsdOrPsbBytes(bytes) || ext == "psd" || ext == "psb" -> {
                val psd = PhotoViewerUltimateEngine.parsePsdDocument(bytes)
                    ?: error("无法解析该 PSD/PSB 设计稿")
                val vis = psd.layers.filter { it.visibleByDefault }.map { it.index }.toSet()
                    .ifEmpty { psd.layers.map { it.index }.toSet() }
                val comp = PhotoViewerUltimateEngine.compositePsdLayersRgba(psd, vis, checkerboardBackdrop = false)
                comp to "${psd.bitDepth} 位标准 PSD 图层合成 (${comp.width}×${comp.height})"
            }
            else -> error("不支持的高动态或分层影像格式")
        }
    }

    fun decodeHdrPsdOrOpenExrBitmapV18(
        bytes: ByteArray,
        fileNameHint: String = "",
        exposureEv: Float = 0f
    ): Result<Pair<Bitmap, String>> =
        decodeHdrPsdOrOpenExrRgbaV18(bytes, fileNameHint, exposureEv).mapCatching { (buf, label) ->
            StudioBitmapEngine.rgbaBytesToBitmap(buf.rgba, buf.width, buf.height) to label
        }

    fun parseCadDocumentV18(bytes: ByteArray): Result<CadDocumentV18> =
        PhotoUltimateV18Engine.parseCadDocumentV18(bytes)

    fun buildCadSceneForLayoutV18(
        doc: CadDocumentV18,
        activeLayout: String = doc.layouts.firstOrNull() ?: "Model",
        visibleLayers: Set<String> = doc.layers.filter { it.visible }.map { it.name }.toSet()
    ): CadVectorScene {
        val layoutEntities = doc.entities.filter { it.layoutName == activeLayout }
        val filtered = layoutEntities.filter { it.layer in visibleLayers }
        val mapped = filtered.map { e ->
            CadVectorEntity(
                id = e.id,
                kind = e.kind,
                layer = e.layer,
                colorRgb = e.colorRgb,
                x1 = e.x1,
                y1 = e.y1,
                x2 = e.x2,
                y2 = e.y2,
                cx = e.cx,
                cy = e.cy,
                radius = e.radius,
                startDeg = e.startDeg,
                endDeg = e.endDeg,
                points = e.points,
                closed = e.closed
            )
        }
        var minX = Double.POSITIVE_INFINITY
        var minY = Double.POSITIVE_INFINITY
        var maxX = Double.NEGATIVE_INFINITY
        var maxY = Double.NEGATIVE_INFINITY
        fun expand(x: Double, y: Double) {
            if (x < minX) minX = x; if (x > maxX) maxX = x
            if (y < minY) minY = y; if (y > maxY) maxY = y
        }
        val boundSource = mapped.ifEmpty {
            layoutEntities.map { e ->
                CadVectorEntity(e.id, e.kind, e.layer, e.colorRgb, e.x1, e.y1, e.x2, e.y2, e.cx, e.cy, e.radius, e.startDeg, e.endDeg, e.points, e.closed)
            }
        }
        for (e in boundSource) {
            when (e.kind) {
                CadEntityKind.LINE -> { expand(e.x1, e.y1); expand(e.x2, e.y2) }
                CadEntityKind.CIRCLE, CadEntityKind.ARC -> {
                    expand(e.cx - e.radius, e.cy - e.radius)
                    expand(e.cx + e.radius, e.cy + e.radius)
                }
                CadEntityKind.LWPOLYLINE -> e.points.forEach { expand(it.x, it.y) }
            }
        }
        if (!minX.isFinite()) {
            minX = doc.minX; minY = doc.minY; maxX = doc.maxX; maxY = doc.maxY
        }
        val summaries = doc.layers.map { info ->
            val countInLayout = layoutEntities.count { it.layer == info.name }
            val hexClean = info.colorHex.removePrefix("#")
            val rgb = if (hexClean.length == 6) {
                runCatching {
                    intArrayOf(
                        hexClean.substring(0, 2).toInt(16),
                        hexClean.substring(2, 4).toInt(16),
                        hexClean.substring(4, 6).toInt(16)
                    )
                }.getOrDefault(intArrayOf(226, 238, 255))
            } else intArrayOf(226, 238, 255)
            CadLayerSummary(info.name, countInLayout, rgb)
        }
        return CadVectorScene(
            formatVersion = doc.formatVersion,
            layers = summaries,
            entities = mapped,
            minX = minX,
            minY = minY,
            maxX = max(minX + 1.0, maxX),
            maxY = max(minY + 1.0, maxY)
        )
    }

    fun exportCadToVectorSvgTextV18(
        doc: CadDocumentV18,
        activeLayout: String,
        visibleLayers: Set<String>,
        canvasWidth: Int = 1200
    ): String = PhotoUltimateV18Engine.exportCadToVectorSvgV18(doc, activeLayout, visibleLayers, canvasWidth)

    fun exportCadToVectorPdfBytesV18(
        doc: CadDocumentV18,
        activeLayout: String,
        visibleLayers: Set<String>
    ): ByteArray = PhotoUltimateV18Engine.exportCadToVectorPdfV18(doc, activeLayout, visibleLayers)

    fun exportCadVectorSvgToDownloadsV18(
        context: Context,
        doc: CadDocumentV18,
        activeLayout: String,
        visibleLayers: Set<String>,
        baseName: String = "PinShot_CAD"
    ): Result<String> = runCatching {
        val svgText = exportCadToVectorSvgTextV18(doc, activeLayout, visibleLayers)
        val safeBase = baseName.substringBeforeLast('.').replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "PinShot_CAD" }
        val safeLayout = activeLayout.replace(Regex("""[\\/:*?"<>|\s]"""), "_").ifBlank { "Model" }
        val fname = "${safeBase}_${safeLayout}_${System.currentTimeMillis() / 1000L}.svg"
        StudioBitmapEngine.saveFileToDownloads(
            context,
            svgText.toByteArray(java.nio.charset.StandardCharsets.UTF_8),
            fname,
            "image/svg+xml"
        ).getOrThrow()
        fname
    }

    fun exportCadVectorPdfToDownloadsV18(
        context: Context,
        doc: CadDocumentV18,
        activeLayout: String,
        visibleLayers: Set<String>,
        baseName: String = "PinShot_CAD"
    ): Result<String> = runCatching {
        val pdfBytes = exportCadToVectorPdfBytesV18(doc, activeLayout, visibleLayers)
        val safeBase = baseName.substringBeforeLast('.').replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "PinShot_CAD" }
        val safeLayout = activeLayout.replace(Regex("""[\\/:*?"<>|\s]"""), "_").ifBlank { "Model" }
        val fname = "${safeBase}_${safeLayout}_${System.currentTimeMillis() / 1000L}.pdf"
        StudioBitmapEngine.saveFileToDownloads(context, pdfBytes, fname, "application/pdf").getOrThrow()
        fname
    }

    fun isolateVocalsFromUniversalWavBytesV18(
        wavBytes: ByteArray,
        mode: VocalIsolationMode,
        strength: Float = 0.92f
    ): Result<Pair<DecodedWavAudio, ByteArray>> = runCatching {
        val decoded = CloudVaultAndKaraokeV17Engine.decodeUniversalWav(wavBytes).getOrThrow()
        val isolated = CloudVaultAndKaraokeV17Engine.isolateVocalsFromWavBytes(wavBytes, mode, strength).getOrThrow()
        decoded to isolated
    }

    fun readAudioMetadataTagsV18(
        bytes: ByteArray,
        fileNameHint: String = ""
    ): Result<AudioMetadataTags> = AudioTagAndLyricsV17.readTags(bytes, fileNameHint)

    fun writeAudioMetadataTagsV18(
        bytes: ByteArray,
        tags: AudioMetadataTags,
        fileNameHint: String = ""
    ): Result<ByteArray> = AudioTagAndLyricsV17.writeTags(bytes, tags, fileNameHint)

    fun isolateAudioUriToWavDownloadsV18(
        context: Context,
        uri: Uri,
        fileNameHint: String,
        mode: VocalIsolationMode,
        strength: Float = 0.92f
    ): Result<Pair<String, String>> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取所选音频文件")
        val isWav = raw.size >= 12 &&
            String(raw, 0, 4, java.nio.charset.StandardCharsets.US_ASCII) == "RIFF" &&
            String(raw, 8, 4, java.nio.charset.StandardCharsets.US_ASCII) == "WAVE"
        val wavInput = if (isWav) {
            raw
        } else {
            decodeCompressedAudioToStereoWav16(context, uri).getOrThrow()
        }
        val (decodedInfo, outWav) = isolateVocalsFromUniversalWavBytesV18(wavInput, mode, strength).getOrThrow()
        val stem = fileNameHint.substringBeforeLast('.').replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "PinShot_Audio" }
        val modeSuffix = when (mode) {
            VocalIsolationMode.KARAOKE_ACCOMPANIMENT -> "伴奏"
            VocalIsolationMode.VOCAL_SOLO -> "人声"
            VocalIsolationMode.ORIGINAL -> "原声"
        }
        val fname = "${stem}_${modeSuffix}_${System.currentTimeMillis() / 1000L}.wav"
        val savedPath = StudioBitmapEngine.saveFileToDownloads(context, outWav, fname, "audio/wav").getOrThrow()
        val detail = "${decodedInfo.sampleRateHz}Hz · ${decodedInfo.bitsPerSample}bit${if (decodedInfo.isFloat) " 浮点" else ""}"
        fname to "$savedPath ($detail)"
    }

    fun readAudioTagsFromUriV18(
        context: Context,
        uri: Uri,
        fileNameHint: String
    ): Result<AudioMetadataTags> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取音频文件标签")
        readAudioMetadataTagsV18(raw, fileNameHint).getOrThrow()
    }

    fun writeAudioTagsToDownloadsV18(
        context: Context,
        uri: Uri,
        fileNameHint: String,
        tags: AudioMetadataTags
    ): Result<String> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取待写入标签的音频文件")
        val updated = writeAudioMetadataTagsV18(raw, tags, fileNameHint).getOrThrow()
        val ext = fileNameHint.substringAfterLast('.', tags.format.lowercase(java.util.Locale.ROOT)).ifBlank { "mp3" }
        val stem = fileNameHint.substringBeforeLast('.').replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "PinShot_Tagged" }
        val fname = "${stem}_已写标签.${ext.lowercase(java.util.Locale.ROOT)}"
        val mime = CloudVaultAndKaraokeV17Engine.guessVaultMimeType(fname)
        StudioBitmapEngine.saveFileToDownloads(context, updated, fname, mime).getOrThrow()
        fname
    }

    /** Backward-compatible alias for animated GIF / WebP frame decoding. */
    fun decodeAnimatedGifFrames(context: Context, uri: Uri, maxFrames: Int = 48): AnimatedGifSequence? =
        decodeAnimatedImageFrames(context, uri, maxFrames)

    /** Extracts every frame of an active animated GIF / WebP sequence as PNG files to gallery. */
    fun extractAllAnimationFramesToGallery(
        context: Context,
        sequence: AnimatedGifSequence,
        prefix: String = "PinShot_Frame"
    ): AndroidBatchResult {
        if (sequence.frames.isEmpty()) return AndroidBatchResult(0, 0, "当前没有可导出的动画帧")
        val stamp = System.currentTimeMillis() / 1000L
        var ok = 0
        var fail = 0
        for ((idx, frame) in sequence.frames.withIndex()) {
            val bytes = StudioBitmapEngine.encodeBitmapBytes(frame, ExportImageFormat.PNG, 100)
            val fname = "${prefix}_${stamp}_F${(idx + 1).toString().padStart(3, '0')}.png"
            if (StudioBitmapEngine.saveImageToGallery(context, bytes, fname, "image/png").isSuccess) {
                ok++
            } else {
                fail++
            }
        }
        return AndroidBatchResult(ok, fail, "动图拆帧完成：已保存 $ok 帧高清 PNG 至相册（失败 $fail 帧）")
    }

    /**
     * Strips GPS / Camera EXIF / XMP / IPTC / Comment metadata cleanly.
     * For JPEG inputs, uses lossless marker filtering (`stripJpegExifLossless`) with zero recompression.
     * Returns `Pair(savedFileName, wasLossless)`.
     */
    fun exportLosslessExifStrippedPhoto(
        context: Context,
        uri: Uri?,
        fallbackBitmap: Bitmap?
    ): Result<Pair<String, Boolean>> = runCatching {
        val stamp = System.currentTimeMillis() / 1000L
        val raw = uri?.let { u ->
            runCatching { context.contentResolver.openInputStream(u)?.use { it.readBytes() } }.getOrNull()
        }
        if (raw != null && raw.size >= 8) {
            val container = PhotoUltimateV18Engine.detectImageContainer(raw)
            if (container != LosslessImageContainer.UNKNOWN) {
                val stripped = PhotoUltimateV18Engine.losslessStripPrivacyMetadataV18(raw).getOrThrow()
                val fname = "PinShot_CleanLossless_$stamp.${container.ext}"
                StudioBitmapEngine.saveImageToGallery(context, stripped.bytes, fname, container.mime).getOrThrow()
                return@runCatching Pair(fname, stripped.wasLossless)
            }
        }
        val bmp = fallbackBitmap ?: error("没有可导出的图片画面")
        val bytes = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 94)
        val fname = "PinShot_Clean_$stamp.jpg"
        StudioBitmapEngine.saveImageToGallery(context, bytes, fname, "image/jpeg").getOrThrow()
        Pair(fname, false)
    }

    fun exportLosslessRotatedPhotoV18(
        context: Context,
        uri: Uri,
        quarterTurnsCW: Int
    ): Result<Pair<String, String>> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取源图片字节")
        val res = PhotoUltimateV18Engine.losslessRotateImageV18(raw, quarterTurnsCW).getOrThrow()
        val fname = "PinShot_RotLossless_${System.currentTimeMillis() / 1000L}.${res.container.ext}"
        StudioBitmapEngine.saveImageToGallery(context, res.bytes, fname, res.container.mime).getOrThrow()
        fname to res.summary
    }

    fun exportLosslessTimestampEditedPhotoV18(
        context: Context,
        uri: Uri,
        exifTimestamp: String
    ): Result<Pair<String, String>> = runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: error("无法读取源图片字节")
        val res = PhotoUltimateV18Engine.losslessEditCaptureTimestampV18(raw, exifTimestamp).getOrThrow()
        val fname = "PinShot_TimeEdit_${System.currentTimeMillis() / 1000L}.${res.container.ext}"
        StudioBitmapEngine.saveImageToGallery(context, res.bytes, fname, res.container.mime).getOrThrow()
        fname to res.summary
    }

    fun exportMultiSizeIcoFromBitmapV18(
        context: Context,
        bitmap: Bitmap,
        sizes: List<Int> = listOf(16, 32, 48, 64, 128, 256)
    ): Result<String> = runCatching {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bitmap)
        val icoBytes = PhotoUltimateV18Engine.packMultiSizeIco(RgbaImageBuffer(rgba, bitmap.width, bitmap.height), sizes).getOrThrow()
        val fname = "PinShot_Icon_${System.currentTimeMillis() / 1000L}.ico"
        StudioBitmapEngine.saveFileToDownloads(context, icoBytes, fname, "image/x-icon").getOrThrow()
        fname
    }

    fun exportSmartLongImagePagesV18(
        context: Context,
        bitmap: Bitmap,
        preset: LongImageAspectPreset = LongImageAspectPreset.PORTRAIT_3_4
    ): AndroidBatchResult {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bitmap)
        val pages = PhotoUltimateV18Engine.sliceLongImageSmartPagesV18(rgba, bitmap.width, bitmap.height, preset)
        val stamp = System.currentTimeMillis() / 1000L
        var ok = 0; var fail = 0
        for (p in pages) {
            val bmp = StudioBitmapEngine.rgbaBytesToBitmap(p.rgba, p.width, p.height)
            val png = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.PNG, 100)
            bmp.recycle()
            val fname = "PinShot_LongPage_${stamp}_P${p.pageIndex + 1}.png"
            if (StudioBitmapEngine.saveImageToGallery(context, png, fname, "image/png").isSuccess) ok++ else fail++
        }
        return AndroidBatchResult(ok, fail, "智能避文字防截断切图完成：共导出 $ok 张分页图至相册")
    }

    fun exportCustomGridV18(
        context: Context,
        bitmap: Bitmap,
        rows: Int,
        cols: Int,
        cornerRadiusPx: Int = 0,
        paddingPx: Int = 0
    ): AndroidBatchResult {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bitmap)
        val tiles = PhotoUltimateV18Engine.sliceCustomGridV18(rgba, bitmap.width, bitmap.height, rows, cols, cornerRadiusPx, paddingPx)
        val stamp = System.currentTimeMillis() / 1000L
        var ok = 0; var fail = 0
        for (t in tiles) {
            val bmp = StudioBitmapEngine.rgbaBytesToBitmap(t.rgba, t.width, t.height)
            val png = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.PNG, 100)
            bmp.recycle()
            val fname = "PinShot_Grid_${rows}x${cols}_${stamp}_${t.index + 1}.png"
            if (StudioBitmapEngine.saveImageToGallery(context, png, fname, "image/png").isSuccess) ok++ else fail++
        }
        return AndroidBatchResult(ok, fail, "自定义 ${rows}×${cols} 切图完成：共导出 $ok 张切片至相册")
    }

    /**
     * Decodes any compressed audio/video URI (MP3/FLAC/M4A/AAC/OGG/OPUS/MP4/MKV) to 16-bit stereo PCM
     * via Android hardware MediaExtractor + MediaCodec for universal vocal/accompaniment isolation (#21).
     */
    fun decodeCompressedAudioToStereoWav16(
        context: Context,
        uri: Uri,
        maxDurationSec: Int = 180
    ): Result<ByteArray> = runCatching {
        val extractor = android.media.MediaExtractor()
        val pfd = context.contentResolver.openFileDescriptor(uri, "r") ?: error("无法读取音频文件")
        pfd.use { fd ->
            extractor.setDataSource(fd.fileDescriptor)
            var audioTrack = -1
            var format: android.media.MediaFormat? = null
            for (i in 0 until extractor.trackCount) {
                val fmt = extractor.getTrackFormat(i)
                val mime = fmt.getString(android.media.MediaFormat.KEY_MIME).orEmpty()
                if (mime.startsWith("audio/")) {
                    audioTrack = i; format = fmt; break
                }
            }
            require(audioTrack >= 0 && format != null) { "文件中未检测到音频轨道" }
            extractor.selectTrack(audioTrack)
            val mime = format!!.getString(android.media.MediaFormat.KEY_MIME)!!
            val sampleRate = if (format!!.containsKey(android.media.MediaFormat.KEY_SAMPLE_RATE)) format!!.getInteger(android.media.MediaFormat.KEY_SAMPLE_RATE) else 44100
            val channels = if (format!!.containsKey(android.media.MediaFormat.KEY_CHANNEL_COUNT)) format!!.getInteger(android.media.MediaFormat.KEY_CHANNEL_COUNT) else 2
            val maxSamples = sampleRate * 2 * maxDurationSec.coerceIn(5, 600)

            val codec = android.media.MediaCodec.createDecoderByType(mime)
            val pcmOut = ByteArrayOutputStream(min(maxSamples * 2, 2 * 1024 * 1024))
            try {
                codec.configure(format, null, null, 0)
                codec.start()
                val info = android.media.MediaCodec.BufferInfo()
                var eosIn = false
                var eosOut = false
                while (!eosOut && pcmOut.size() < maxSamples * 2) {
                    if (!eosIn) {
                        val inIdx = codec.dequeueInputBuffer(10_000L)
                        if (inIdx >= 0) {
                            val inBuf = codec.getInputBuffer(inIdx)
                            if (inBuf != null) {
                                val read = extractor.readSampleData(inBuf, 0)
                                if (read < 0) {
                                    codec.queueInputBuffer(inIdx, 0, 0, 0L, android.media.MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                                    eosIn = true
                                } else {
                                    codec.queueInputBuffer(inIdx, 0, read, extractor.sampleTime, 0)
                                    extractor.advance()
                                }
                            }
                        }
                    }
                    val outIdx = codec.dequeueOutputBuffer(info, 10_000L)
                    if (outIdx >= 0) {
                        val outBuf = codec.getOutputBuffer(outIdx)
                        if (outBuf != null && info.size > 0) {
                            val chunk = ByteArray(info.size)
                            outBuf.position(info.offset)
                            outBuf.get(chunk)
                            if (channels == 1) {
                                // Duplicate mono 16-bit samples to stereo
                                var k = 0
                                while (k + 1 < chunk.size) {
                                    pcmOut.write(chunk[k].toInt()); pcmOut.write(chunk[k + 1].toInt())
                                    pcmOut.write(chunk[k].toInt()); pcmOut.write(chunk[k + 1].toInt())
                                    k += 2
                                }
                            } else {
                                pcmOut.write(chunk)
                            }
                        }
                        codec.releaseOutputBuffer(outIdx, false)
                        if ((info.flags and android.media.MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) eosOut = true
                    }
                }
            } finally {
                runCatching { codec.stop() }
                runCatching { codec.release() }
                runCatching { extractor.release() }
            }
            val raw = pcmOut.toByteArray()
            val bb = java.nio.ByteBuffer.wrap(raw).order(java.nio.ByteOrder.LITTLE_ENDIAN)
            val shorts = ShortArray(raw.size / 2) { bb.short }
            VocalIsolationDspEngine.encodeStereoWav16(shorts, sampleRate)
        }
    }

    /** Safely removes selected duplicate photos from MediaStore where permitted by Android storage policy. */
    fun deleteDuplicateUris(context: Context, uriStrings: Collection<String>): Int {
        var deleted = 0
        for (raw in uriStrings) {
            val ok = runCatching {
                val uri = Uri.parse(raw)
                context.contentResolver.delete(uri, null, null) > 0
            }.getOrDefault(false)
            if (ok) deleted++
        }
        return deleted
    }

    fun getPdfPageCount(context: Context, uri: Uri): Int {
        return runCatching {
            context.contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                PdfRenderer(pfd).use { renderer -> renderer.pageCount }
            } ?: 0
        }.getOrDefault(0)
    }

    fun renderPdfPageBitmap(context: Context, uri: Uri, pageIndex: Int, maxEdge: Int = 1600): Bitmap? {
        return runCatching {
            context.contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                PdfRenderer(pfd).use { renderer ->
                    if (renderer.pageCount <= 0) return null
                    val safeIdx = pageIndex.coerceIn(0, renderer.pageCount - 1)
                    renderer.openPage(safeIdx).use { page ->
                        val scale = min(2.5f, maxEdge.toFloat() / max(1, max(page.width, page.height)).toFloat())
                        val tw = (page.width * scale).roundToInt().coerceIn(200, maxEdge)
                        val th = (page.height * scale).roundToInt().coerceIn(200, maxEdge)
                        val bmp = Bitmap.createBitmap(tw, th, Bitmap.Config.ARGB_8888)
                        val c = Canvas(bmp)
                        c.drawColor(Color.WHITE)
                        page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        bmp
                    }
                }
            }
        }.getOrNull()
    }

    fun setPhoneWallpaper(context: Context, bitmap: Bitmap, targetFlag: Int = WallpaperManager.FLAG_SYSTEM): Result<Unit> =
        runCatching {
            val wm = WallpaperManager.getInstance(context)
            wm.setBitmap(bitmap, null, true, targetFlag)
        }

    /** Multi-up sheet printing (1 / 2 / 4 / 9 photos per A4 page — ideal for electronic invoices & photos). */
    fun printBitmapsMultiUp(
        context: Context,
        bitmaps: List<Bitmap>,
        perPage: Int,
        jobName: String = "瞬贴极速看图打印"
    ): Result<Unit> = runCatching {
        if (bitmaps.isEmpty()) error("没有可打印的图片")
        val pm = context.getSystemService(Context.PRINT_SERVICE) as? PrintManager
            ?: error("当前设备不支持系统打印服务")
        val safePerPage = when (perPage) {
            2, 4, 9 -> perPage
            else -> 1
        }
        val copies = bitmaps.map { it.copy(Bitmap.Config.ARGB_8888, false) }
        val adapter = object : PrintDocumentAdapter() {
            private var totalPages = 1

            override fun onLayout(
                oldAttributes: PrintAttributes?,
                newAttributes: PrintAttributes,
                cancellationSignal: CancellationSignal?,
                callback: LayoutResultCallback,
                extras: Bundle?
            ) {
                if (cancellationSignal?.isCanceled == true) {
                    callback.onLayoutCancelled()
                    return
                }
                totalPages = ceil(copies.size.toDouble() / safePerPage.toDouble()).toInt().coerceAtLeast(1)
                val info = PrintDocumentInfo.Builder("$jobName.pdf")
                    .setContentType(PrintDocumentInfo.CONTENT_TYPE_PHOTO)
                    .setPageCount(totalPages)
                    .build()
                callback.onLayoutFinished(info, true)
            }

            override fun onWrite(
                pages: Array<out PageRange>,
                destination: ParcelFileDescriptor,
                cancellationSignal: CancellationSignal?,
                callback: WriteResultCallback
            ) {
                val pdf = PdfDocument()
                val pageW = 595
                val pageH = 842
                val margin = 24
                val (cols, rows) = when (safePerPage) {
                    2 -> 1 to 2
                    4 -> 2 to 2
                    9 -> 3 to 3
                    else -> 1 to 1
                }
                val cellW = (pageW - margin * (cols + 1)) / cols
                val cellH = (pageH - margin * (rows + 1)) / rows
                try {
                    for (pIdx in 0 until totalPages) {
                        val pageInfo = PdfDocument.PageInfo.Builder(pageW, pageH, pIdx + 1).create()
                        val page = pdf.startPage(pageInfo)
                        val canvas = page.canvas
                        canvas.drawColor(Color.WHITE)
                        val start = pIdx * safePerPage
                        for (slot in 0 until safePerPage) {
                            val imgIdx = start + slot
                            if (imgIdx >= copies.size) break
                            val bmp = copies[imgIdx]
                            val col = slot % cols
                            val row = slot / cols
                            val left = margin + col * (cellW + margin)
                            val top = margin + row * (cellH + margin)
                            val scale = min(cellW.toFloat() / max(1, bmp.width), cellH.toFloat() / max(1, bmp.height))
                            val dw = (bmp.width * scale).roundToInt()
                            val dh = (bmp.height * scale).roundToInt()
                            val dx = left + (cellW - dw) / 2
                            val dy = top + (cellH - dh) / 2
                            canvas.drawBitmap(bmp, null, Rect(dx, dy, dx + dw, dy + dh), null)
                        }
                        pdf.finishPage(page)
                    }
                    FileOutputStream(destination.fileDescriptor).use { out -> pdf.writeTo(out) }
                    callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
                } catch (e: Exception) {
                    callback.onWriteFailed(e.message)
                } finally {
                    pdf.close()
                }
            }
        }
        pm.print(jobName, adapter, PrintAttributes.Builder().build())
    }

    /** Binary-search quality & gentle downscale encoder to hit an exact target file size in KB. */
    @Suppress("DEPRECATION")
    fun encodeBitmapToTargetKb(
        bitmap: Bitmap,
        format: ExportImageFormat,
        targetMaxKb: Int,
        initialQuality: Int = 90
    ): ByteArray {
        val compressFmt = when (format) {
            ExportImageFormat.PNG -> Bitmap.CompressFormat.PNG
            ExportImageFormat.JPEG -> Bitmap.CompressFormat.JPEG
            ExportImageFormat.WEBP -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Bitmap.CompressFormat.WEBP_LOSSY
            } else {
                Bitmap.CompressFormat.WEBP
            }
        }
        fun encodeOnce(bmp: Bitmap, q: Int): ByteArray {
            val baos = ByteArrayOutputStream()
            bmp.compress(compressFmt, q.coerceIn(25, 100), baos)
            return baos.toByteArray()
        }

        val first = encodeOnce(bitmap, initialQuality)
        if (targetMaxKb <= 0) return first
        val budget = targetMaxKb.coerceIn(10, 50_000) * 1024
        if (first.size <= budget) return first

        if (format != ExportImageFormat.PNG) {
            var lo = 25
            var hi = initialQuality.coerceIn(30, 98)
            var best: ByteArray? = null
            while (lo <= hi) {
                val mid = lo + (hi - lo) / 2
                val cand = encodeOnce(bitmap, mid)
                if (cand.size <= budget) {
                    best = cand
                    lo = mid + 1
                } else {
                    hi = mid - 1
                }
            }
            if (best != null) return best
        }

        var cur = bitmap
        var last = first
        for (step in 0 until 7) {
            val nw = (cur.width * 0.82f).roundToInt().coerceAtLeast(64)
            val nh = (cur.height * 0.82f).roundToInt().coerceAtLeast(64)
            if (nw == cur.width && nh == cur.height) break
            val next = Bitmap.createScaledBitmap(cur, nw, nh, true)
            if (cur !== bitmap) cur.recycle()
            cur = next
            val cand = encodeOnce(cur, 55)
            last = cand
            if (cand.size <= budget) break
        }
        if (cur !== bitmap) cur.recycle()
        return last
    }

    fun composeCollageBitmap(
        bitmaps: List<Bitmap>,
        template: CollageTemplateId,
        canvasWidth: Int = 1440,
        gapPx: Int = 14,
        cornerRadiusPx: Int = 16,
        bgColor: Int = Color.WHITE
    ): Bitmap {
        val (slots, aspect) = PhotoViewerAlgorithms.computeCollageCells(template)
        val cw = canvasWidth.coerceIn(480, 2400)
        val ch = (cw / aspect).roundToInt().coerceIn(480, 2400)
        val pad = 20f
        val halfGap = gapPx.coerceIn(0, 48) * 0.5f
        val innerW = (cw - pad * 2f).coerceAtLeast(32f)
        val innerH = (ch - pad * 2f).coerceAtLeast(32f)
        val out = Bitmap.createBitmap(cw, ch, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(bgColor)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)

        for ((idx, slot) in slots.withIndex()) {
            val bmp = bitmaps.getOrNull(idx) ?: break
            val x0 = pad + slot.x * innerW + if (slot.x > 0.001f) halfGap else 0f
            val y0 = pad + slot.y * innerH + if (slot.y > 0.001f) halfGap else 0f
            val x1 = pad + (slot.x + slot.w) * innerW - if (slot.x + slot.w < 0.999f) halfGap else 0f
            val y1 = pad + (slot.y + slot.h) * innerH - if (slot.y + slot.h < 0.999f) halfGap else 0f
            val dst = RectF(x0, y0, x1, y1)
            val scale = max(dst.width() / max(1, bmp.width), dst.height() / max(1, bmp.height))
            val cropW = (dst.width() / scale).roundToInt().coerceIn(1, bmp.width)
            val cropH = (dst.height() / scale).roundToInt().coerceIn(1, bmp.height)
            val srcX = ((bmp.width - cropW) / 2).coerceAtLeast(0)
            val srcY = ((bmp.height - cropH) / 2).coerceAtLeast(0)
            val src = Rect(srcX, srcY, srcX + cropW, srcY + cropH)

            canvas.save()
            if (cornerRadiusPx > 0) {
                val clipPath = Path().apply {
                    addRoundRect(dst, cornerRadiusPx.toFloat(), cornerRadiusPx.toFloat(), Path.Direction.CW)
                }
                canvas.clipPath(clipPath)
            }
            canvas.drawBitmap(bmp, src, dst, paint)
            canvas.restore()
        }
        return out
    }

    fun stampWatermarkBitmap(
        source: Bitmap,
        text: String,
        tiled: Boolean = false,
        opacityPct: Int = 42
    ): Bitmap {
        val label = text.trim()
        if (label.isEmpty()) return source.copy(Bitmap.Config.ARGB_8888, false)
        val out = source.copy(Bitmap.Config.ARGB_8888, true)
        val canvas = Canvas(out)
        val alpha = ((opacityPct.coerceIn(10, 100) / 100f) * 255f).roundToInt()
        val fontSize = (min(out.width, out.height) / 26f).coerceIn(18f, 64f)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(alpha, 255, 255, 255)
            textSize = fontSize
            setShadowLayer(4f, 1.5f, 1.5f, Color.argb((alpha * 0.65f).roundToInt(), 15, 23, 42))
        }
        if (tiled) {
            val stepX = max(240f, paint.measureText(label) + 110f)
            val stepY = max(160f, fontSize * 4.2f)
            canvas.save()
            canvas.rotate(-24f, out.width * 0.5f, out.height * 0.5f)
            var y = -out.height * 0.3f
            while (y < out.height * 1.3f) {
                var x = -out.width * 0.3f
                while (x < out.width * 1.3f) {
                    canvas.drawText(label, x, y, paint)
                    x += stepX
                }
                y += stepY
            }
            canvas.restore()
        } else {
            val tw = paint.measureText(label)
            val pad = max(20f, min(out.width, out.height) * 0.035f)
            canvas.drawText(label, (out.width - tw - pad).coerceAtLeast(12f), (out.height - pad).coerceAtLeast(fontSize + 8f), paint)
        }
        return out
    }

    fun applyCutoutToBitmap(
        source: Bitmap,
        tolerance: Int,
        feather: Int,
        backdrop: CutoutBackdropPreset,
        idPreset: IdPhotoPreset? = null,
        useGuidedHairMatting: Boolean = true
    ): Bitmap {
        val work = if (max(source.width, source.height) > 1600) {
            val s = 1600f / max(source.width, source.height)
            Bitmap.createScaledBitmap(source, (source.width * s).roundToInt().coerceAtLeast(2), (source.height * s).roundToInt().coerceAtLeast(2), true)
        } else {
            source
        }
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
        val processed = if (useGuidedHairMatting) {
            PhotoViewerAlgorithms.guidedFilterSubjectCutoutRgba(
                rgba = rgba,
                width = work.width,
                height = work.height,
                tolerance = tolerance,
                guideRadius = (feather / 3).coerceIn(2, 12),
                eps = 0.0025f,
                replaceRgb = backdrop.rgb
            )
        } else {
            PhotoViewerAlgorithms.applySmartCutoutRgba(
                rgba = rgba,
                width = work.width,
                height = work.height,
                tolerance = tolerance,
                feather = feather,
                replaceRgb = backdrop.rgb
            )
        }
        val cutBmp = StudioBitmapEngine.rgbaBytesToBitmap(processed, work.width, work.height)
        if (work !== source) work.recycle()
        if (idPreset == null) return cutBmp

        // Center-crop & scale to exact standard ID photo dimensions
        val targetRatio = idPreset.widthPx.toFloat() / idPreset.heightPx.toFloat()
        val curRatio = cutBmp.width.toFloat() / max(1, cutBmp.height).toFloat()
        val cropW = if (curRatio > targetRatio) (cutBmp.height * targetRatio).roundToInt() else cutBmp.width
        val cropH = if (curRatio > targetRatio) cutBmp.height else (cutBmp.width / targetRatio).roundToInt()
        val cx = ((cutBmp.width - cropW) / 2).coerceAtLeast(0)
        val cy = ((cutBmp.height - cropH) / 2).coerceAtLeast(0)
        val cropped = Bitmap.createBitmap(cutBmp, cx, cy, cropW.coerceAtLeast(1), cropH.coerceAtLeast(1))
        val scaled = Bitmap.createScaledBitmap(cropped, idPreset.widthPx, idPreset.heightPx, true)
        if (cropped !== cutBmp) cropped.recycle()
        cutBmp.recycle()
        return scaled
    }

    fun applyMagicEraserToBitmap(source: Bitmap, normLeft: Float, normTop: Float, normRight: Float, normBottom: Float): Bitmap {
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(source)
        val rx = (min(normLeft, normRight).coerceIn(0f, 1f) * source.width).roundToInt()
        val ry = (min(normTop, normBottom).coerceIn(0f, 1f) * source.height).roundToInt()
        val rw = (kotlin.math.abs(normRight - normLeft) * source.width).roundToInt().coerceAtLeast(4)
        val rh = (kotlin.math.abs(normBottom - normTop) * source.height).roundToInt().coerceAtLeast(4)
        val healed = PhotoViewerAlgorithms.exemplarEraseRectRgba(rgba, source.width, source.height, rx, ry, rw, rh)
        return StudioBitmapEngine.rgbaBytesToBitmap(healed, source.width, source.height)
    }

    fun applyExemplarEraserBrushToBitmap(
        source: Bitmap,
        strokes: List<EraserBrushStroke>
    ): Bitmap {
        if (strokes.isEmpty()) return source.copy(Bitmap.Config.ARGB_8888, false)
        val work = if (max(source.width, source.height) > 1600) {
            val s = 1600f / max(source.width, source.height)
            Bitmap.createScaledBitmap(
                source,
                (source.width * s).roundToInt().coerceAtLeast(8),
                (source.height * s).roundToInt().coerceAtLeast(8),
                true
            )
        } else {
            source
        }
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
        val healed = PhotoViewerAlgorithms.exemplarEraseBrushStrokesRgba(rgba, work.width, work.height, strokes)
        val bmp = StudioBitmapEngine.rgbaBytesToBitmap(healed, work.width, work.height)
        if (work !== source) work.recycle()
        return bmp
    }

    /**
     * 2× / 4× Offline Edge-Preserving Super-Resolution Detail Recovery on Android Bitmap.
     * Safely bounds output edge to ≤ 4096 px on mobile devices to prevent heap exhaustion.
     */
    fun superResolveBitmap(
        source: Bitmap,
        scaleFactor: Int = 2,
        detailStrength: Float = 0.70f
    ): Bitmap {
        val safeScale = if (scaleFactor >= 4) 4 else 2
        val maxInEdge = if (safeScale == 4) 1024 else 2048
        val work = if (max(source.width, source.height) > maxInEdge) {
            val s = maxInEdge.toFloat() / max(source.width, source.height)
            Bitmap.createScaledBitmap(
                source,
                (source.width * s).roundToInt().coerceAtLeast(8),
                (source.height * s).roundToInt().coerceAtLeast(8),
                true
            )
        } else {
            source
        }
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
        val (upRgba, outW, outH) = PhotoViewerAlgorithms.superResolveEdgePreservingRgba(
            rgba = rgba,
            width = work.width,
            height = work.height,
            scaleFactor = safeScale,
            detailStrength = detailStrength
        )
        if (work !== source) work.recycle()
        return StudioBitmapEngine.rgbaBytesToBitmap(upRgba, outW, outH)
    }

    /**
     * Old-Photo Smart Colorize & Crease/Scratch Restoration on Android Bitmap.
     */
    fun restoreAndColorizeOldPhotoBitmap(
        source: Bitmap,
        removeCreasesAndScratches: Boolean = true,
        colorizeStrength: Float = 0.85f,
        contrastRestore: Float = 0.70f
    ): Bitmap {
        val work = if (max(source.width, source.height) > 1440) {
            val s = 1440f / max(source.width, source.height)
            Bitmap.createScaledBitmap(
                source,
                (source.width * s).roundToInt().coerceAtLeast(8),
                (source.height * s).roundToInt().coerceAtLeast(8),
                true
            )
        } else {
            source
        }
        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(work)
        val restored = PhotoViewerAlgorithms.restoreAndColorizeOldPhotoRgba(
            rgba = rgba,
            width = work.width,
            height = work.height,
            removeCreasesAndScratches = removeCreasesAndScratches,
            colorizeStrength = colorizeStrength,
            contrastRestore = contrastRestore
        )
        if (work !== source) work.recycle()
        return StudioBitmapEngine.rgbaBytesToBitmap(restored, work.width, work.height)
    }

    // ==================== 300 DPI Multi-Size A4 Print Layout & System PrintManager ====================

    private fun drawA4PrintPageOnCanvas(
        canvas: Canvas,
        bitmaps: List<Bitmap>,
        plan: A4PrintSheetPlan,
        pageIndex: Int,
        scaleFactor: Float = 1f
    ) {
        canvas.drawColor(Color.WHITE)
        if (bitmaps.isEmpty()) return

        val bmpPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = max(0.8f, 1.5f * scaleFactor)
            color = Color.argb(70, 148, 163, 184)
        }
        val cropPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = max(1.0f, 2.2f * scaleFactor)
            color = Color.rgb(71, 85, 105)
        }

        val pageSlots = plan.placements.filter { it.pageIndex == pageIndex }
        for (slot in pageSlots) {
            val rawBmp = bitmaps[slot.photoIndex.coerceIn(0, bitmaps.size - 1)]
            val orientedBmp = if (slot.rotate90ForFit && rawBmp.height > rawBmp.width) {
                val m = Matrix().apply { postRotate(90f) }
                Bitmap.createBitmap(rawBmp, 0, 0, rawBmp.width, rawBmp.height, m, true)
            } else if (!slot.rotate90ForFit && rawBmp.width > rawBmp.height && slot.heightPx > slot.widthPx * 1.15f) {
                rawBmp
            } else {
                rawBmp
            }

            // Center-crop source rect to match exact physical aspect ratio without distortion
            val targetAspect = slot.widthPx.toFloat() / max(1, slot.heightPx).toFloat()
            val srcAspect = orientedBmp.width.toFloat() / max(1, orientedBmp.height).toFloat()
            val srcRect = if (srcAspect > targetAspect) {
                val cw = (orientedBmp.height * targetAspect).roundToInt().coerceIn(1, orientedBmp.width)
                val cx = (orientedBmp.width - cw) / 2
                Rect(cx, 0, cx + cw, orientedBmp.height)
            } else {
                val ch = (orientedBmp.width / targetAspect).roundToInt().coerceIn(1, orientedBmp.height)
                val cy = (orientedBmp.height - ch) / 2
                Rect(0, cy, orientedBmp.width, cy + ch)
            }

            val dstRect = RectF(
                slot.leftPx * scaleFactor,
                slot.topPx * scaleFactor,
                (slot.leftPx + slot.widthPx) * scaleFactor,
                (slot.topPx + slot.heightPx) * scaleFactor
            )
            canvas.drawBitmap(orientedBmp, srcRect, dstRect, bmpPaint)
            canvas.drawRect(dstRect, borderPaint)
            if (orientedBmp !== rawBmp) orientedBmp.recycle()
        }

        val pageMarks = plan.cropMarks.filter { it.pageIndex == pageIndex }
        for (mark in pageMarks) {
            canvas.drawLine(
                mark.x1 * scaleFactor,
                mark.y1 * scaleFactor,
                mark.x2 * scaleFactor,
                mark.y2 * scaleFactor,
                cropPaint
            )
        }
    }

    /**
     * Renders a preview or full-300DPI A4 print sheet Bitmap for UI preview or image export.
     */
    fun renderA4PrintSheetPageBitmap(
        bitmaps: List<Bitmap>,
        plan: A4PrintSheetPlan,
        pageIndex: Int = 0,
        targetWidthPx: Int = 900
    ): Bitmap {
        val safeW = targetWidthPx.coerceIn(240, PhotoViewerAlgorithms.A4_300DPI_WIDTH)
        val scale = safeW.toFloat() / plan.pageWidthPx.toFloat()
        val safeH = (plan.pageHeightPx * scale).roundToInt().coerceAtLeast(340)
        val sheet = Bitmap.createBitmap(safeW, safeH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(sheet)
        drawA4PrintPageOnCanvas(canvas, bitmaps, plan, pageIndex.coerceIn(0, max(0, plan.pageCount - 1)), scale)
        return sheet
    }

    private fun buildA4Print300DpiPdfBytes(
        bitmaps: List<Bitmap>,
        plan: A4PrintSheetPlan
    ): ByteArray {
        val pdfDoc = PdfDocument()
        try {
            // Standard ISO A4 in PostScript points (595 x 842 pt @ 72 pt/in), drawn via 300-DPI coordinate matrix
            val ptW = 595
            val ptH = 842
            val scaleToPt = ptW.toFloat() / plan.pageWidthPx.toFloat()
            for (pageIdx in 0 until plan.pageCount) {
                val pageInfo = PdfDocument.PageInfo.Builder(ptW, ptH, pageIdx + 1).create()
                val page = pdfDoc.startPage(pageInfo)
                drawA4PrintPageOnCanvas(page.canvas, bitmaps, plan, pageIdx, scaleToPt)
                pdfDoc.finishPage(page)
            }
            val bos = ByteArrayOutputStream()
            pdfDoc.writeTo(bos)
            return bos.toByteArray()
        } finally {
            pdfDoc.close()
        }
    }

    /**
     * Exports a 300 DPI multi-size A4 photo print layout (`1寸 / 2寸 / 5寸 / 6寸 / 九宫格`) as a clean PDF to Downloads.
     */
    fun exportA4PrintLayoutPdf300Dpi(
        context: Context,
        bitmaps: List<Bitmap>,
        preset: PhotoPrintSizePreset,
        fillFirstPageWhenSingle: Boolean = true,
        includeCropMarks: Boolean = true
    ): Result<String> = runCatching {
        require(bitmaps.isNotEmpty()) { "没有可排版的照片" }
        val plan = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset = preset,
            photoCount = bitmaps.size,
            fillFirstPageWhenSingle = fillFirstPageWhenSingle,
            includeCropMarks = includeCropMarks
        )
        val pdfBytes = buildA4Print300DpiPdfBytes(bitmaps, plan)
        val fname = "PinShot_A4_${preset.name}_300DPI_${System.currentTimeMillis() / 1000}.pdf"
        StudioBitmapEngine.saveFileToDownloads(context, pdfBytes, fname, "application/pdf").getOrThrow()
    }

    /**
     * Launches Android system PrintManager (`PrintDocumentAdapter`) with ISO A4 300-DPI attributes
     * and corner crop marks for `1寸 / 2寸 / 5寸 / 6寸 / 九宫格` photo layouts.
     */
    fun printA4PhotoLayout300Dpi(
        context: Context,
        bitmaps: List<Bitmap>,
        preset: PhotoPrintSizePreset,
        fillFirstPageWhenSingle: Boolean = true,
        includeCropMarks: Boolean = true
    ): Result<Unit> = runCatching {
        require(bitmaps.isNotEmpty()) { "没有可打印的照片" }
        val printManager = context.getSystemService(Context.PRINT_SERVICE) as? PrintManager
            ?: error("当前设备不支持系统打印服务")
        val plan = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset = preset,
            photoCount = bitmaps.size,
            fillFirstPageWhenSingle = fillFirstPageWhenSingle,
            includeCropMarks = includeCropMarks
        )
        val jobName = "PinShot_${preset.label}_300DPI排版打印"
        val attrs = PrintAttributes.Builder()
            .setMediaSize(PrintAttributes.MediaSize.ISO_A4)
            .setResolution(PrintAttributes.Resolution("300dpi", "300 DPI", 300, 300))
            .setColorMode(PrintAttributes.COLOR_MODE_COLOR)
            .setMinMargins(PrintAttributes.Margins.NO_MARGINS)
            .build()

        val adapter = object : PrintDocumentAdapter() {
            override fun onLayout(
                oldAttributes: PrintAttributes?,
                newAttributes: PrintAttributes?,
                cancellationSignal: CancellationSignal?,
                callback: LayoutResultCallback,
                extras: Bundle?
            ) {
                if (cancellationSignal?.isCanceled == true) {
                    callback.onLayoutCancelled()
                    return
                }
                val info = PrintDocumentInfo.Builder("$jobName.pdf")
                    .setContentType(PrintDocumentInfo.CONTENT_TYPE_PHOTO)
                    .setPageCount(plan.pageCount)
                    .build()
                callback.onLayoutFinished(info, true)
            }

            override fun onWrite(
                pages: Array<out PageRange>,
                destination: ParcelFileDescriptor,
                cancellationSignal: CancellationSignal?,
                callback: WriteResultCallback
            ) {
                runCatching {
                    val bytes = buildA4Print300DpiPdfBytes(bitmaps, plan)
                    FileOutputStream(destination.fileDescriptor).use { fos ->
                        fos.write(bytes)
                        fos.flush()
                    }
                }.onSuccess {
                    callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
                }.onFailure { err ->
                    callback.onWriteFailed(err.message ?: "写入打印文档失败")
                }
            }
        }
        printManager.print(jobName, adapter, attrs)
    }

    // ==================== Album Star Ratings, Color Tags & EXIF GPS Cluster Indexing ====================

    fun loadStarRatings(prefs: SharedPreferences): Map<String, Int> {
        val raw = prefs.getString("star_ratings_json", null) ?: return emptyMap()
        return runCatching {
            val obj = JSONObject(raw)
            val map = LinkedHashMap<String, Int>()
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val v = obj.optInt(k, 0).coerceIn(0, 5)
                if (v > 0) map[k] = v
            }
            map
        }.getOrDefault(emptyMap())
    }

    fun saveStarRatings(prefs: SharedPreferences, ratings: Map<String, Int>) {
        val obj = JSONObject()
        for ((k, v) in ratings) {
            if (v in 1..5) obj.put(k, v)
        }
        prefs.edit().putString("star_ratings_json", obj.toString()).apply()
    }

    fun loadColorTags(prefs: SharedPreferences): Map<String, PhotoColorTag> {
        val raw = prefs.getString("color_tags_json", null) ?: return emptyMap()
        return runCatching {
            val obj = JSONObject(raw)
            val map = LinkedHashMap<String, PhotoColorTag>()
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val name = obj.optString(k, "NONE")
                val tag = PhotoColorTag.entries.firstOrNull { it.name == name } ?: PhotoColorTag.NONE
                if (tag != PhotoColorTag.NONE) map[k] = tag
            }
            map
        }.getOrDefault(emptyMap())
    }

    fun saveColorTags(prefs: SharedPreferences, tags: Map<String, PhotoColorTag>) {
        val obj = JSONObject()
        for ((k, v) in tags) {
            if (v != PhotoColorTag.NONE) obj.put(k, v.name)
        }
        prefs.edit().putString("color_tags_json", obj.toString()).apply()
    }

    /**
     * Scans EXIF GPS coordinates across album items and groups them into Haversine location clusters.
     */
    @Suppress("DEPRECATION")
    fun indexAlbumGpsClusters(
        context: Context,
        items: List<PhotoViewerAlbumItem>,
        maxProbeCount: Int = 180
    ): List<GpsLocationCluster> {
        val coords = LinkedHashMap<String, Pair<Double, Double>>()
        val latLong = FloatArray(2)
        for (item in items.take(maxProbeCount)) {
            if (item.isPdf) continue
            runCatching {
                context.contentResolver.openInputStream(Uri.parse(item.uriString))?.use { ins ->
                    val exif = ExifInterface(ins)
                    if (exif.getLatLong(latLong)) {
                        val lat = latLong[0].toDouble()
                        val lon = latLong[1].toDouble()
                        if ((lat != 0.0 || lon != 0.0) && !lat.isNaN() && !lon.isNaN()) {
                            coords[item.uriString] = lat to lon
                        }
                    }
                }
            }
        }
        return PhotoViewerAlgorithms.clusterPhotosByGps(coords)
    }

    fun scanAlbumDuplicates(
        context: Context,
        items: List<PhotoViewerAlbumItem>,
        maxHamming: Int = 6
    ): List<DuplicateCluster> {
        val probes = mutableListOf<DuplicateProbe>()
        val md = MessageDigest.getInstance("SHA-256")
        for (item in items.take(90)) {
            if (item.isPdf) continue
            val uri = Uri.parse(item.uriString)
            val sha = runCatching {
                context.contentResolver.openInputStream(uri)?.use { ins ->
                    md.reset()
                    val buf = ByteArray(16384)
                    var total = 0
                    while (total < 12 * 1024 * 1024) {
                        val n = ins.read(buf)
                        if (n <= 0) break
                        md.update(buf, 0, n)
                        total += n
                    }
                    md.digest().joinToString("") { "%02x".format(it) }
                } ?: ""
            }.getOrDefault("")
            val bmp = StudioBitmapEngine.loadBitmapFromUri(context, uri, 200) ?: continue
            val rgba = StudioBitmapEngine.bitmapToRgbaBytes(bmp)
            val dhash = PhotoViewerAlgorithms.computeRgbaDhash(rgba, bmp.width, bmp.height)
            val w = if (item.width > 0) item.width else bmp.width
            val h = if (item.height > 0) item.height else bmp.height
            bmp.recycle()
            probes.add(
                DuplicateProbe(
                    id = item.id,
                    uriString = item.uriString,
                    displayName = item.displayName,
                    width = w,
                    height = h,
                    sizeBytes = item.sizeBytes,
                    sha256 = sha,
                    dhash = dhash
                )
            )
        }
        return PhotoViewerAlgorithms.groupDuplicatesByHash(probes, maxHamming)
    }

    fun runBatchProcess(
        context: Context,
        uris: List<Uri>,
        names: List<String>,
        mode: AndroidBatchMode,
        format: ExportImageFormat = ExportImageFormat.JPEG,
        quality: Int = 90,
        targetMaxKb: Int = 0,
        resizeMaxEdge: Int = 0,
        renameEnabled: Boolean = false,
        renamePrefix: String = "PinShot",
        watermarkText: String = "",
        watermarkTiled: Boolean = false,
        collageTemplate: CollageTemplateId = CollageTemplateId.GRID_2X2,
        gifFps: Int = 3
    ): AndroidBatchResult {
        if (uris.isEmpty()) return AndroidBatchResult(0, 0, "请先选择至少 1 张图片")
        val stamp = System.currentTimeMillis() / 1000L
        return when (mode) {
            AndroidBatchMode.CONVERT_COMPRESS -> {
                var ok = 0; var fail = 0
                val previews = PhotoViewerAlgorithms.previewBatchRename(
                    names,
                    renameEnabled,
                    renamePrefix,
                    1,
                    3,
                    format.ext
                )
                for ((idx, uri) in uris.take(60).withIndex()) {
                    val bmp = StudioBitmapEngine.loadBitmapFromUri(context, uri, if (resizeMaxEdge > 0) resizeMaxEdge else 2400)
                    if (bmp == null) {
                        fail++
                        continue
                    }
                    val stamped = if (watermarkText.isNotBlank()) {
                        stampWatermarkBitmap(bmp, watermarkText, watermarkTiled).also { bmp.recycle() }
                    } else {
                        bmp
                    }
                    val bytes = encodeBitmapToTargetKb(stamped, format, targetMaxKb, quality)
                    stamped.recycle()
                    val fname = previews.getOrNull(idx)?.after ?: "PinShot_${stamp}_${idx + 1}.${format.ext}"
                    if (StudioBitmapEngine.saveImageToGallery(context, bytes, fname, format.mime).isSuccess) ok++ else fail++
                }
                AndroidBatchResult(ok, fail, "批量处理完成：成功 $ok 张，失败 $fail 张，已保存到相册 Pictures/PinShot")
            }
            AndroidBatchMode.COLLAGE_GRID -> {
                val bmps = uris.take(9).mapNotNull { StudioBitmapEngine.loadBitmapFromUri(context, it, 1200) }
                if (bmps.isEmpty()) return AndroidBatchResult(0, uris.size, "未能加载拼图图片")
                var collage = composeCollageBitmap(bmps, collageTemplate)
                bmps.forEach { it.recycle() }
                if (watermarkText.isNotBlank()) {
                    val w = stampWatermarkBitmap(collage, watermarkText, watermarkTiled)
                    collage.recycle()
                    collage = w
                }
                val bytes = encodeBitmapToTargetKb(collage, format, targetMaxKb, quality)
                collage.recycle()
                val fname = "${renamePrefix.ifBlank { "PinShot_Collage" }}_$stamp.${format.ext}"
                val saved = StudioBitmapEngine.saveImageToGallery(context, bytes, fname, format.mime)
                if (saved.isSuccess) AndroidBatchResult(bmps.size, 0, "创意宫格拼图已保存到相册：$fname")
                else AndroidBatchResult(0, bmps.size, "保存拼图失败")
            }
            AndroidBatchMode.STITCH_VERTICAL, AndroidBatchMode.STITCH_HORIZONTAL -> {
                val bmps = uris.take(24).mapNotNull { StudioBitmapEngine.loadBitmapFromUri(context, it, 1200) }
                val dir = if (mode == AndroidBatchMode.STITCH_HORIZONTAL) "horizontal" else "vertical"
                val stitched = StudioBitmapEngine.stitchBitmaps(bmps, direction = dir, gapPx = 12)
                bmps.forEach { it.recycle() }
                if (stitched == null) return AndroidBatchResult(0, uris.size, "长图拼接失败")
                val bytes = encodeBitmapToTargetKb(stitched, format, targetMaxKb, quality)
                stitched.recycle()
                val fname = "PinShot_Stitch_$stamp.${format.ext}"
                val saved = StudioBitmapEngine.saveImageToGallery(context, bytes, fname, format.mime)
                if (saved.isSuccess) AndroidBatchResult(bmps.size, 0, "长图拼接已保存到相册：$fname")
                else AndroidBatchResult(0, bmps.size, "保存拼接结果失败")
            }
            AndroidBatchMode.MERGE_PDF -> {
                val pages = mutableListOf<PdfPageInput>()
                for (uri in uris.take(40)) {
                    val bmp = StudioBitmapEngine.loadBitmapFromUri(context, uri, 1800) ?: continue
                    val jpg = encodeBitmapToTargetKb(bmp, ExportImageFormat.JPEG, 0, quality)
                    pages.add(PdfPageInput(bmp.width, bmp.height, jpg))
                    bmp.recycle()
                }
                if (pages.isEmpty()) return AndroidBatchResult(0, uris.size, "没有可合并为 PDF 的有效图片")
                val pdfBytes = Pdf14Exporter.buildPdfFromJpegs(pages, PdfPageSizeMode.FIT_IMAGE).getOrElse {
                    return AndroidBatchResult(0, uris.size, "合成 PDF 失败：${it.message}")
                }
                val fname = "${renamePrefix.ifBlank { "PinShot_Album" }}_$stamp.pdf"
                val saved = StudioBitmapEngine.saveFileToDownloads(context, pdfBytes, fname, "application/pdf")
                if (saved.isSuccess) AndroidBatchResult(pages.size, 0, "多页 PDF 已保存到下载目录：${saved.getOrNull()}")
                else AndroidBatchResult(0, pages.size, "写入 PDF 失败")
            }
            AndroidBatchMode.MAKE_GIF -> {
                val bmps = uris.take(36).mapNotNull { StudioBitmapEngine.loadBitmapFromUri(context, it, 480) }
                if (bmps.size < 2) {
                    bmps.forEach { it.recycle() }
                    return AndroidBatchResult(0, uris.size, "多图合成 GIF 至少需要 2 张图片")
                }
                val tw = bmps[0].width.coerceIn(64, 480)
                val th = bmps[0].height.coerceIn(64, 480)
                val rgbaFrames = bmps.map { b ->
                    val norm = if (b.width == tw && b.height == th) b else Bitmap.createScaledBitmap(b, tw, th, true)
                    val rgba = StudioBitmapEngine.bitmapToRgbaBytes(norm)
                    if (norm !== b) norm.recycle()
                    b.recycle()
                    rgba
                }
                val delayMs = (1000 / gifFps.coerceIn(1, 15)).coerceAtLeast(50)
                val gifBytes = runCatching {
                    PhotoViewerAlgorithms.encodeAnimatedGif89a(rgbaFrames, tw, th, delayMs = delayMs, loopCount = 0)
                }.getOrElse {
                    return AndroidBatchResult(0, uris.size, "GIF 编码失败：${it.message}")
                }
                val fname = "${renamePrefix.ifBlank { "PinShot_Anim" }}_$stamp.gif"
                val saved = StudioBitmapEngine.saveImageToGallery(context, gifBytes, fname, "image/gif")
                if (saved.isSuccess) AndroidBatchResult(rgbaFrames.size, 0, "循环 GIF 动图已保存到相册：$fname")
                else AndroidBatchResult(0, rgbaFrames.size, "保存 GIF 失败")
            }
        }
    }
}
