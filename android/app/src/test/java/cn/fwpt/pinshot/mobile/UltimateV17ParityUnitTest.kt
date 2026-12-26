package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.ApngBlendOp
import cn.fwpt.pinshot.mobile.core.ApngDisposeOp
import cn.fwpt.pinshot.mobile.core.ApngFrameSpec
import cn.fwpt.pinshot.mobile.core.ArchiveContainerKind
import cn.fwpt.pinshot.mobile.core.AudioMetadataTagEditor
import cn.fwpt.pinshot.mobile.core.AudioMetadataTags
import cn.fwpt.pinshot.mobile.core.BoardCaptureMode
import cn.fwpt.pinshot.mobile.core.CloudVaultV17Client
import cn.fwpt.pinshot.mobile.core.DocUltimateV17Engine
import cn.fwpt.pinshot.mobile.core.HdrToneMappingEngine
import cn.fwpt.pinshot.mobile.core.HdrTransferMode
import cn.fwpt.pinshot.mobile.core.IncrementalAcroFieldSpec
import cn.fwpt.pinshot.mobile.core.KaraokeWordSweepEngine
import cn.fwpt.pinshot.mobile.core.PgsSupSubtitleParser
import cn.fwpt.pinshot.mobile.core.PhotoUltimateV17Engine
import cn.fwpt.pinshot.mobile.core.PositionedTextBox
import cn.fwpt.pinshot.mobile.core.PsdBlendModeV17
import cn.fwpt.pinshot.mobile.core.RgbaImageBuffer
import cn.fwpt.pinshot.mobile.core.ToneMapCurvePreset
import cn.fwpt.pinshot.mobile.core.VAULT_CHUNK_SIZE_BYTES
import cn.fwpt.pinshot.mobile.core.VaultSyncEvent
import cn.fwpt.pinshot.mobile.core.VaultVersionItem
import cn.fwpt.pinshot.mobile.core.VocalIsolationDspEngine
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream
import kotlin.math.abs
import kotlin.math.sin

class UltimateV17ParityUnitTest {

    private fun makeMinimalVectorPdf(): ByteArray {
        val sb = StringBuilder()
        sb.append("%PDF-1.7\n")
        val off1 = sb.length
        sb.append("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        val off2 = sb.length
        sb.append("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n")
        val off3 = sb.length
        sb.append("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n")
        val stream = "BT /F1 12 Tf 72 720 Td (Original Vector Text) Tj ET"
        val off4 = sb.length
        sb.append("4 0 obj\n<< /Length ${stream.length} >>\nstream\n$stream\nendstream\nendobj\n")
        val xref = sb.length
        sb.append("xref\n0 5\n")
        sb.append("0000000000 65535 f \n")
        sb.append(String.format("%010d 00000 n \n", off1))
        sb.append(String.format("%010d 00000 n \n", off2))
        sb.append(String.format("%010d 00000 n \n", off3))
        sb.append(String.format("%010d 00000 n \n", off4))
        sb.append("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n$xref\n%%EOF\n")
        return sb.toString().toByteArray(StandardCharsets.ISO_8859_1)
    }

    @Test
    fun testSevenZipCopyAndLzma2Roundtrip() {
        val payloads = linkedMapOf(
            "page01.png" to "PNG-PAYLOAD-01".toByteArray(),
            "chapter/page02.jpg" to "JPEG-PAYLOAD-02-LONGER-DATA".toByteArray()
        )
        for (useLzma2 in listOf(false, true)) {
            val archive = PhotoUltimateV17Engine.buildSynthetic7zArchive(payloads, useLzma2 = useLzma2)
            assertEquals(ArchiveContainerKind.SEVEN_Z, PhotoUltimateV17Engine.detectArchiveKind(archive))
            val info = PhotoUltimateV17Engine.inspectUniversalArchive(archive, "comic.7z").getOrThrow()
            assertEquals(2, info.entries.size)
            assertEquals(if (useLzma2) "LZMA2" else "Copy", info.entries[0].methodLabel)
            val extracted = PhotoUltimateV17Engine.extract7zEntries(archive).getOrThrow()
            assertArrayEquals(payloads["page01.png"], extracted["page01.png"])
            assertArrayEquals(payloads["chapter/page02.jpg"], extracted["chapter/page02.jpg"])
        }
    }

    @Test
    fun testRar5ArchiveInspectionAndExtraction() {
        val payloads = linkedMapOf(
            "cover.jpg" to byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 1, 2, 3, 0xFF.toByte(), 0xD9.toByte()),
            "p02.png" to "PAGE-TWO-DATA".toByteArray()
        )
        val rar5 = PhotoUltimateV17Engine.buildSyntheticRar5Archive(payloads)
        assertEquals(ArchiveContainerKind.RAR5, PhotoUltimateV17Engine.detectArchiveKind(rar5))
        val info = PhotoUltimateV17Engine.inspectUniversalArchive(rar5, "manga.cbr").getOrThrow()
        assertEquals(2, info.entries.size)
        val extracted = PhotoUltimateV17Engine.extractRarEntries(rar5).getOrThrow()
        assertArrayEquals(payloads["cover.jpg"], extracted["cover.jpg"])
        assertArrayEquals(payloads["p02.png"], extracted["p02.png"])
    }

    @Test
    fun testEncryptedZipCryptoAndWinZipAes256Unlock() {
        val files = linkedMapOf("secret.txt" to "PinShot Encrypted Vault Entry!".toByteArray())

        val zipCrypto = PhotoUltimateV17Engine.buildEncryptedZipCrypto(files, "Pass123!")
        val insp1 = PhotoUltimateV17Engine.inspectUniversalArchive(zipCrypto, "a.zip").getOrThrow()
        assertTrue(insp1.hasEncryptedEntries)
        assertTrue(PhotoUltimateV17Engine.unlockEncryptedZip(zipCrypto, "WrongPass").isFailure)
        val ok1 = PhotoUltimateV17Engine.unlockEncryptedZip(zipCrypto, "Pass123!").getOrThrow()
        assertEquals("ZipCrypto", ok1.schemeLabel)
        assertArrayEquals(files["secret.txt"], ok1.unlockedEntries["secret.txt"])

        val aesZip = PhotoUltimateV17Engine.buildEncryptedWinZipAes256(files, "AesSecret#2026")
        val insp2 = PhotoUltimateV17Engine.inspectUniversalArchive(aesZip, "b.zip").getOrThrow()
        assertTrue(insp2.hasEncryptedEntries)
        assertTrue(PhotoUltimateV17Engine.unlockEncryptedZip(aesZip, "BadKey").isFailure)
        val ok2 = PhotoUltimateV17Engine.unlockEncryptedZip(aesZip, "AesSecret#2026").getOrThrow()
        assertEquals("WinZip AES-256", ok2.schemeLabel)
        assertArrayEquals(files["secret.txt"], ok2.unlockedEntries["secret.txt"])
    }

    @Test
    fun testTransparentRgbaApngEncodeAndDecode() {
        val w = 4
        val h = 4
        val f0 = ByteArray(w * h * 4) { i -> if (i % 4 == 3) 128.toByte() else 200.toByte() }
        val f1 = ByteArray(w * h * 4) { i -> if (i % 4 == 0) 250.toByte() else if (i % 4 == 3) 255.toByte() else 20.toByte() }
        val apng = PhotoUltimateV17Engine.encodeApngRgba(
            frames = listOf(
                ApngFrameSpec(w, h, f0, delayNum = 100, delayDen = 1000, disposeOp = ApngDisposeOp.NONE, blendOp = ApngBlendOp.SOURCE),
                ApngFrameSpec(w, h, f1, delayNum = 150, delayDen = 1000, disposeOp = ApngDisposeOp.BACKGROUND, blendOp = ApngBlendOp.OVER)
            ),
            numPlays = 0
        ).getOrThrow()

        val decoded = PhotoUltimateV17Engine.decodeApngRgba(apng).getOrThrow()
        assertEquals(4, decoded.canvasWidth)
        assertEquals(4, decoded.canvasHeight)
        assertEquals(2, decoded.frames.size)
        assertEquals(100, decoded.frames[0].delayMs)
        assertEquals(150, decoded.frames[1].delayMs)
        assertEquals(128, decoded.compositedFrames[0].rgba[3].toInt() and 0xFF)
        assertEquals(250, decoded.compositedFrames[1].rgba[0].toInt() and 0xFF)
    }

    @Test
    fun testPsd24PlusBlendModesCmykTyShCr3AndDwg() {
        assertTrue(PsdBlendModeV17.entries.size >= 27)
        val mul = PhotoUltimateV17Engine.blendPsdPixel(0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, PsdBlendModeV17.MULTIPLY)
        assertEquals(0.25f, mul[0], 0.01f)
        val scr = PhotoUltimateV17Engine.blendPsdPixel(0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, PsdBlendModeV17.SCREEN)
        assertEquals(0.75f, scr[0], 0.01f)
        val lum = PhotoUltimateV17Engine.blendPsdPixel(0.8f, 0.2f, 0.2f, 0.1f, 0.9f, 0.1f, PsdBlendModeV17.LUMINOSITY)
        assertTrue(lum[0] in 0f..1f && lum[1] in 0f..1f && lum[2] in 0f..1f)

        val rgbWhite = PhotoUltimateV17Engine.convertAdobeCmykToSrgb(255, 255, 255, 255)
        assertArrayEquals(intArrayOf(255, 255, 255), rgbWhite)
        val rgbCyan = PhotoUltimateV17Engine.convertAdobeCmykToSrgb(0, 255, 255, 255)
        assertArrayEquals(intArrayOf(0, 255, 255), rgbCyan)

        val tyShPayload = ByteArrayOutputStream().apply {
            write("/EngineDict << /Editor << /Text (/Txt (".toByteArray())
            write(byteArrayOf(0xFE.toByte(), 0xFF.toByte()))
            write("瞬贴设计图层".toByteArray(StandardCharsets.UTF_16BE))
            write(") /FontSize 24.5 >> >>".toByteArray())
        }.toByteArray()
        val txt = PhotoUltimateV17Engine.parsePsdTyShBlock(tyShPayload)
        assertNotNull(txt)
        assertEquals("瞬贴设计图层", txt!!.text)
        assertEquals(24.5f, txt.fontSizePt, 0.1f)

        // Synthetic CR3 ISO-BMFF with ftyp=crx + embedded JPEG preview
        val jpegStub = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(), 0x00, 0x02, 0xFF.toByte(), 0xD9.toByte())
        val cr3 = ByteArrayOutputStream().apply {
            write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(16).array())
            write("ftyp".toByteArray())
            write("crx ".toByteArray())
            write(ByteArray(4))
            write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(8 + jpegStub.size).array())
            write("mdat".toByteArray())
            write(jpegStub)
        }.toByteArray()
        val cr3Res = PhotoUltimateV17Engine.inspectCr3IsoBmff(cr3).getOrThrow()
        assertEquals("crx", cr3Res.majorBrand)
        assertArrayEquals(jpegStub, cr3Res.embeddedJpegBytes)

        // DWG AC1032 header + DXF INSERT / DIMENSION / HATCH
        val dwgHeader = ByteArray(256)
        System.arraycopy("AC1032".toByteArray(), 0, dwgHeader, 0, 6)
        val dwgDoc = PhotoUltimateV17Engine.parseDwgOrDxfV17(dwgHeader).getOrThrow()
        assertTrue(dwgDoc.isAc1018OrNewer)
        assertEquals("AC1032", dwgDoc.versionCode)

        val dxf = """
            0
            INSERT
            2
            DOOR_A
            8
            ARCH
            10
            100.0
            20
            50.0
            41
            2.0
            42
            2.0
            50
            90.0
            0
            DIMENSION
            8
            DIM
            13
            0.0
            23
            0.0
            14
            30.0
            24
            40.0
            0
            HATCH
            2
            ANSI31
            8
            FILL
            52
            45.0
            41
            5.0
            10
            0.0
            20
            0.0
            10
            20.0
            20
            0.0
            10
            20.0
            20
            20.0
            10
            0.0
            20
            20.0
            0
            EOF
        """.trimIndent().toByteArray()
        val parsedCad = PhotoUltimateV17Engine.parseDwgOrDxfV17(dxf).getOrThrow()
        assertEquals(1, parsedCad.inserts.size)
        assertEquals(1, parsedCad.dimensions.size)
        assertEquals(50.0, parsedCad.dimensions[0].measuredDistance, 0.01)
        assertEquals(1, parsedCad.hatches.size)
        assertTrue(parsedCad.expandedSegments.any { it.sourceKind == "HATCH_FILL" })
    }

    @Test
    fun testLosslessPdfIncrementalAcroFormAndPkcs7SignVerify() {
        val basePdf = makeMinimalVectorPdf()
        val updated = DocUltimateV17Engine.appendLosslessAcroFormUpdate(
            basePdf,
            listOf(
                IncrementalAcroFieldSpec("signer_name", "Zhang San", 0, 72f, 650f, 160f, 22f),
                IncrementalAcroFieldSpec("agree_box", "", 0, 72f, 610f, 16f, 16f, isCheckbox = true, checked = true)
            )
        ).getOrThrow()

        // Original vector PDF prefix preserved bit-for-bit!
        assertArrayEquals(basePdf, updated.copyOfRange(0, basePdf.size))
        val updatedStr = String(updated, StandardCharsets.ISO_8859_1)
        assertTrue(updatedStr.contains("/AcroForm"))
        assertTrue(updatedStr.contains("/AP << /N"))
        assertTrue(updatedStr.contains("/Prev "))

        // X.509 / PKCS#7 digital signature & tamper verification
        val identity = DocUltimateV17Engine.createSelfSignedSignerIdentity("PinShot Signer")
        val signedPdf = DocUltimateV17Engine.signPdfWithPkcs7(updated, identity).getOrThrow()
        val okVerify = DocUltimateV17Engine.verifyPdfDigitalSignature(signedPdf)
        assertTrue(okVerify.hasSignature)
        assertTrue(okVerify.cryptoVerified)
        assertTrue(okVerify.integrityValid)
        assertEquals("PinShot Signer", okVerify.signerName)

        // Tamper 1 byte in original vector text -> must detect invalid integrity
        val tampered = signedPdf.copyOf()
        tampered[20] = (tampered[20].toInt() xor 0x01).toByte()
        val badVerify = DocUltimateV17Engine.verifyPdfDigitalSignature(tampered)
        assertTrue(badVerify.hasSignature)
        assertFalse(badVerify.integrityValid)
    }

    @Test
    fun testBorderlessThreeLineTablesFormulaHeaderFooterBoardPptxAndBookReorder() {
        val p1Boxes = listOf(
            PositionedTextBox("指标", 0.10f, 0.10f, 0.25f, 0.14f, 0),
            PositionedTextBox("2025", 0.45f, 0.10f, 0.60f, 0.14f, 0),
            PositionedTextBox("2026", 0.75f, 0.10f, 0.90f, 0.14f, 0),
            PositionedTextBox("营收", 0.10f, 0.18f, 0.25f, 0.22f, 0),
            PositionedTextBox("120.5", 0.45f, 0.18f, 0.60f, 0.22f, 0),
            PositionedTextBox("186.2", 0.75f, 0.18f, 0.90f, 0.22f, 0)
        )
        val p2Boxes = listOf(
            PositionedTextBox("指标", 0.10f, 0.10f, 0.25f, 0.14f, 1),
            PositionedTextBox("2025", 0.45f, 0.10f, 0.60f, 0.14f, 1),
            PositionedTextBox("2026", 0.75f, 0.10f, 0.90f, 0.14f, 1),
            PositionedTextBox("净利", 0.10f, 0.18f, 0.25f, 0.22f, 1),
            PositionedTextBox("34.0", 0.45f, 0.18f, 0.60f, 0.22f, 1),
            PositionedTextBox("58.9", 0.75f, 0.18f, 0.90f, 0.22f, 1)
        )
        val t1 = DocUltimateV17Engine.detectBorderlessThreeLineTables(p1Boxes, 0)!!
        val t2 = DocUltimateV17Engine.detectBorderlessThreeLineTables(p2Boxes, 1)!!
        assertTrue(t1.isThreeLineAcademic)
        val merged = DocUltimateV17Engine.mergeMultiPageContinuationTables(listOf(t1, t2))
        assertEquals(1, merged.size)
        assertEquals(3, merged[0].rows.size) // header deduplicated + 2 data rows

        // Handwritten formula topology: x^2 + frac(a, b)
        val formulaBoxes = listOf(
            PositionedTextBox("x", 0.10f, 0.40f, 0.16f, 0.56f),
            PositionedTextBox("2", 0.17f, 0.34f, 0.21f, 0.44f),
            PositionedTextBox("+", 0.25f, 0.42f, 0.30f, 0.54f),
            PositionedTextBox("a", 0.40f, 0.32f, 0.46f, 0.42f),
            PositionedTextBox("—", 0.36f, 0.45f, 0.52f, 0.47f),
            PositionedTextBox("b", 0.40f, 0.50f, 0.46f, 0.60f)
        )
        val formula = DocUltimateV17Engine.recognizeHandwrittenFormulaTopology(formulaBoxes)
        assertTrue(formula.latex.contains("x^{2}"))
        assertTrue(formula.latex.contains("\\frac{a}{b}"))

        // PDF -> Word header1.xml & footer1.xml
        val docx = DocUltimateV17Engine.buildDocxWithHeaderFooter(
            title = "年度报告",
            pagesLines = listOf(
                listOf("瞬贴企业年度报告", "第一章 概览", "第 1 页"),
                listOf("瞬贴企业年度报告", "第二章 财务明细", "第 2 页")
            )
        )
        val zipNames = mutableSetOf<String>()
        ZipInputStream(ByteArrayInputStream(docx)).use { zis ->
            while (true) {
                val e = zis.nextEntry ?: break
                zipNames.add(e.name)
            }
        }
        assertTrue(zipNames.contains("word/header1.xml"))
        assertTrue(zipNames.contains("word/footer1.xml"))

        // Blackboard purifier -> PPTX
        val darkPixels = ByteArray(4 * 4 * 4) { i -> if (i % 4 == 3) 255.toByte() else 25.toByte() }
        val purified = DocUltimateV17Engine.purifyBoardCapture(
            RgbaImageBuffer(darkPixels, 4, 4),
            listOf("微积分第三讲", "拉格朗日中值定理", "泰勒展开公式"),
            BoardCaptureMode.AUTO
        )
        assertEquals(BoardCaptureMode.DARK_BLACKBOARD, purified.detectedMode)
        assertTrue((purified.purifiedRgba.rgba[0].toInt() and 0xFF) >= 240)
        val pptx = DocUltimateV17Engine.buildPurifiedBoardPptx(listOf(purified))
        assertTrue(pptx.size > 200)

        // Book page-number auto-reorder & missing page detection
        val reorder = DocUltimateV17Engine.reorderScannedBookPages(
            listOf("正文内容\n第 4 页", "前言\nii", "正文开始\n第 1 页", "继续\n第 2 页")
        )
        assertEquals(listOf(1, 2, 3, 0), reorder.orderedOriginalIndices)
        assertEquals(listOf(3), reorder.missingPageNumbers)
    }

    @Test
    fun testCloudVaultChunkingKaraokeDspAudioTagsPgsSupAndHdrToneMap() {
        // 4 MB chunk planner + resumable diff + 5-version cap + sync event reducer
        val bigBuf = ByteArray(VAULT_CHUNK_SIZE_BYTES + 128 * 1024) { (it % 251).toByte() }
        val plan = CloudVaultV17Client.planChunkedUpload("archive.pdf", bigBuf)
        assertEquals(2, plan.chunks.size)
        assertEquals(64, plan.fileSha256Hex.length)
        val rem = CloudVaultV17Client.computeRemainingChunks(plan, setOf(0))
        assertEquals(1, rem.size)
        assertEquals(1, rem[0].chunkIndex)

        val versions = (1..7).map { VaultVersionItem("v$it", it, 100L, "h$it", it * 1000L) }
        assertEquals(5, CloudVaultV17Client.pruneToMaxFiveVersions(versions).size)
        val reduced = CloudVaultV17Client.applySyncEventsLocally(
            mapOf("1" to ("old.pdf" to "/")),
            listOf(
                VaultSyncEvent(1, "rename", "1", "new.pdf", "/docs", 10L),
                VaultSyncEvent(2, "upsert", "2", "b.png", "/", 20L),
                VaultSyncEvent(3, "trash", "2", "b.png", "/", 30L)
            )
        )
        assertEquals(mapOf("1" to ("new.pdf" to "/docs")), reduced)

        // Vocal isolation DSP: center 1 kHz vocal suppressed in karaoke accompaniment mode
        val pcm = ShortArray(4000)
        for (s in 0 until 2000) {
            val vocal = (sin(2.0 * Math.PI * 1000.0 * s / 44100.0) * 18000.0).toInt().toShort()
            pcm[s * 2] = vocal
            pcm[s * 2 + 1] = vocal
        }
        val accomp = VocalIsolationDspEngine.processStereoPcm16(pcm, 44100, VocalIsolationMode.KARAOKE_ACCOMPANIMENT, 0.95f)
        val origEnergy = pcm.drop(400).map { abs(it.toInt()) }.average()
        val accompEnergy = accomp.drop(400).map { abs(it.toInt()) }.average()
        assertTrue("Expected center vocal energy attenuated", accompEnergy < origEnergy * 0.25)

        // Word-level karaoke sweep + ±0.1s offset
        val lyrics = KaraokeWordSweepEngine.parseEnhancedKaraokeLyrics(
            "[00:01.00]<00:01.00>Pin<00:01.50>Shot<00:02.00>Go"
        )
        assertEquals(1, lyrics.size)
        assertEquals(3, lyrics[0].words.size)
        val off = KaraokeWordSweepEngine.adjustLyricsOffsetMs(0L, -2)
        assertEquals(-200L, off)
        assertEquals("-0.2s", KaraokeWordSweepEngine.formatOffsetBadge(off))
        val sweep = KaraokeWordSweepEngine.evaluateKaraokeSweep(lyrics, 1550L, 0L)
        assertEquals(0, sweep.activeLineIndex)
        assertEquals(1, sweep.activeWordIndex)

        // MP3 / FLAC / M4A tags & embedded lyrics
        val tags = AudioMetadataTags("MP3", "星光夜曲", "瞬贴乐团", "测试专辑", "2026", "[00:01.00]测试歌词")
        val mp3Out = AudioMetadataTagEditor.writeTags(byteArrayOf(0xFF.toByte(), 0xFB.toByte(), 0x90.toByte(), 0x00), tags).getOrThrow()
        val mp3Read = AudioMetadataTagEditor.readTags(mp3Out).getOrThrow()
        assertEquals("星光夜曲", mp3Read.title)
        assertEquals("[00:01.00]测试歌词", mp3Read.lyrics)

        val flacStub = byteArrayOf('f'.code.toByte(), 'L'.code.toByte(), 'a'.code.toByte(), 'C'.code.toByte(), 0x80.toByte(), 0, 0, 4, 1, 2, 3, 4)
        val flacOut = AudioMetadataTagEditor.writeTags(flacStub, tags.copy(format = "FLAC")).getOrThrow()
        val flacRead = AudioMetadataTagEditor.readTags(flacOut).getOrThrow()
        assertEquals("瞬贴乐团", flacRead.artist)
        assertEquals("[00:01.00]测试歌词", flacRead.lyrics)

        val m4aStub = ByteArrayOutputStream().apply {
            write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(12).array())
            write("ftyp".toByteArray())
            write("M4A ".toByteArray())
        }.toByteArray()
        val m4aOut = AudioMetadataTagEditor.writeTags(m4aStub, tags.copy(format = "M4A")).getOrThrow()
        val m4aRead = AudioMetadataTagEditor.readTags(m4aOut).getOrThrow()
        assertEquals("测试专辑", m4aRead.album)
        assertEquals("[00:01.00]测试歌词", m4aRead.lyrics)

        // PGS .sup parser
        val sup = PgsSupSubtitleParser.buildSyntheticSupPacket(2500L, 12, 4)
        val frames = PgsSupSubtitleParser.parseSupStream(sup).getOrThrow()
        assertEquals(1, frames.size)
        assertEquals(2500L, frames[0].ptsMs)
        assertEquals(12, frames[0].width)
        assertEquals(4, frames[0].height)
        assertEquals(255, frames[0].rgba[3].toInt() and 0xFF)

        // HDR10 / HLG -> SDR tone mapping
        val lut = HdrToneMappingEngine.buildToneMappingLut1D(HdrTransferMode.HDR10_PQ, ToneMapCurvePreset.ACES_FILMIC)
        assertEquals(256, lut.size)
        assertTrue(lut[0] == 0 && lut[255] >= 220 && lut[180] > lut[90])
        val hdrPix = RgbaImageBuffer(byteArrayOf(180.toByte(), 180.toByte(), 180.toByte(), 255.toByte()), 1, 1)
        val sdrPix = HdrToneMappingEngine.toneMapRgbaBuffer(hdrPix, HdrTransferMode.HLG, ToneMapCurvePreset.HABLE_UNCHARTED)
        assertTrue((sdrPix.rgba[0].toInt() and 0xFF) in 1..255)
    }
}
