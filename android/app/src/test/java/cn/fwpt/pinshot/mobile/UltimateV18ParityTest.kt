package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.AudioMetadataTagEditor
import cn.fwpt.pinshot.mobile.core.AudioMetadataTags
import cn.fwpt.pinshot.mobile.core.CloudOAuthPkceEngine
import cn.fwpt.pinshot.mobile.core.CloudOAuthProvider
import cn.fwpt.pinshot.mobile.core.CloudVaultV17Client
import cn.fwpt.pinshot.mobile.core.DocUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.IncrementalAcroFieldSpec
import cn.fwpt.pinshot.mobile.core.LongImageAspectPreset
import cn.fwpt.pinshot.mobile.core.LosslessImageContainer
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.OcrLineBox
import cn.fwpt.pinshot.mobile.core.OfficeFormatKind
import cn.fwpt.pinshot.mobile.core.OfficeReverseDocumentParser
import cn.fwpt.pinshot.mobile.core.PdfCipherKind
import cn.fwpt.pinshot.mobile.core.PdfPageInput
import cn.fwpt.pinshot.mobile.core.PdfSecurityEngine
import cn.fwpt.pinshot.mobile.core.PhotoUltimateV17Engine
import cn.fwpt.pinshot.mobile.core.PhotoUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.PhotoViewerUltimateEngine
import cn.fwpt.pinshot.mobile.core.RecognizedTable
import cn.fwpt.pinshot.mobile.core.RgbaImageBuffer
import cn.fwpt.pinshot.mobile.core.RichDocExportFormat
import cn.fwpt.pinshot.mobile.core.SealSignatureAlgorithm
import cn.fwpt.pinshot.mobile.core.VAULT_ALLOWED_EXT_MIMES_V18
import cn.fwpt.pinshot.mobile.core.VocalIsolationDspEngine
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode
import cn.fwpt.pinshot.mobile.core.XlsxTableMergeMode
import org.json.JSONObject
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

class UltimateV18ParityTest {

    private fun makeTinyJpegStub(): ByteArray = byteArrayOf(
        0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(),
        0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
        0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xFF.toByte(), 0xD9.toByte()
    )

    // ========================================================================
    // #11 Modern PDF 1.6 (V4/R4 AES-128), PDF 2.0 (V5/R6 AES-256) & Inline /Encrypt
    // ========================================================================

    @Test
    fun testModernPdf16Aes128AndPdf20R6Aes256AndInlineEncryptUnlock() {
        val jpeg = makeTinyJpegStub()
        val pages = listOf(PdfPageInput(64, 64, jpeg))

        // PDF 1.6 V=4 R=4 AES-128-CBC (/AESV2) with inline /Encrypt << ... >>
        val pdf16Inline = DocUltimateV18Engine.buildModernEncryptedPdfFromJpegs(
            pages = pages,
            userPassword = "Aes128Pass!",
            usePdf20Aes256R6 = false,
            inlineEncryptDict = true
        ).getOrThrow()
        val meta16 = DocUltimateV18Engine.parseModernEncryptDict(pdf16Inline)!!
        assertEquals(PdfCipherKind.AES_128_CBC, meta16.cipherKind)
        assertTrue(meta16.isInlineTrailerDict)
        assertTrue(PdfSecurityEngine.verifyPdfUserPassword(pdf16Inline, "Aes128Pass!"))
        assertFalse(PdfSecurityEngine.verifyPdfUserPassword(pdf16Inline, "WrongPass"))
        val unlocked16 = PdfSecurityEngine.decryptStandardPdf14Streams(pdf16Inline, "Aes128Pass!").getOrThrow()
        assertFalse(String(unlocked16, StandardCharsets.ISO_8859_1).contains("/Encrypt"))

        // PDF 2.0 V=5 R=6 Algorithm 2.B AES-256-CBC
        val pdf20R6 = DocUltimateV18Engine.buildModernEncryptedPdfFromJpegs(
            pages = pages,
            userPassword = "Pdf20Secret#2026",
            usePdf20Aes256R6 = true,
            inlineEncryptDict = false
        ).getOrThrow()
        val meta20 = DocUltimateV18Engine.parseModernEncryptDict(pdf20R6)!!
        assertEquals(PdfCipherKind.AES_256_R6, meta20.cipherKind)
        assertTrue(PdfSecurityEngine.verifyPdfUserPassword(pdf20R6, "Pdf20Secret#2026"))
        assertFalse(PdfSecurityEngine.verifyPdfUserPassword(pdf20R6, "BadPassword"))
        val unlocked20 = PdfSecurityEngine.decryptStandardPdf14Streams(pdf20R6, "Pdf20Secret#2026").getOrThrow()
        assertTrue(String(unlocked20, StandardCharsets.ISO_8859_1).startsWith("%PDF-"))
        assertFalse(String(unlocked20, StandardCharsets.ISO_8859_1).contains("/Encrypt"))
    }

    // ========================================================================
    // #12 Lossless Incremental AcroForm Update for XRef-Stream & Encrypted PDFs
    // ========================================================================

    @Test
    fun testLosslessIncrementalAcroFormForXrefStreamAndEncryptedPdf() {
        val xrefPdf = DocUltimateV18Engine.buildSyntheticXrefStreamPdf("Original Vector 1.5")
        val parsedXref = DocUltimateV18Engine.parseLastXrefStream(xrefPdf)
        assertNotNull(parsedXref)
        assertEquals(1, parsedXref!!.rootObjNum)
        assertTrue(parsedXref.objectOffsets.containsKey(3))

        val filledXref = DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
            originalPdf = xrefPdf,
            fields = listOf(IncrementalAcroFieldSpec("customer_name", "Li Si", 0, 72f, 650f, 160f, 22f))
        ).getOrThrow()
        // Original PDF bytes preserved bit-for-bit!
        assertArrayEquals(xrefPdf, filledXref.copyOfRange(0, xrefPdf.size))
        val parsedAfter = DocUltimateV18Engine.parseLastXrefStream(filledXref)
        assertNotNull(parsedAfter)
        assertTrue(parsedAfter!!.prevOffset > 0)

        // Password-unlocked encrypted PDF lossless incremental AcroForm update
        val encPdf = DocUltimateV18Engine.buildModernEncryptedPdfFromJpegs(
            pages = listOf(PdfPageInput(64, 64, makeTinyJpegStub())),
            userPassword = "FormPass88",
            usePdf20Aes256R6 = true,
            inlineEncryptDict = false
        ).getOrThrow()
        assertTrue(
            DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
                encPdf, listOf(IncrementalAcroFieldSpec("f1", "val")), password = "wrong"
            ).isFailure
        )
        val filledEnc = DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
            encPdf, listOf(IncrementalAcroFieldSpec("f1", "Approved")), password = "FormPass88"
        ).getOrThrow()
        assertArrayEquals(encPdf, filledEnc.copyOfRange(0, encPdf.size))
        assertTrue(String(filledEnc, StandardCharsets.ISO_8859_1).contains("/AcroForm"))
    }

    // ========================================================================
    // #13 Legacy Binary Office (OLE2/CFB .doc/.xls/.ppt) & .rtf/.epub/.html <-> PDF
    // ========================================================================

    @Test
    fun testOle2CfbLegacyOfficeAndRichFormatsBidirectionalConversion() {
        // OLE2/CFB .xls (BIFF8 LABEL + NUMBER)
        val wbOut = ByteArrayOutputStream()
        fun biffRec(id: Int, payload: ByteArray) {
            wbOut.write(id and 0xFF); wbOut.write((id ushr 8) and 0xFF)
            wbOut.write(payload.size and 0xFF); wbOut.write((payload.size ushr 8) and 0xFF)
            wbOut.write(payload)
        }
        biffRec(0x0809, byteArrayOf(0x00, 0x06, 0x10, 0x00)) // BOF Worksheet
        val labelStr = "Revenue".toByteArray(StandardCharsets.ISO_8859_1)
        biffRec(0x0204, byteArrayOf(0, 0, 0, 0, 0, 0, labelStr.size.toByte(), 0, 0) + labelStr)
        val numBuf = ByteBuffer.allocate(14).order(ByteOrder.LITTLE_ENDIAN)
            .putShort(0).putShort(1).putShort(0).putDouble(128.5).array()
        biffRec(0x0203, numBuf)
        val oleXls = DocUltimateV18Engine.buildSyntheticOle2File(mapOf("Workbook" to wbOut.toByteArray()))
        assertTrue(DocUltimateV18Engine.isOle2CompoundFile(oleXls))
        val parsedXls = OfficeReverseDocumentParser.parseOfficeArchive(oleXls, "legacy.xls").getOrThrow()
        assertEquals(OfficeFormatKind.XLSX, parsedXls.format)
        assertEquals("Revenue", parsedXls.sheets[0].table.rows[0][0])
        assertEquals("128.5", parsedXls.sheets[0].table.rows[0][1])

        // OLE2/CFB .ppt (TextCharsAtom 0x0FA0)
        val slideText = "Quarterly Review 2026".toByteArray(StandardCharsets.UTF_16LE)
        val pptStream = ByteBuffer.allocate(8 + slideText.size).order(ByteOrder.LITTLE_ENDIAN)
            .putShort(0x0000).putShort(0x0FA0).putInt(slideText.size).put(slideText).array()
        val olePpt = DocUltimateV18Engine.buildSyntheticOle2File(mapOf("PowerPoint Document" to pptStream))
        val parsedPpt = OfficeReverseDocumentParser.parseOfficeArchive(olePpt, "deck.ppt").getOrThrow()
        assertEquals(OfficeFormatKind.PPTX, parsedPpt.format)
        assertEquals("Quarterly Review 2026", parsedPpt.slides[0].shapes[0].text)

        // RTF + HTML + EPUB roundtrip
        val tables = listOf(RecognizedTable(listOf(listOf("Item", "Value"), listOf("CPU", "98")), 2))
        val rtfBytes = DocUltimateV18Engine.exportDocumentToRichFormat("季度报告", listOf("第一段正文内容"), tables, RichDocExportFormat.RTF)
        val rtfDoc = DocUltimateV18Engine.parseLegacyOrRichDocument(rtfBytes, "report.rtf").getOrThrow()
        assertTrue(rtfDoc.paragraphs.any { it.text.contains("第一段正文内容") })

        val htmlBytes = DocUltimateV18Engine.exportDocumentToRichFormat("网页报告", listOf("汇总说明"), tables, RichDocExportFormat.HTML)
        val htmlDoc = DocUltimateV18Engine.parseLegacyOrRichDocument(htmlBytes, "report.html").getOrThrow()
        assertEquals(1, htmlDoc.tables.size)
        assertTrue(htmlDoc.paragraphs.any { it.text.contains("汇总说明") })

        val epubBytes = DocUltimateV18Engine.exportDocumentToRichFormat("电子书导出", listOf("第一章 引言"), tables, RichDocExportFormat.EPUB)
        val epubDoc = DocUltimateV18Engine.parseLegacyOrRichDocument(epubBytes, "book.epub").getOrThrow()
        assertTrue(epubDoc.paragraphs.any { it.text.contains("第一章 引言") })
    }

    // ========================================================================
    // #14 SM3 Official Vector, SM2 Sign/Verify, ECDSA P-384 & Legacy .p12 PBES1
    // ========================================================================

    @Test
    fun testSm3Sm2EcdsaP384AndLegacyPkcs12Pbes1() {
        // GM/T 0004-2012 official SM3 test vector for "abc"
        val sm3Hex = DocUltimateV18Engine.sm3Digest("abc".toByteArray(StandardCharsets.US_ASCII))
            .joinToString("") { "%02x".format(it) }
        assertEquals("66c7f0f462eeedd9d1f2d46bdc10e4e24167c4875cf2f7a2297da02b8f4ba8e0", sm3Hex)

        // Pure-Kotlin SM2 keypair + sign + verify + PDF SM2/SM3 seal
        val sm2Kp = DocUltimateV18Engine.generateSm2KeyPair()
        val msg = "PinShot SM2 Document Payload".toByteArray(StandardCharsets.UTF_8)
        val sm2Sig = DocUltimateV18Engine.sm2Sign(sm2Kp, msg)
        assertTrue(DocUltimateV18Engine.sm2Verify(sm2Kp.publicKeyX, sm2Kp.publicKeyY, msg, sm2Sig))
        assertFalse(DocUltimateV18Engine.sm2Verify(sm2Kp.publicKeyX, sm2Kp.publicKeyY, msg + byteArrayOf(1), sm2Sig))

        val basePdf = DocUltimateV18Engine.buildSimpleVectorTextPdf("Contract", listOf("Clause 1: Approved"))
        val sm2SignedPdf = DocUltimateV18Engine.signPdfWithAlgorithmV18(basePdf, "国密印章测试", SealSignatureAlgorithm.SM2_SM3, sm2KeyPair = sm2Kp).getOrThrow()
        val sm2Res = DocUltimateV18Engine.verifyPdfSealV18(sm2SignedPdf)
        assertTrue(sm2Res.valid)
        assertEquals(SealSignatureAlgorithm.SM2_SM3, sm2Res.algorithm)

        // ECDSA P-384 PDF signing & verification
        val p384Pdf = DocUltimateV18Engine.signPdfWithAlgorithmV18(basePdf, "P384 Signer", SealSignatureAlgorithm.ECDSA_P384).getOrThrow()
        val p384Res = DocUltimateV18Engine.verifyPdfSealV18(p384Pdf)
        assertTrue(p384Res.valid)
        assertEquals(SealSignatureAlgorithm.ECDSA_P384, p384Res.algorithm)

        // Legacy .p12 PBES1: 3DES-CBC & 40-bit RC2-CBC & 128-bit RC2-CBC roundtrip
        val salt = byteArrayOf(1, 2, 3, 4, 5, 6, 7, 8)
        val secretPayload = "PKCS12-PRIVATE-KEY-MATERIAL-TEST".toByteArray(StandardCharsets.UTF_8)
        for (oid in listOf("1.2.840.113549.1.12.1.3", "1.2.840.113549.1.12.1.6", "1.2.840.113549.1.12.1.5")) {
            val enc = DocUltimateV18Engine.encryptPkcs12Pbes1(oid, "p12pass!", salt, 2048, secretPayload).getOrThrow()
            val dec = DocUltimateV18Engine.decryptPkcs12Pbes1(oid, "p12pass!", salt, 2048, enc).getOrThrow()
            assertArrayEquals(secretPayload, dec)
        }
    }

    // ========================================================================
    // #15 3D Book Curve Mesh Dewarp + Finger Removal & #16 Multi-Table XLSX + Proofread Sync
    // ========================================================================

    @Test
    fun testBookDewarpFingerRemovalMultiTableXlsxAndProofreadSync() {
        val w = 48; val h = 48
        val rgba = ByteArray(w * h * 4) { i -> if (i % 4 == 3) 255.toByte() else 245.toByte() }
        // Draw a skin-colored thumb on the left border
        for (y in 18..30) for (x in 0..6) {
            val o = (y * w + x) * 4
            rgba[o] = 215.toByte(); rgba[o + 1] = 152.toByte(); rgba[o + 2] = 122.toByte()
        }
        val dewarpRes = DocUltimateV18Engine.dewarpBookCurveMeshV18(rgba, w, h, isLeftPage = true, removeEdgeFingers = true)
        assertEquals(w, dewarpRes.width)
        assertEquals(h, dewarpRes.height)
        assertTrue(dewarpRes.fingersRemovedPixels > 0)

        // Multi-table single .xlsx workbook (Multi-Sheet & Header-Aligned Append)
        val t1 = RecognizedTable(listOf(listOf("名称", "金额"), listOf("项目A", "100")), 2)
        val t2 = RecognizedTable(listOf(listOf("名称", "金额"), listOf("项目B", "250")), 2)
        val multiSheetXlsx = DocUltimateV18Engine.exportMergedTablesToXlsxV18(
            listOf("一月" to t1, "二月" to t2), XlsxTableMergeMode.MULTI_SHEET
        ).getOrThrow()
        val parsedMulti = OfficeReverseDocumentParser.parseOfficeArchive(multiSheetXlsx, "multi.xlsx").getOrThrow()
        assertEquals(2, parsedMulti.sheets.size)
        assertEquals("一月", parsedMulti.sheets[0].name)
        assertEquals("二月", parsedMulti.sheets[1].name)

        val appendedXlsx = DocUltimateV18Engine.exportMergedTablesToXlsxV18(
            listOf("一月" to t1, "二月" to t2), XlsxTableMergeMode.APPEND_SAME_HEADER, "年度汇总"
        ).getOrThrow()
        val parsedAppend = OfficeReverseDocumentParser.parseOfficeArchive(appendedXlsx, "append.xlsx").getOrThrow()
        assertEquals(1, parsedAppend.sheets.size)
        assertEquals(3, parsedAppend.sheets[0].table.rows.size) // Deduplicated header + 2 rows

        // Proofread click hit-testing
        val syncLines = DocUltimateV18Engine.buildProofreadSyncLines(
            listOf(
                OcrLineBox("第一行标题", 10f, 10f, 180f, 40f),
                OcrLineBox("第二行正文", 10f, 60f, 180f, 90f)
            ),
            200, 200
        )
        assertEquals(0, DocUltimateV18Engine.hitTestProofreadLine(syncLines, 0.4f, 0.12f))
        assertEquals(1, DocUltimateV18Engine.hitTestProofreadLine(syncLines, 0.4f, 0.37f))
    }

    // ========================================================================
    // #5-#10 Photo Ultimate v1.18 Parity Tests
    // ========================================================================

    @Test
    fun testPhotoV18MultiPageTiffIcoLosslessMetaHdrPsdExrExtendedArchivesGridAndCad() {
        val solidRed = RgbaImageBuffer(ByteArray(8 * 8 * 4) { i -> when (i % 4) { 0 -> 220.toByte(); 3 -> 255.toByte(); else -> 20.toByte() } }, 8, 8)
        val solidBlue = RgbaImageBuffer(ByteArray(8 * 8 * 4) { i -> when (i % 4) { 2 -> 230.toByte(); 3 -> 255.toByte(); else -> 20.toByte() } }, 8, 8)

        // #5 Multi-Page TIFF & Multi-Size ICO
        val multiTiff = PhotoUltimateV18Engine.buildSyntheticMultiPageTiff(listOf(solidRed, solidBlue))
        val unpackedTiff = PhotoUltimateV18Engine.unpackMultiPageTiff(multiTiff).getOrThrow()
        assertEquals(2, unpackedTiff.frames.size)
        assertEquals(220, unpackedTiff.frames[0].rgba[0].toInt() and 0xFF)
        assertEquals(230, unpackedTiff.frames[1].rgba[2].toInt() and 0xFF)

        val icoBytes = PhotoUltimateV18Engine.packMultiSizeIco(solidRed, listOf(16, 32, 64, 128)).getOrThrow()
        val unpackedIco = PhotoUltimateV18Engine.unpackIcoOrCur(icoBytes).getOrThrow()
        assertEquals(4, unpackedIco.frames.size)
        assertEquals(16, unpackedIco.frames[0].width)
        assertEquals(128, unpackedIco.frames[3].width)

        // #6 Lossless Rotate, Privacy Strip & Timestamp Edit across PNG, WebP, TIFF, HEIC
        val pngBytes = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(solidRed.rgba, 8, 8)
        val pngTs = PhotoUltimateV18Engine.losslessEditCaptureTimestampV18(pngBytes, "2026:05:20 14:30:00").getOrThrow()
        assertEquals(LosslessImageContainer.PNG, pngTs.container)
        assertTrue(String(pngTs.bytes, StandardCharsets.ISO_8859_1).contains("eXIf"))
        val pngClean = PhotoUltimateV18Engine.losslessStripPrivacyMetadataV18(pngTs.bytes).getOrThrow()
        assertFalse(String(pngClean.bytes, StandardCharsets.ISO_8859_1).contains("eXIf"))

        val tiffRot = PhotoUltimateV18Engine.losslessRotateImageV18(multiTiff, 1).getOrThrow()
        assertEquals(LosslessImageContainer.TIFF, tiffRot.container)
        val tiffTs = PhotoUltimateV18Engine.losslessEditCaptureTimestampV18(multiTiff, "2026:06:01 09:00:00").getOrThrow()
        assertTrue(String(tiffTs.bytes, StandardCharsets.ISO_8859_1).contains("2026:06:01 09:00:00"))

        val fakeWebp = ByteArrayOutputStream().apply {
            write("RIFF".toByteArray()); write(byteArrayOf(16, 0, 0, 0)); write("WEBP".toByteArray())
            write("VP8 ".toByteArray()); write(byteArrayOf(4, 0, 0, 0)); write(byteArrayOf(1, 2, 3, 4))
        }.toByteArray()
        val webpTs = PhotoUltimateV18Engine.losslessEditCaptureTimestampV18(fakeWebp, "2026:07:08 10:11:12").getOrThrow()
        assertTrue(String(webpTs.bytes, StandardCharsets.ISO_8859_1).contains("EXIF"))
        val webpClean = PhotoUltimateV18Engine.losslessStripPrivacyMetadataV18(webpTs.bytes).getOrThrow()
        assertFalse(String(webpClean.bytes, StandardCharsets.ISO_8859_1).contains("EXIF"))

        val fakeHeic = ByteArrayOutputStream().apply {
            write(byteArrayOf(0, 0, 0, 16)); write("ftyp".toByteArray()); write("heic".toByteArray()); write(ByteArray(4))
        }.toByteArray()
        val heicRot = PhotoUltimateV18Engine.losslessRotateImageV18(fakeHeic, 1).getOrThrow()
        assertTrue(String(heicRot.bytes, StandardCharsets.ISO_8859_1).contains("irot"))

        // #7 32-bit Float HDR PSD/PSB & OpenEXR PXR24 / B44 / B44A / DWAA
        val psd32 = PhotoUltimateV18Engine.buildSyntheticPsd32Float(4, 4, 2.0f, 0.5f, 0.1f, isPsb = true, compression = 3)
        val decodedPsd32 = PhotoUltimateV18Engine.decodePsdOrPsb32FloatHdr(psd32, 0f).getOrThrow()
        assertEquals(4, decodedPsd32.width)
        assertTrue((decodedPsd32.rgba[0].toInt() and 0xFF) > (decodedPsd32.rgba[2].toInt() and 0xFF))

        for (comp in listOf(5, 6, 7, 8)) {
            val exr = PhotoUltimateV18Engine.buildSyntheticOpenExr(4, 4, comp, 1.8f, 0.4f, 0.1f)
            val decExr = PhotoUltimateV18Engine.decodeOpenExrV18(exr).getOrThrow()
            assertEquals(4, decExr.width)
            assertTrue((decExr.rgba[0].toInt() and 0xFF) > (decExr.rgba[2].toInt() and 0xFF))
        }

        // #8 Extended Archive: Zstd frame, TAR, TAR.GZ & BCJ x86
        val zstdRaw = PhotoUltimateV18Engine.buildZstdRawFrame("Hello Zstd Archive!".toByteArray())
        assertEquals("Hello Zstd Archive!", String(PhotoUltimateV18Engine.decodeZstdStream(zstdRaw)))
        val tarGz = PhotoUltimateV18Engine.buildSyntheticTarGzArchive(mapOf("ch1/p01.png" to pngBytes))
        val tarInsp = PhotoUltimateV17Engine.inspectUniversalArchive(tarGz, "comic.tar.gz").getOrThrow()
        assertEquals(1, tarInsp.entries.size)
        val tarExt = PhotoUltimateV18Engine.extractExtendedArchiveEntries(tarGz, "comic.tar.gz").getOrThrow()
        assertArrayEquals(pngBytes, tarExt["ch1/p01.png"])

        // #9 Custom N×M (1..12) Grid Slicer & Smart Seam-Aware Long-Image Cutter
        val tallW = 40; val tallH = 140
        val tallRgba = ByteArray(tallW * tallH * 4) { i -> if (i % 4 == 3) 255.toByte() else 250.toByte() }
        // Draw noisy text lines everywhere except a clean white gap at row 55..58
        for (y in 0 until tallH) {
            if (y in 54..58) continue
            for (x in 0 until tallW) {
                val dark = if ((x + y) % 2 == 0) 20 else 230
                val o = (y * tallW + x) * 4
                tallRgba[o] = dark.toByte(); tallRgba[o + 1] = dark.toByte(); tallRgba[o + 2] = dark.toByte()
            }
        }
        val customTiles = PhotoUltimateV18Engine.sliceCustomGridV18(tallRgba, tallW, tallH, rows = 4, cols = 1, cornerRadiusPx = 6, paddingPx = 4)
        assertEquals(4, customTiles.size)
        val smartPages = PhotoUltimateV18Engine.sliceLongImageSmartPagesV18(tallRgba, tallW, tallH, LongImageAspectPreset.PORTRAIT_3_4)
        assertTrue(smartPages.size >= 2)
        // First seam cut should snap cleanly into the blank whitespace gap 54..58!
        assertTrue(smartPages[0].endY in 53..59)

        // #10 CAD Layer Visibility, Multi-Layout Tabs & Lossless Vector SVG / PDF Export
        val dxfMultiLayout = """
            0
            LAYER
            2
            WALLS
            62
            1
            0
            LAYER
            2
            NOTES
            62
            3
            0
            LINE
            8
            WALLS
            410
            Model
            10
            0.0
            20
            0.0
            11
            100.0
            21
            0.0
            0
            CIRCLE
            8
            NOTES
            67
            1
            410
            Layout1
            10
            50.0
            20
            50.0
            40
            20.0
            0
            EOF
        """.trimIndent().toByteArray()
        val cadDoc = PhotoUltimateV18Engine.parseCadDocumentV18(dxfMultiLayout).getOrThrow()
        assertTrue(cadDoc.layouts.contains("Model") && cadDoc.layouts.contains("Layout1"))
        assertTrue(cadDoc.layers.any { it.name == "WALLS" } && cadDoc.layers.any { it.name == "NOTES" })
        val svgModel = PhotoUltimateV18Engine.exportCadToVectorSvgV18(cadDoc, "Model", setOf("WALLS"))
        assertTrue(svgModel.contains("<line") && !svgModel.contains("<circle"))
        val vecPdf = PhotoUltimateV18Engine.exportCadToVectorPdfV18(cadDoc, "Layout1", setOf("NOTES"))
        assertTrue(String(vecPdf, StandardCharsets.ISO_8859_1).startsWith("%PDF-1.4"))
    }

    // ========================================================================
    // #17, #18, #19, #21 Cloud Vault, Cloud Connectors & Universal Audio Parity
    // ========================================================================

    @Test
    fun testCloudVaultV18CloudConnectorsAndUniversalAudioTagsDsp() {
        // #17 Expanded Cloud Vault Whitelist
        for (ext in listOf("7z", "rar", "psd", "psb", "dwg", "dxf", "heic", "avif", "exr", "cr3", "ofd", "wps", "epub", "opus", "mkv")) {
            assertTrue("Expected allowed ext: $ext", CloudVaultV17Client.isVaultFileExtensionAllowed("sample.$ext"))
            assertTrue(ext in VAULT_ALLOWED_EXT_MIMES_V18)
        }

        // #19 Collection Share JSON parsers
        val colInfo = CloudVaultV17Client.parseCollectionShareInfoJson(
            JSONObject("""{"shareId":"col_abc123","shareUrl":"https://fwpt.cn/pinshot-vault.html?collection=col_abc123","title":"合同合集","folderPath":"/Contracts","hasPassword":true,"itemCount":4}""")
        )
        assertEquals("col_abc123", colInfo.shareId)
        assertTrue(colInfo.hasPassword)
        assertEquals(4, colInfo.itemCount)

        // #18 New Cloud Connectors & Parsers (Quark / Tianyi / 115 / Google Drive / Dropbox)
        assertEquals(MediaSourceKind.TIANYI_CLOUD, MediaSourceKind.fromWireOrName("tianyi"))
        assertEquals(MediaSourceKind.DRIVE_115, MediaSourceKind.fromWireOrName("115"))
        assertEquals(MediaSourceKind.GOOGLE_DRIVE, MediaSourceKind.fromWireOrName("google_drive"))
        assertEquals(MediaSourceKind.DROPBOX, MediaSourceKind.fromWireOrName("dropbox"))
        assertEquals(CloudOAuthProvider.GOOGLE_DRIVE, CloudOAuthProvider.fromKind(MediaSourceKind.GOOGLE_DRIVE))
        assertEquals(CloudOAuthProvider.DROPBOX, CloudOAuthProvider.fromKind(MediaSourceKind.DROPBOX))

        val gdItems = CloudOAuthPkceEngine.parseGoogleDriveFileListJson(
            """{"files":[{"id":"gd1","name":"Spec.pdf","mimeType":"application/pdf","size":"4096"}]}""",
            "src_gd", "/"
        ).getOrThrow()
        assertEquals(1, gdItems.size)
        assertEquals("Spec.pdf", gdItems[0].name)

        val dbxItems = CloudOAuthPkceEngine.parseDropboxFileListJson(
            """{"entries":[{".tag":"file","id":"id:1","name":"Notes.docx","path_display":"/Notes.docx","size":2048}]}""",
            "src_dbx", "/"
        ).getOrThrow()
        assertEquals(1, dbxItems.size)
        assertEquals("Notes.docx", dbxItems[0].name)

        // #21 Universal 32-bit Float WAV Vocal Isolation
        val frames = 1024
        val floatWav = ByteArrayOutputStream().apply {
            val dataLen = frames * 2 * 4
            write("RIFF".toByteArray()); write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(36 + dataLen).array())
            write("WAVE".toByteArray()); write("fmt ".toByteArray())
            write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(16).array())
            write(ByteBuffer.allocate(2).order(ByteOrder.LITTLE_ENDIAN).putShort(3).array()) // IEEE Float
            write(ByteBuffer.allocate(2).order(ByteOrder.LITTLE_ENDIAN).putShort(2).array()) // Stereo
            write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(44100).array())
            write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(44100 * 8).array())
            write(ByteBuffer.allocate(2).order(ByteOrder.LITTLE_ENDIAN).putShort(8).array())
            write(ByteBuffer.allocate(2).order(ByteOrder.LITTLE_ENDIAN).putShort(32).array())
            write("data".toByteArray()); write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(dataLen).array())
            val bb = ByteBuffer.allocate(dataLen).order(ByteOrder.LITTLE_ENDIAN)
            for (i in 0 until frames) {
                val vocal = (sin(2.0 * Math.PI * 1000.0 * i / 44100.0) * 0.6).toFloat()
                bb.putFloat(vocal); bb.putFloat(vocal)
            }
            write(bb.array())
        }.toByteArray()
        val decodedWav = VocalIsolationDspEngine.decodeUniversalWav(floatWav).getOrThrow()
        assertTrue(decodedWav.isFloat)
        assertEquals(32, decodedWav.bitsPerSample)
        val karaokeWav = VocalIsolationDspEngine.isolateVocalsFromWavBytes(floatWav, VocalIsolationMode.KARAOKE_ACCOMPANIMENT, 0.95f).getOrThrow()
        val decOut = VocalIsolationDspEngine.decodeUniversalWav(karaokeWav).getOrThrow()
        val inPeak = decodedWav.stereoPcm16.maxOf { abs(it.toInt()) }
        val outPeak = decOut.stereoPcm16.maxOf { abs(it.toInt()) }
        assertTrue("Center vocal should be strongly attenuated ($outPeak < $inPeak)", outPeak < inPeak / 2)

        // #21 Offline Audio Tag + Embedded LRC Lyrics Writer for .wav, .ogg, .opus, .ape, .wv
        val tagsIn = AudioMetadataTags("WAV", "夜曲", "瞬贴乐队", "星海专辑", "2026", "[00:01.00]第一句同步歌词")
        val taggedWav = AudioMetadataTagEditor.writeTags(karaokeWav, tagsIn, "song.wav").getOrThrow()
        val readWav = AudioMetadataTagEditor.readTags(taggedWav, "song.wav").getOrThrow()
        assertEquals("夜曲", readWav.title)
        assertEquals("[00:01.00]第一句同步歌词", readWav.lyrics)

        val opusStub = ByteArrayOutputStream().apply {
            val body = "OpusTags".toByteArray() + byteArrayOf(4, 0, 0, 0) + "test".toByteArray() + byteArrayOf(0, 0, 0, 0)
            write("OggS".toByteArray()); write(ByteArray(22)); write(1); write(body.size); write(body)
        }.toByteArray()
        val taggedOpus = AudioMetadataTagEditor.writeTags(opusStub, tagsIn.copy(format = "OPUS"), "track.opus").getOrThrow()
        val readOpus = AudioMetadataTagEditor.readTags(taggedOpus, "track.opus").getOrThrow()
        assertEquals("OPUS", readOpus.format)
        assertEquals("瞬贴乐队", readOpus.artist)
        assertEquals("[00:01.00]第一句同步歌词", readOpus.lyrics)

        val apeStub = "MAC ".toByteArray() + ByteArray(64)
        val taggedApe = AudioMetadataTagEditor.writeTags(apeStub, tagsIn.copy(format = "APE"), "lossless.ape").getOrThrow()
        val readApe = AudioMetadataTagEditor.readTags(taggedApe, "lossless.ape").getOrThrow()
        assertEquals("APE", readApe.format)
        assertEquals("星海专辑", readApe.album)
        assertEquals("[00:01.00]第一句同步歌词", readApe.lyrics)

        val wvStub = "wvpk".toByteArray() + ByteArray(64)
        val taggedWv = AudioMetadataTagEditor.writeTags(wvStub, tagsIn.copy(format = "WV"), "master.wv").getOrThrow()
        val readWv = AudioMetadataTagEditor.readTags(taggedWv, "master.wv").getOrThrow()
        assertEquals("WV", readWv.format)
        assertEquals("夜曲", readWv.title)
    }
}
