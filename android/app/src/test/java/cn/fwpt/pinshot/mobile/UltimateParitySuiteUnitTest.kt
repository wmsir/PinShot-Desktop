package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.AnswerSpacePreset
import cn.fwpt.pinshot.mobile.core.BayerCfaPattern
import cn.fwpt.pinshot.mobile.core.CadEntityKind
import cn.fwpt.pinshot.mobile.core.CadPoint2D
import cn.fwpt.pinshot.mobile.core.CadVectorEntity
import cn.fwpt.pinshot.mobile.core.DocScannerUltimateEngine
import cn.fwpt.pinshot.mobile.core.ExamSubjectTag
import cn.fwpt.pinshot.mobile.core.GifLoopPlaybackMode
import cn.fwpt.pinshot.mobile.core.GifSynthesisConfig
import cn.fwpt.pinshot.mobile.core.MagazineCollageTemplate
import cn.fwpt.pinshot.mobile.core.MistakeBankItem
import cn.fwpt.pinshot.mobile.core.MistakeMasteryStatus
import cn.fwpt.pinshot.mobile.core.OcrLineBox
import cn.fwpt.pinshot.mobile.core.OfficialSealConfig
import cn.fwpt.pinshot.mobile.core.OfficialSealShape
import cn.fwpt.pinshot.mobile.core.OneIdCloudVaultClient
import cn.fwpt.pinshot.mobile.core.OneIdVaultSession
import cn.fwpt.pinshot.mobile.core.PageTurnPhase
import cn.fwpt.pinshot.mobile.core.PdfFormFieldKind
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import cn.fwpt.pinshot.mobile.core.PhotoViewerUltimateEngine
import cn.fwpt.pinshot.mobile.core.RgbaImageBuffer
import cn.fwpt.pinshot.mobile.core.SocialGridPreset
import cn.fwpt.pinshot.mobile.core.SyncCompareTransform
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.xml.sax.InputSource
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.StringReader
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.abs
import kotlin.math.roundToInt

class UltimateParitySuiteUnitTest {

    private fun fillSolidRgba(width: Int, height: Int, r: Int, g: Int, b: Int, a: Int = 255): RgbaImageBuffer {
        val buf = ByteArray(width * height * 4)
        var p = 0
        while (p < buf.size) {
            buf[p++] = r.toByte()
            buf[p++] = g.toByte()
            buf[p++] = b.toByte()
            buf[p++] = a.toByte()
        }
        return RgbaImageBuffer(buf, width, height)
    }

    private fun readZipTextEntry(zipBytes: ByteArray, targetEntry: String): String? {
        ZipInputStream(ByteArrayInputStream(zipBytes), StandardCharsets.UTF_8).use { zis ->
            while (true) {
                val e = zis.nextEntry ?: break
                if (e.name == targetEntry) {
                    return zis.readBytes().toString(StandardCharsets.UTF_8)
                }
            }
        }
        return null
    }

    private fun assertWellFormedXml(xml: String) {
        val factory = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
        }
        val doc = factory.newDocumentBuilder().parse(InputSource(StringReader(xml)))
        assertNotNull(doc.documentElement)
    }

    // ========================================================================
    // 1. Streaming .zip / .cbz Archive Direct Comic & Photo Reader
    // ========================================================================

    @Test
    fun zipAndCbzArchiveStreamingListsNaturalSortedPagesFiltersFoldersAndReadsWithoutTempFiles() {
        val cbzBos = ByteArrayOutputStream()
        ZipOutputStream(cbzBos, StandardCharsets.UTF_8).use { zos ->
            fun put(path: String, payload: ByteArray) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(payload)
                zos.closeEntry()
            }
            put("__MACOSX/._page1.png", byteArrayOf(0, 0))
            put("Chapter1/.DS_Store", byteArrayOf(0))
            put("notes/readme.txt", "ignore non-image".toByteArray(StandardCharsets.UTF_8))
            put("Chapter2/page1.png", byteArrayOf(1, 2, 3))
            put("Chapter1/page10.png", byteArrayOf(10, 11, 12))
            put("Chapter1/page2.png", byteArrayOf(20, 21, 22, 23))
            put("cover.jpg", byteArrayOf(99, 98, 97))
        }
        val cbzBytes = cbzBos.toByteArray()

        val inspected = PhotoViewerUltimateEngine.inspectZipArchiveBytes(cbzBytes, "manga_vol01.cbz")
        assertEquals("manga_vol01.cbz", inspected.archiveName)
        assertEquals(
            listOf("cover.jpg", "Chapter1/page2.png", "Chapter1/page10.png", "Chapter2/page1.png"),
            inspected.entries.map { it.entryPath }
        )
        assertEquals(listOf("全部", "根目录", "Chapter1", "Chapter2"), inspected.folders)

        val ch1Only = PhotoViewerUltimateEngine.filterArchiveEntriesByFolder(inspected.entries, "Chapter1", "")
        assertEquals(listOf("page2.png", "page10.png"), ch1Only.map { it.fileName })

        val searched = PhotoViewerUltimateEngine.filterArchiveEntriesByFolder(inspected.entries, "全部", "page10")
        assertEquals(1, searched.size)
        assertEquals("Chapter1/page10.png", searched[0].entryPath)

        // Backslash & relative traversal normalization + zero-extraction byte streaming
        assertEquals(
            "Chapter2/page1.png",
            PhotoViewerUltimateEngine.normalizeArchiveEntryPath("Chapter1\\..\\Chapter2/./page1.png")
        )
        val streamedPage2 = PhotoViewerUltimateEngine.readZipArchiveEntryBytes(cbzBytes, "Chapter1\\page2.png")
        assertNotNull(streamedPage2)
        assertArrayEquals(byteArrayOf(20, 21, 22, 23), streamedPage2)
    }

    // ========================================================================
    // 2. GIF89a Synthesizer, 9-Grid Social Slicer, 6 Magazine Collages & Sync Compare
    // ========================================================================

    @Test
    fun gif89aSynthesizerSocialNineGridSlicerAndSixMagazineTemplatesWork() {
        val frames = listOf(
            fillSolidRgba(80, 60, 240, 20, 20),
            fillSolidRgba(80, 60, 20, 220, 40),
            fillSolidRgba(80, 60, 30, 60, 245)
        )

        val pingPongGif = PhotoViewerUltimateEngine.synthesizeAnimatedGif89a(
            frames = frames,
            config = GifSynthesisConfig(
                fps = 10,
                maxDimension = 40,
                playbackMode = GifLoopPlaybackMode.PING_PONG
            )
        )
        assertEquals("GIF89a", String(pingPongGif, 0, 6, StandardCharsets.US_ASCII))
        assertEquals(0x3B, pingPongGif.last().toInt() and 0xFF)

        val parsedFrames = PhotoViewerAlgorithms.inspectGifFrames(pingPongGif)
        // 3 frames in PING_PONG -> [0, 1, 2, 1] = 4 frames, downscaled to 40x30 at 100ms delay
        assertEquals(4, parsedFrames.size)
        assertEquals(40, parsedFrames[0].width)
        assertEquals(30, parsedFrames[0].height)
        assertEquals(100, parsedFrames[0].delayMs)

        // 3x3 Social 9-Grid Slicer exact tile color & coordinate check
        val gridW = 90
        val gridH = 90
        val gridRgba = ByteArray(gridW * gridH * 4)
        for (y in 0 until gridH) {
            val rowBand = y / 30
            for (x in 0 until gridW) {
                val colBand = x / 30
                val tileId = rowBand * 3 + colBand
                val o = (y * gridW + x) * 4
                gridRgba[o] = (20 + tileId * 25).toByte()
                gridRgba[o + 1] = (40 + rowBand * 60).toByte()
                gridRgba[o + 2] = (50 + colBand * 70).toByte()
                gridRgba[o + 3] = 255.toByte()
            }
        }

        val nineTiles = PhotoViewerUltimateEngine.sliceRgbaIntoSocialGrid(
            rgba = gridRgba,
            width = gridW,
            height = gridH,
            preset = SocialGridPreset.GRID_3X3,
            squareTiles = true
        )
        assertEquals(9, nineTiles.size)
        nineTiles.forEachIndexed { idx, tile ->
            assertEquals(idx, tile.index)
            assertEquals(30, tile.width)
            assertEquals(30, tile.height)
            val probe = (15 * 30 + 15) * 4
            assertEquals(20 + idx * 25, tile.rgba[probe].toInt() and 0xFF)
        }

        // All 6 Magazine Collage Templates render crisp multi-slot layouts
        assertEquals(6, MagazineCollageTemplate.entries.size)
        for (tpl in MagazineCollageTemplate.entries) {
            val slots = PhotoViewerUltimateEngine.getMagazineTemplateSlots(tpl)
            assertEquals(tpl.slotCount, slots.size)
            val collage = PhotoViewerUltimateEngine.composeMagazineCollageRgba(frames, tpl, canvasWidth = 300)
            val expectedH = (300 * (tpl.aspectH / tpl.aspectW)).roundToInt()
            assertEquals(300, collage.width)
            assertEquals(expectedH, collage.height)
            assertEquals(300 * expectedH * 4, collage.rgba.size)
        }

        // 2/3/4-Up synchronized compare gesture clamping & snap-reset
        val zoomed = PhotoViewerUltimateEngine.applyCompareGesture(
            current = SyncCompareTransform(),
            zoomFactor = 3.0f,
            panDxPx = 50f,
            panDyPx = -25f,
            paneWidthPx = 200f,
            paneHeightPx = 200f
        )
        assertEquals(3.0f, zoomed.scale, 0.001f)
        assertEquals(0.25f, zoomed.panXNorm, 0.001f)
        assertEquals(-0.125f, zoomed.panYNorm, 0.001f)
        val reset = PhotoViewerUltimateEngine.applyCompareGesture(zoomed, 0.2f, 10f, 10f, 200f, 200f)
        assertEquals(1.0f, reset.scale, 0.001f)
        assertEquals(0.0f, reset.panXNorm, 0.001f)
    }

    // ========================================================================
    // 3. PSD Per-Layer Visibility Re-Compositing & Single-Layer PNG Export
    // ========================================================================

    @Test
    fun psdLayerParserSupportsPerLayerVisibilityToggleAndSingleLayerPngExport() {
        val psdBos = ByteArrayOutputStream()

        fun writeBe16(out: ByteArrayOutputStream, v: Int) {
            out.write((v ushr 8) and 0xFF)
            out.write(v and 0xFF)
        }

        fun writeBe32(out: ByteArrayOutputStream, v: Int) {
            out.write((v ushr 24) and 0xFF)
            out.write((v ushr 16) and 0xFF)
            out.write((v ushr 8) and 0xFF)
            out.write(v and 0xFF)
        }

        // 26-byte 8BPS v1 header: 8x8 RGBA 8-bit RGB mode
        psdBos.write("8BPS".toByteArray(StandardCharsets.US_ASCII))
        writeBe16(psdBos, 1)
        repeat(6) { psdBos.write(0) }
        writeBe16(psdBos, 4) // channels
        writeBe32(psdBos, 8) // height
        writeBe32(psdBos, 8) // width
        writeBe16(psdBos, 8) // bitDepth
        writeBe16(psdBos, 3) // RGB colorMode
        writeBe32(psdBos, 0) // Color Mode Data len
        writeBe32(psdBos, 0) // Image Resources len

        val layerInfo = ByteArrayOutputStream()
        writeBe16(layerInfo, 2) // 2 layers

        // Layer 0 header: "Backdrop" (0,0)-(8,8), Raw channels (2 + 64 = 66 bytes each)
        writeBe32(layerInfo, 0); writeBe32(layerInfo, 0); writeBe32(layerInfo, 8); writeBe32(layerInfo, 8)
        writeBe16(layerInfo, 4)
        for (chId in intArrayOf(-1, 0, 1, 2)) {
            writeBe16(layerInfo, chId)
            writeBe32(layerInfo, 66)
        }
        layerInfo.write("8BIMnorm".toByteArray(StandardCharsets.US_ASCII))
        layerInfo.write(255) // opacity
        layerInfo.write(0)   // clipping
        layerInfo.write(0)   // flags (visible)
        layerInfo.write(0)   // filler
        writeBe32(layerInfo, 20) // extraLen: 4 (mask) + 4 (blend) + 12 (padded Pascal "Backdrop")
        writeBe32(layerInfo, 0)
        writeBe32(layerInfo, 0)
        layerInfo.write(8)
        layerInfo.write("Backdrop".toByteArray(StandardCharsets.US_ASCII))
        repeat(3) { layerInfo.write(0) }

        // Layer 1 header: "Badge" (2,2)-(6,6) -> 4x4, PackBits RLE channels (2 + 4*2 + 4*2 = 18 bytes each)
        writeBe32(layerInfo, 2); writeBe32(layerInfo, 2); writeBe32(layerInfo, 6); writeBe32(layerInfo, 6)
        writeBe16(layerInfo, 4)
        for (chId in intArrayOf(-1, 0, 1, 2)) {
            writeBe16(layerInfo, chId)
            writeBe32(layerInfo, 18)
        }
        layerInfo.write("8BIMnorm".toByteArray(StandardCharsets.US_ASCII))
        layerInfo.write(255)
        layerInfo.write(0)
        layerInfo.write(0)
        layerInfo.write(0)
        writeBe32(layerInfo, 16) // extraLen: 4 + 4 + 8 (padded Pascal "Badge")
        writeBe32(layerInfo, 0)
        writeBe32(layerInfo, 0)
        layerInfo.write(5)
        layerInfo.write("Badge".toByteArray(StandardCharsets.US_ASCII))
        repeat(2) { layerInfo.write(0) }

        // Layer 0 channel pixels (Raw: Blue 20, 60, 220, alpha 255)
        for (v in intArrayOf(255, 20, 60, 220)) {
            writeBe16(layerInfo, 0) // Raw compression
            repeat(64) { layerInfo.write(v) }
        }

        // Layer 1 channel pixels (PackBits RLE: Red 230, 30, 40, alpha 255)
        for (v in intArrayOf(255, 230, 30, 40)) {
            writeBe16(layerInfo, 1) // RLE compression
            repeat(4) { writeBe16(layerInfo, 2) } // each row is 2 RLE bytes
            repeat(4) {
                layerInfo.write((-3) and 0xFF) // n = -3 -> 1 - (-3) = 4 repeated samples
                layerInfo.write(v)
            }
        }

        val layerInfoBytes = layerInfo.toByteArray()
        writeBe32(psdBos, 4 + layerInfoBytes.size) // layerMaskLen
        writeBe32(psdBos, layerInfoBytes.size)     // layerInfoLen
        psdBos.write(layerInfoBytes)

        val doc = PhotoViewerUltimateEngine.parsePsdDocument(psdBos.toByteArray())
        assertNotNull(doc)
        doc!!
        assertEquals(8, doc.canvasWidth)
        assertEquals(8, doc.canvasHeight)
        assertEquals(2, doc.layers.size)
        assertEquals("Backdrop", doc.layers[0].name)
        assertEquals("Badge", doc.layers[1].name)

        // Both layers visible -> center (4,4) shows top Red Badge (230, 30, 40), corner (0,0) shows Blue Backdrop (20, 60, 220)
        val bothVisible = PhotoViewerUltimateEngine.compositePsdLayersRgba(doc, setOf(0, 1))
        val centerOff = (4 * 8 + 4) * 4
        assertEquals(230, bothVisible.rgba[centerOff].toInt() and 0xFF)
        assertEquals(30, bothVisible.rgba[centerOff + 1].toInt() and 0xFF)
        assertEquals(40, bothVisible.rgba[centerOff + 2].toInt() and 0xFF)
        assertEquals(20, bothVisible.rgba[0].toInt() and 0xFF)
        assertEquals(220, bothVisible.rgba[2].toInt() and 0xFF)

        // Toggle off top "Badge" layer -> center (4,4) reveals underlying Blue Backdrop (20, 60, 220)
        val backdropOnly = PhotoViewerUltimateEngine.compositePsdLayersRgba(doc, setOf(0))
        assertEquals(20, backdropOnly.rgba[centerOff].toInt() and 0xFF)
        assertEquals(60, backdropOnly.rgba[centerOff + 1].toInt() and 0xFF)
        assertEquals(220, backdropOnly.rgba[centerOff + 2].toInt() and 0xFF)

        // Single-layer PNG export
        val badgeLayer = PhotoViewerUltimateEngine.extractSinglePsdLayerRgba(doc, layerIndex = 1, cropToLayerBounds = true)
        assertNotNull(badgeLayer)
        badgeLayer!!
        assertEquals(4, badgeLayer.width)
        assertEquals(4, badgeLayer.height)
        val pngBytes = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(badgeLayer.rgba, badgeLayer.width, badgeLayer.height)
        assertEquals(0x89, pngBytes[0].toInt() and 0xFF)
        assertEquals("PNG", String(pngBytes, 1, 3, StandardCharsets.US_ASCII))
        assertTrue(String(pngBytes, StandardCharsets.ISO_8859_1).contains("IHDR"))
        assertTrue(String(pngBytes, StandardCharsets.ISO_8859_1).contains("IDAT"))
        assertTrue(String(pngBytes, StandardCharsets.ISO_8859_1).contains("IEND"))
    }

    // ========================================================================
    // 4. Binary AC1015 .dwg Bit-Stream Entity Scanner & 16-bit Bayer CFA DNG
    // ========================================================================

    @Test
    fun binaryAc1015DwgBitStreamEntityScannerAndBayer16BitDemosaicWork() {
        val sampleEntities = listOf(
            CadVectorEntity(1, CadEntityKind.LINE, "0", intArrayOf(226, 238, 255), x1 = 0.0, y1 = 0.0, x2 = 120.0, y2 = 0.0),
            CadVectorEntity(2, CadEntityKind.CIRCLE, "0", intArrayOf(226, 238, 255), cx = 60.0, cy = 40.0, radius = 20.0),
            CadVectorEntity(3, CadEntityKind.ARC, "0", intArrayOf(226, 238, 255), cx = 60.0, cy = 40.0, radius = 15.0, startDeg = 0.0, endDeg = 180.0),
            CadVectorEntity(
                4,
                CadEntityKind.LWPOLYLINE,
                "0",
                intArrayOf(226, 238, 255),
                points = listOf(
                    CadPoint2D(0.0, 0.0),
                    CadPoint2D(120.0, 0.0),
                    CadPoint2D(120.0, 80.0),
                    CadPoint2D(0.0, 80.0)
                ),
                closed = true
            )
        )

        val dwgBytes = PhotoViewerUltimateEngine.buildBinaryAc1015DwgSample(sampleEntities)
        assertEquals("AC1015", String(dwgBytes, 0, 6, StandardCharsets.US_ASCII))

        val parsedScene = PhotoViewerUltimateEngine.parseCadVectorScene(dwgBytes)
        assertNotNull(parsedScene)
        parsedScene!!
        assertEquals("AC1015", parsedScene.formatVersion)
        assertEquals(4, parsedScene.entities.size)
        assertEquals(
            listOf(CadEntityKind.LINE, CadEntityKind.CIRCLE, CadEntityKind.ARC, CadEntityKind.LWPOLYLINE),
            parsedScene.entities.map { it.kind }
        )
        assertEquals(0.0, parsedScene.minX, 0.001)
        assertEquals(120.0, parsedScene.maxX, 0.001)
        assertEquals(0.0, parsedScene.minY, 0.001)
        assertEquals(80.0, parsedScene.maxY, 0.001)

        val rendered = PhotoViewerUltimateEngine.renderCadSceneRgba(parsedScene, maxDim = 240)
        assertEquals(240, rendered.width)
        assertEquals(160, rendered.height)

        // Two-point CAD ruler snaps to bottom-left (0,0) and bottom-right (120,0) endpoints
        val measured = PhotoViewerUltimateEngine.measureCadTwoPoints(
            scene = parsedScene,
            normX1 = 0.01f,
            normY1 = 0.99f,
            normX2 = 0.99f,
            normY2 = 0.99f,
            snapToEndpoints = true
        )
        assertEquals(120.0, measured.distanceWorld, 0.01)
        assertEquals(0.0, measured.angleDeg, 0.01)

        // 16-bit Bayer CFA RGGB demosaicing + uncompressed DNG IFD reader
        val cfaW = 6
        val cfaH = 6
        val cfa16 = ShortArray(cfaW * cfaH)
        for (y in 0 until cfaH) {
            for (x in 0 until cfaW) {
                val u16 = when {
                    (y and 1) == 0 && (x and 1) == 0 -> 52000 // Red site
                    (y and 1) == 1 && (x and 1) == 1 -> 10000 // Blue site
                    else -> 26000                             // Green site
                }
                cfa16[y * cfaW + x] = u16.toShort()
            }
        }
        val demosaiced = PhotoViewerUltimateEngine.demosaicBayer16BitToRgba(
            cfa16 = cfa16,
            width = cfaW,
            height = cfaH,
            pattern = BayerCfaPattern.RGGB,
            blackLevel = 0,
            whiteLevel = 65535,
            applySrgbGamma = false
        )
        val probe = (3 * cfaW + 3) * 4
        val dr = demosaiced[probe].toInt() and 0xFF
        val dg = demosaiced[probe + 1].toInt() and 0xFF
        val db = demosaiced[probe + 2].toInt() and 0xFF
        assertTrue("Expected demosaiced R > G > B, got ($dr,$dg,$db)", dr > 190 && dg in 92..112 && db < 50)

        // Build minimal uncompressed 16-bit CFA DNG/TIFF (Photometric = 32803)
        val dngBuf = ByteBuffer.allocate(182).order(ByteOrder.LITTLE_ENDIAN)
        dngBuf.put('I'.code.toByte()); dngBuf.put('I'.code.toByte())
        dngBuf.putShort(42)
        dngBuf.putInt(8) // root IFD offset = 8
        dngBuf.putShort(8) // 8 IFD tags
        fun putTag(tag: Int, type: Int, count: Int, valOrOff: Int) {
            dngBuf.putShort(tag.toShort())
            dngBuf.putShort(type.toShort())
            dngBuf.putInt(count)
            if (type == 3 && count == 1) {
                dngBuf.putShort(valOrOff.toShort())
                dngBuf.putShort(0)
            } else {
                dngBuf.putInt(valOrOff)
            }
        }
        putTag(0x0100, 4, 1, cfaW)
        putTag(0x0101, 4, 1, cfaH)
        putTag(0x0102, 3, 1, 16)
        putTag(0x0103, 3, 1, 1)
        putTag(0x0106, 3, 1, 32803)
        putTag(0x0111, 4, 1, 110)
        putTag(0x0117, 4, 1, cfaW * cfaH * 2)
        dngBuf.putShort(0x828E.toShort())
        dngBuf.putShort(1)
        dngBuf.putInt(4)
        dngBuf.put(byteArrayOf(0, 1, 1, 2)) // RGGB
        dngBuf.putInt(0) // nextIfd = 0 (cursor is now at offset 110)
        for (s in cfa16) dngBuf.putShort(s)

        val decodedDng = PhotoViewerUltimateEngine.tryDecodeUncompressedDngRgba(dngBuf.array())
        assertNotNull(decodedDng)
        assertEquals(cfaW, decodedDng!!.width)
        assertEquals(cfaH, decodedDng.height)
    }

    // ========================================================================
    // 5. Exam Question Auto-Segmentation, Mistake Bank & A4 Practice PDF
    // ========================================================================

    @Test
    fun examQuestionAutoSegmentationHandwritingErasureAndA4PracticePdfComposerWork() {
        val examLines = listOf(
            OcrLineBox("1. 已知函数 f(x) = x^2 - 4x + 3，求其在区间上的最小值。", 60f, 100f, 880f, 132f),
            OcrLineBox("A. -1    B. 0    C. 1    D. 3", 80f, 145f, 640f, 174f),
            OcrLineBox("2. 某滑轮组与电动机电路中电压为 12V，电流为 2A，求动能增量。", 60f, 320f, 900f, 352f),
            OcrLineBox("3. 稀 H2SO4 与 NaOH 溶液发生酸碱中和反应后的离子浓度关系是？", 60f, 520f, 910f, 552f)
        )

        val segmented = DocScannerUltimateEngine.segmentExamQuestions(examLines, 1000f, 1400f)
        assertEquals(3, segmented.size)
        // Multiple-choice row "A. -1 ..." must stay attached to Question 1
        assertTrue(segmented[0].promptText.contains("A. -1"))
        assertEquals(ExamSubjectTag.MATH, segmented[0].subjectGuess)
        assertEquals(ExamSubjectTag.PHYSICS, segmented[1].subjectGuess)
        assertEquals(ExamSubjectTag.CHEMISTRY, segmented[2].subjectGuess)

        // Crop & handwriting erasure removes bright red ink while preserving black printed characters
        val pw = 100
        val ph = 140
        val pageRgba = ByteArray(pw * ph * 4) { 246.toByte() }
        for (i in 0 until pw * ph) pageRgba[i * 4 + 3] = 255.toByte()
        // Black printed stroke at (30, 14) inside Question 1 crop
        for (x in 25..35) {
            val o = (14 * pw + x) * 4
            pageRgba[o] = 22; pageRgba[o + 1] = 24; pageRgba[o + 2] = 28
        }
        // Red teacher pen check mark at (60, 14) inside Question 1 crop
        for (x in 55..65) {
            val o = (14 * pw + x) * 4
            pageRgba[o] = 236.toByte(); pageRgba[o + 1] = 24; pageRgba[o + 2] = 28
        }

        val cleanCrop = DocScannerUltimateEngine.cropAndEraseQuestionHandwritingRgba(pageRgba, pw, ph, segmented[0])
        assertTrue(cleanCrop.width >= 80 && cleanCrop.height >= 10)
        var minLuma = 255
        var remainingRedPixels = 0
        for (i in 0 until cleanCrop.width * cleanCrop.height) {
            val r = cleanCrop.rgba[i * 4].toInt() and 0xFF
            val g = cleanCrop.rgba[i * 4 + 1].toInt() and 0xFF
            val b = cleanCrop.rgba[i * 4 + 2].toInt() and 0xFF
            minLuma = minOf(minLuma, (r + g + b) / 3)
            if (r - maxOf(g, b) > 80) remainingRedPixels++
        }
        assertTrue("Printed dark ink must survive erasure (minLuma=$minLuma)", minLuma < 85)
        assertEquals("Red handwriting ink must be erased cleanly", 0, remainingRedPixels)

        // Mistake bank JSON round-trip & multi-page A4 Practice Exam PDF 1.4 generation
        val mistakes = (1..6).map { idx ->
            MistakeBankItem(
                id = "mk_$idx",
                title = "专项错题第 $idx 题",
                questionText = "Solve equation x^2 - ${idx}x = 0 and verify domain constraints.",
                subject = ExamSubjectTag.MATH,
                mastery = MistakeMasteryStatus.UNMASTERED,
                answerNote = "Factorize x(x - $idx) = 0 -> roots 0 and $idx."
            )
        }
        val jsonStr = DocScannerUltimateEngine.serializeMistakeBankJson(mistakes)
        val reloaded = DocScannerUltimateEngine.deserializeMistakeBankJson(jsonStr)
        assertEquals(6, reloaded.size)
        assertEquals("专项错题第 3 题", reloaded[2].title)

        val practicePdf = DocScannerUltimateEngine.composeMistakePracticeExamPdfBytes(
            paperTitle = "期末数学错题重练卷",
            items = reloaded,
            spacing = AnswerSpacePreset.GENEROUS,
            includeAnswerKeyPage = true
        )
        val pdfText = String(practicePdf, StandardCharsets.ISO_8859_1)
        assertTrue(pdfText.startsWith("%PDF-1.4"))
        assertTrue(pdfText.trimEnd().endsWith("%%EOF"))
        assertTrue(pdfText.contains("/MediaBox [0 0 595 842]"))
        assertTrue(pdfText.contains("[3 3] 0 d")) // dashed answer guide lines
        assertTrue(pdfText.contains("(Answer & Review Notes) Tj"))
        val pageCountMatch = Regex("""/Type /Pages /Kids \[[^\]]*] /Count (\d+)""").find(pdfText)
        assertNotNull(pageCountMatch)
        assertTrue((pageCountMatch!!.groupValues[1].toInt()) >= 3)
    }

    // ========================================================================
    // 6. Screen Moiré Suppression & Dual-Shot Laminated ID Anti-Glare Fusion
    // ========================================================================

    @Test
    fun screenMoireSuppressionAndDualShotAntiGlareFusionEliminateHotspots() {
        // 1. Subpixel rainbow chroma Moiré interference suppression
        val mw = 32
        val mh = 32
        val moireRgba = ByteArray(mw * mh * 4)
        for (y in 0 until mh) {
            for (x in 0 until mw) {
                val sign = if ((x + y) % 2 == 0) 1 else -1
                val o = (y * mw + x) * 4
                moireRgba[o] = (160 + 46 * sign).toByte()
                moireRgba[o + 1] = 160.toByte()
                moireRgba[o + 2] = (160 - 46 * sign).toByte()
                moireRgba[o + 3] = 255.toByte()
            }
        }
        val suppressed = DocScannerUltimateEngine.suppressScreenMoireRgba(moireRgba, mw, mh, strength = 0.88f)
        val midOff = (16 * mw + 16) * 4
        val chromaDiffBefore = abs((moireRgba[midOff].toInt() and 0xFF) - (moireRgba[midOff + 2].toInt() and 0xFF))
        val chromaDiffAfter = abs((suppressed[midOff].toInt() and 0xFF) - (suppressed[midOff + 2].toInt() and 0xFF))
        assertTrue("Expected strong chroma Moiré attenuation: $chromaDiffBefore -> $chromaDiffAfter", chromaDiffAfter < chromaDiffBefore / 3)

        // 2. Dual-Shot Laminated ID Anti-Glare Fusion with translational shift auto-alignment (dx=+2, dy=-1)
        val w = 44
        val h = 44
        fun cardBaseColor(cx: Int, cy: Int): IntArray {
            return when {
                cy in 19..21 && cx in 8..35 -> intArrayOf(26, 30, 38)    // dark printed ID number band
                (cx / 6 + cy / 6) % 2 == 0 -> intArrayOf(58, 112, 178)   // guilloche blue pattern A
                else -> intArrayOf(72, 128, 192)                         // guilloche blue pattern B
            }
        }

        val shotA = ByteArray(w * h * 4)
        val shotB = ByteArray(w * h * 4)
        val shiftDx = 2
        val shiftDy = -1

        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                val cA = cardBaseColor(x, y)
                // Shot A has blinding white specular glare over left region (x in 9..17, y in 14..25)
                if (x in 9..17 && y in 14..25) {
                    shotA[o] = 253.toByte(); shotA[o + 1] = 254.toByte(); shotA[o + 2] = 255.toByte()
                } else {
                    shotA[o] = cA[0].toByte(); shotA[o + 1] = cA[1].toByte(); shotA[o + 2] = cA[2].toByte()
                }
                shotA[o + 3] = 255.toByte()

                // Shot B is shifted by (+2, -1) and has glare on right region instead
                val srcX = (x - shiftDx).coerceIn(0, w - 1)
                val srcY = (y - shiftDy).coerceIn(0, h - 1)
                val cB = cardBaseColor(srcX, srcY)
                if (srcX in 27..34 && srcY in 14..25) {
                    shotB[o] = 252.toByte(); shotB[o + 1] = 253.toByte(); shotB[o + 2] = 255.toByte()
                } else {
                    shotB[o] = cB[0].toByte(); shotB[o + 1] = cB[1].toByte(); shotB[o + 2] = cB[2].toByte()
                }
                shotB[o + 3] = 255.toByte()
            }
        }

        val fused = DocScannerUltimateEngine.mergeAntiGlareDualShotsRgba(shotA, shotB, w, h, autoAlignMaxShiftPx = 6)

        // Former Shot-A glare over dark ID text at (13, 20) must recover crisp dark ink (< 75)
        val textProbe = (20 * w + 13) * 4
        val textLuma = ((fused[textProbe].toInt() and 0xFF) + (fused[textProbe + 1].toInt() and 0xFF) + (fused[textProbe + 2].toInt() and 0xFF)) / 3
        assertTrue("Expected dark ID text recovered under Shot-A glare, got luma=$textLuma", textLuma < 75)

        // Former Shot-B glare region at (30, 16) must retain clean blue card guilloche from Shot A
        val rightProbe = (16 * w + 30) * 4
        assertTrue((fused[rightProbe].toInt() and 0xFF) < 105)
        assertTrue((fused[rightProbe + 2].toInt() and 0xFF) in 150..210)
    }

    // ========================================================================
    // 7. Multi-Page Contract Straddle Seal (骑缝章) Vertical Slicing
    // ========================================================================

    @Test
    fun multiPageContractStraddleSealSlicesVerticallyFlushToRightMargin() {
        val sealCfg = OfficialSealConfig(
            shape = OfficialSealShape.CIRCULAR,
            topUnitText = "瞬贴企业电子签章中心",
            bottomLabelText = "合同骑缝章",
            showCenterStar = true
        )
        val slices = DocScannerUltimateEngine.generateStraddleSealSlicesRgba(
            sealConfig = sealCfg,
            pageCount = 5,
            sealDiameterPx = 250,
            centerYNorm = 0.50f
        )
        assertEquals(5, slices.size)
        var widthSum = 0
        for ((idx, s) in slices.withIndex()) {
            assertEquals(idx, s.pageIndex)
            assertEquals(5, s.totalPages)
            assertEquals(1.0f, s.targetRightNorm, 0.0001f)
            assertTrue(s.targetLeftNorm in 0.85f..0.995f)
            widthSum += s.sliceWidth
        }
        assertEquals(250, widthSum)

        val blankPages = List(5) { fillSolidRgba(200, 280, 255, 255, 255) }
        val stampedPages = DocScannerUltimateEngine.stampStraddleSealOnPagesRgba(blankPages, sealCfg, centerYNorm = 0.50f)
        assertEquals(5, stampedPages.size)
        for ((pIdx, pg) in stampedPages.withIndex()) {
            var rightEdgeCrimsonCount = 0
            var leftHalfNonWhiteCount = 0
            for (y in 0 until pg.height) {
                for (x in 0 until pg.width) {
                    val o = (y * pg.width + x) * 4
                    val r = pg.rgba[o].toInt() and 0xFF
                    val g = pg.rgba[o + 1].toInt() and 0xFF
                    val b = pg.rgba[o + 2].toInt() and 0xFF
                    if (x >= pg.width - 42 && r > 175 && g < 95 && b < 95) {
                        rightEdgeCrimsonCount++
                    }
                    if (x < 100 && (r < 250 || g < 250 || b < 250)) {
                        leftHalfNonWhiteCount++
                    }
                }
            }
            assertTrue("Page ${pIdx + 1} right margin must carry crimson straddle seal strip", rightEdgeCrimsonCount >= 12)
            assertEquals("Left half of page ${pIdx + 1} must remain untouched white", 0, leftHalfNonWhiteCount)
        }
    }

    // ========================================================================
    // 8. PDF AcroForm /Fields Inspector & Pure-JVM Incremental Form Filler
    // ========================================================================

    @Test
    fun pdfAcroFormInspectorAndPureJvmFillerParseAndSealFieldsWithSha256() {
        val sampleAcroPdf = """
            %PDF-1.4
            1 0 obj << /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >> endobj
            2 0 obj << /Type /Pages /Kids [ 4 0 R ] /Count 1 >> endobj
            3 0 obj << /Fields [ 5 0 R 6 0 R ] >> endobj
            4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Annots [ 5 0 R 6 0 R ] >> endobj
            5 0 obj << /Type /Annot /Subtype /Widget /FT /Tx /T (party_a_name) /V (Draft Name) /Rect [100 680 340 704] /P 4 0 R >> endobj
            6 0 obj << /Type /Annot /Subtype /Widget /FT /Btn /T (agree_clause) /V /Off /Rect [100 640 118 658] /P 4 0 R >> endobj
            xref
            0 7
            trailer << /Size 7 /Root 1 0 R >>
            startxref
            420
            %%EOF
        """.trimIndent().toByteArray(StandardCharsets.ISO_8859_1)

        val inspected = DocScannerUltimateEngine.inspectPdfAcroFormFields(sampleAcroPdf)
        assertEquals(2, inspected.size)
        assertEquals("party_a_name", inspected[0].name)
        assertEquals(PdfFormFieldKind.TEXT, inspected[0].kind)
        assertEquals("Draft Name", inspected[0].value)
        assertEquals(0, inspected[0].pageIndex)

        assertEquals("agree_clause", inspected[1].name)
        assertEquals(PdfFormFieldKind.CHECKBOX, inspected[1].kind)
        assertEquals("false", inspected[1].value)

        val (filledBytes, sha256) = DocScannerUltimateEngine.fillPdfAcroFormFieldsPureJvm(
            pdfBytes = sampleAcroPdf,
            fieldValues = mapOf(
                "party_a_name" to "瞬贴企业签署中心",
                "agree_clause" to "true"
            )
        )
        assertEquals(64, sha256.length)
        assertEquals(sha256, DocScannerUltimateEngine.sha256Hex(filledBytes))

        val reinspected = DocScannerUltimateEngine.inspectPdfAcroFormFields(filledBytes)
        assertEquals(2, reinspected.size)
        assertEquals("瞬贴企业签署中心", reinspected.first { it.name == "party_a_name" }.value)
        assertEquals("true", reinspected.first { it.name == "agree_clause" }.value)
    }

    // ========================================================================
    // 9. Hands-Free Page-Turn Stillness Auto-Shutter & TTS Sentence Splitter
    // ========================================================================

    @Test
    fun pageTurnStillnessAutoShutterStateMachineAndTtsSentenceSplitterWork() {
        fun buildSharpBookPage(phaseShift: Int): ByteArray {
            val w = 96
            val h = 96
            val buf = ByteArray(w * h * 4)
            for (y in 0 until h) {
                val isInkLine = ((y + phaseShift) % 6) < 2
                for (x in 0 until w) {
                    val v = if (isInkLine && ((x + phaseShift) % 8 != 0)) 24 else 242
                    val o = (y * w + x) * 4
                    buf[o] = v.toByte(); buf[o + 1] = v.toByte(); buf[o + 2] = v.toByte(); buf[o + 3] = 255.toByte()
                }
            }
            return buf
        }

        val page1 = buildSharpBookPage(0)
        val turningBlur = fillSolidRgba(96, 96, 128, 128, 128).rgba
        val page2 = buildSharpBookPage(3)

        val machine = DocScannerUltimateEngine.PageTurnAutoShutterMachine(
            motionSpikeThreshold = 15.0f,
            stillnessThreshold = 4.8f,
            minSharpnessScore = 12.0f,
            requiredStillnessMs = 500L,
            postCaptureCooldownMs = 800L
        )

        val e0 = machine.evaluate(page1, 96, 96, 0L)
        assertEquals(PageTurnPhase.READY_FIRST_PAGE, e0.phase)
        assertFalse(e0.shouldFireShutter)

        val e1 = machine.evaluate(page1, 96, 96, 250L)
        assertEquals(PageTurnPhase.SETTLING_STILLNESS, e1.phase)
        assertFalse(e1.shouldFireShutter)

        // First page held steady & sharp for >= 500ms -> fires shutter!
        val eFire1 = machine.evaluate(page1, 96, 96, 540L)
        assertEquals(PageTurnPhase.TRIGGER_SHUTTER, eFire1.phase)
        assertTrue(eFire1.shouldFireShutter)

        // Holding the SAME page past cooldown must NOT double-capture before user turns the page
        val eWait = machine.evaluate(page1, 96, 96, 1600L)
        assertEquals(PageTurnPhase.COOLDOWN_WAIT_TURN, eWait.phase)
        assertFalse(eWait.shouldFireShutter)

        // User turns page -> motion spike transitions to TURNING_PAGE
        val eTurn = machine.evaluate(turningBlur, 96, 96, 1800L)
        assertEquals(PageTurnPhase.TURNING_PAGE, eTurn.phase)
        assertFalse(eTurn.shouldFireShutter)

        // New page 2 settles flat and sharp -> fires second shutter automatically!
        machine.evaluate(page2, 96, 96, 1950L) // arrival transition frame
        val eSettle2 = machine.evaluate(page2, 96, 96, 2050L)
        assertEquals(PageTurnPhase.SETTLING_STILLNESS, eSettle2.phase)
        assertFalse(eSettle2.shouldFireShutter)

        val eFire2 = machine.evaluate(page2, 96, 96, 2600L)
        assertEquals(PageTurnPhase.TRIGGER_SHUTTER, eFire2.phase)
        assertTrue(eFire2.shouldFireShutter)

        // TTS sentence highlighter segmentation
        val sentences = DocScannerUltimateEngine.splitTextIntoProofreadSentences("第一段合同主体核对无误。第二条付款金额壹拾万元整！请确认签署日期？")
        assertEquals(3, sentences.size)
        assertEquals("第一段合同主体核对无误。", sentences[0].text)
        assertEquals("第二条付款金额壹拾万元整！", sentences[1].text)
        assertEquals("请确认签署日期？", sentences[2].text)
        assertTrue(sentences[0].endOffset <= sentences[1].startOffset)
    }

    // ========================================================================
    // 10. Native Electronic PDF Styled Text, Color, CMap, Hyperlink & Vector Table
    // ========================================================================

    @Test
    fun nativeElectronicPdfExtractorPreservesStyleColorsHyperlinksAndVectorTablesInDocxXlsxPptx() {
        val cmapStream = """
            /CIDInit /ProcSet findresource begin
            12 dict begin
            begincmap
            1 begincodespacerange
            <0001> <FFFF>
            endcodespacerange
            2 beginbfchar
            <0001> <5408>
            <0002> <540C>
            endbfchar
            endcmap
        """.trimIndent()

        val rawContentCommands = """
            BT
            /F1 18 Tf
            0.85 0.12 0.12 rg
            1 0 0 1 72 780 Tm
            (Official Summary) Tj
            ET
            BT
            /F2 12 Tf
            0.10 0.35 0.88 rg
            1 0 0 1 72 740 Tm
            (Portal Reference) Tj
            ET
            BT
            /F2 12 Tf
            0.06 0.09 0.16 rg
            1 0 0 1 110 700 Tm
            <00010002> Tj
            ET
            72 600 200 40 re S
            272 600 200 40 re S
            72 560 200 40 re S
            272 560 200 40 re S
            BT /F1 11 Tf 1 0 0 1 90 616 Tm (Category) Tj ET
            BT /F1 11 Tf 1 0 0 1 290 616 Tm (Amount) Tj ET
            BT /F2 11 Tf 1 0 0 1 90 576 Tm (Enterprise) Tj ET
            BT /F2 11 Tf 1 0 0 1 290 576 Tm (2560) Tj ET
        """.trimIndent().toByteArray(StandardCharsets.ISO_8859_1)

        // Compress /Contents with zlib /FlateDecode to verify real stream inflation
        val deflater = Deflater()
        deflater.setInput(rawContentCommands)
        deflater.finish()
        val flateBos = ByteArrayOutputStream()
        val tmp = ByteArray(512)
        while (!deflater.finished()) {
            val n = deflater.deflate(tmp)
            if (n > 0) flateBos.write(tmp, 0, n) else break
        }
        deflater.end()
        val compressedContent = flateBos.toByteArray()

        val pdfBos = ByteArrayOutputStream()
        fun writeAscii(s: String) = pdfBos.write(s.toByteArray(StandardCharsets.ISO_8859_1))
        writeAscii("%PDF-1.4\n")
        writeAscii("1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n")
        writeAscii("2 0 obj << /Type /Pages /Kids [ 3 0 R ] /Count 1 >> endobj\n")
        writeAscii("3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources 4 0 R /Contents 8 0 R /Annots [ 7 0 R ] >> endobj\n")
        writeAscii("4 0 obj << /Font << /F1 5 0 R /F2 6 0 R >> >> endobj\n")
        writeAscii("5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >> endobj\n")
        writeAscii("6 0 obj << /Type /Font /Subtype /Type0 /BaseFont /STSong /ToUnicode 9 0 R >> endobj\n")
        writeAscii("7 0 obj << /Type /Annot /Subtype /Link /Rect [72 730 260 755] /A << /S /URI /URI (https://fwpt.cn/docs) >> >> endobj\n")
        writeAscii("8 0 obj << /Filter /FlateDecode /Length ${compressedContent.size} >>\nstream\n")
        pdfBos.write(compressedContent)
        writeAscii("\nendstream\nendobj\n")
        val cmapBytes = cmapStream.toByteArray(StandardCharsets.ISO_8859_1)
        writeAscii("9 0 obj << /Length ${cmapBytes.size} >>\nstream\n")
        pdfBos.write(cmapBytes)
        writeAscii("\nendstream\nendobj\n%%EOF\n")

        val extracted = DocScannerUltimateEngine.extractNativeElectronicPdf(pdfBos.toByteArray())
        assertTrue(extracted.hasElectronicText)
        assertEquals(1, extracted.pages.size)
        val pg = extracted.pages[0]

        val titleRun = pg.runs.firstOrNull { it.text == "Official Summary" }
        assertNotNull(titleRun)
        assertTrue(titleRun!!.bold)
        assertEquals(18f, titleRun.fontSizePt, 0.01f)
        assertEquals("#D91F1F", titleRun.colorHex)

        val linkRun = pg.runs.firstOrNull { it.text == "Portal Reference" }
        assertNotNull(linkRun)
        assertEquals("https://fwpt.cn/docs", linkRun!!.hyperlinkUrl)

        val cmapRun = pg.runs.firstOrNull { it.text == "合同" }
        assertNotNull("Expected /ToUnicode CMap glyph decoding for '合同'", cmapRun)

        assertEquals(1, pg.tables.size)
        val tbl = pg.tables[0]
        assertEquals(listOf("Category", "Amount"), tbl.rows[0])
        assertEquals(listOf("Enterprise", "2560"), tbl.rows[1])

        // Styled .docx export verification
        val docxBytes = DocScannerUltimateEngine.buildStyledDocxFromNativePdf("电子文档报告", extracted)
        val docXml = readZipTextEntry(docxBytes, "word/document.xml")
        val relsXml = readZipTextEntry(docxBytes, "word/_rels/document.xml.rels")
        assertNotNull(docXml)
        assertNotNull(relsXml)
        assertWellFormedXml(docXml!!)
        assertWellFormedXml(relsXml!!)
        assertTrue(docXml.contains("""w:color w:val="D91F1F""""))
        assertTrue(docXml.contains("""w:sz w:val="36"""")) // 18pt = 36 half-points
        assertTrue(docXml.contains("<w:hyperlink"))
        assertTrue(docXml.contains("<w:tbl>"))
        assertTrue(relsXml.contains("""Target="https://fwpt.cn/docs" TargetMode="External""""))

        // .xlsx & .pptx exports are valid zip packages with well-formed XML
        val xlsxBytes = DocScannerUltimateEngine.buildXlsxFromNativePdf("汇总表", extracted)
        val sheetXml = readZipTextEntry(xlsxBytes, "xl/worksheets/sheet1.xml")
        assertNotNull(sheetXml)
        assertWellFormedXml(sheetXml!!)

        val pptxBytes = DocScannerUltimateEngine.buildPptxFromNativePdf("演示汇报", extracted)
        val slideXml = readZipTextEntry(pptxBytes, "ppt/slides/slide1.xml")
        assertNotNull(slideXml)
        assertWellFormedXml(slideXml!!)
        assertTrue(slideXml.contains("Official Summary"))
        assertTrue(slideXml.contains("D91F1F"))
    }

    // ========================================================================
    // 11. Zero-Config Official OneID Personal Cloud Vault Helpers & Error Guard
    // ========================================================================

    @Test
    fun oneIdCloudVaultZeroConfigHelpersNormalizeFoldersAndGuardNonJsonGatewayErrors() {
        assertEquals("https://fwpt.cn/pinshot-api", OneIdCloudVaultClient.DEFAULT_API_BASE)
        assertEquals("https://fwpt.cn/auth", OneIdCloudVaultClient.DEFAULT_ONEID_ISSUER)
        assertEquals("pinshot-desktop", OneIdCloudVaultClient.DEFAULT_ONEID_CLIENT_ID)

        assertEquals(
            "/2026合同/已盖章",
            OneIdCloudVaultClient.normalizeVaultFolderPath("\\2026合同\\草稿\\..\\已盖章\\")
        )
        assertEquals("/", OneIdCloudVaultClient.normalizeVaultFolderPath("../../.."))

        val session = OneIdVaultSession("u_101", "tester", "t@fwpt.cn", "jwt.tok.sig", "ref_tok", 1900000000000L)
        val restoredSession = OneIdVaultSession.fromJson(session.toJson().toString())
        assertNotNull(restoredSession)
        assertEquals("u_101", restoredSession!!.sub)
        assertEquals("jwt.tok.sig", restoredSession.accessToken)

        val quota = OneIdCloudVaultClient.parseQuotaJson(
            JSONObject("""{"ok":true,"usedBytes":1048576,"quotaBytes":524288000,"itemCount":4,"trashCount":1}""")
        )
        assertEquals(1048576L, quota.usedBytes)
        assertEquals(524288000L, quota.quotaBytes)
        assertEquals(4, quota.itemCount)
        assertEquals(1, quota.trashCount)

        val listResp = OneIdCloudVaultClient.parseVaultListJson(
            JSONObject(
                """{
                    "folder": "/扫描归档",
                    "folders": ["/扫描归档/发票", "/扫描归档/合同"],
                    "items": [
                        {"id":"v1","name":"采购合同.pdf","folderPath":"/扫描归档","mimeType":"application/pdf","sizeBytes":40960,"sha256":"abc","updatedAt":1700000000000,"trashedAt":0}
                    ]
                }"""
            )
        )
        assertEquals("/扫描归档", listResp.currentFolder)
        assertEquals(listOf("/扫描归档/合同", "/扫描归档/发票"), listResp.folders)
        assertEquals(1, listResp.items.size)
        assertEquals("采购合同.pdf", listResp.items[0].name)

        // Plain-text 403/502 gateway errors must NEVER throw JSONException or hide behind vague text
        val err = runCatching {
            OneIdCloudVaultClient.parseSafeApiJson(403, "Invalid CORS request", "获取云空间配额")
        }.exceptionOrNull()
        assertNotNull(err)
        assertTrue(err!!.message.orEmpty().contains("Invalid CORS request"))
    }
}
