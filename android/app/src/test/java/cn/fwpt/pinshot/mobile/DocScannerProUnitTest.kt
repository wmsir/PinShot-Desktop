package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.CloudDriveOpenApiParser
import cn.fwpt.pinshot.mobile.core.DEFAULT_CLOUD_DRIVE_QUICK_PRESETS
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityTracker
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.NormPoint
import cn.fwpt.pinshot.mobile.core.OcrLineBox
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.PdfPageInput
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.PdfSecurityEngine
import cn.fwpt.pinshot.mobile.core.PptxLayoutMode
import cn.fwpt.pinshot.mobile.core.RecognizedTable
import cn.fwpt.pinshot.mobile.core.ScanEnhanceFilter
import cn.fwpt.pinshot.mobile.core.ScanQuad
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream
import javax.xml.parsers.DocumentBuilderFactory

class DocScannerProUnitTest {

    private fun makeRgba(width: Int, height: Int, r: Int, g: Int, b: Int, a: Int = 255): ByteArray {
        val out = ByteArray(width * height * 4)
        var i = 0
        while (i < out.size) {
            out[i++] = r.toByte()
            out[i++] = g.toByte()
            out[i++] = b.toByte()
            out[i++] = a.toByte()
        }
        return out
    }

    private fun fillRect(
        rgba: ByteArray,
        width: Int,
        x0: Int,
        y0: Int,
        x1: Int,
        y1: Int,
        r: Int,
        g: Int,
        b: Int
    ) {
        for (y in y0 until y1) {
            for (x in x0 until x1) {
                val o = (y * width + x) * 4
                rgba[o] = r.toByte()
                rgba[o + 1] = g.toByte()
                rgba[o + 2] = b.toByte()
                rgba[o + 3] = 255.toByte()
            }
        }
    }

    private fun readZipEntries(zipBytes: ByteArray): Map<String, ByteArray> {
        val map = LinkedHashMap<String, ByteArray>()
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                map[entry.name] = zis.readBytes()
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
        return map
    }

    @Test
    fun eraseBlueRedInkAndEraseHandwritingPreserveBlackPrint() {
        val w = 64
        val h = 64
        val rgba = makeRgba(w, h, 238, 236, 230)
        // Printed black text block
        fillRect(rgba, w, 6, 8, 16, 18, 22, 22, 22)
        // Blue pen stroke
        fillRect(rgba, w, 22, 8, 32, 18, 25, 68, 218)
        // Red grading ink
        fillRect(rgba, w, 38, 8, 48, 18, 222, 36, 42)
        // Light/medium gray pencil mark
        fillRect(rgba, w, 22, 28, 32, 38, 166, 166, 166)

        val blackOff = (12 * w + 10) * 4
        val blueOff = (12 * w + 26) * 4
        val redOff = (12 * w + 42) * 4
        val pencilOff = (32 * w + 26) * 4

        val blueRedOut = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            rgba, w, h, ScanEnhanceFilter.ERASE_BLUE_RED_INK
        )
        assertTrue((blueRedOut[blueOff].toInt() and 0xFF) >= 245)
        assertTrue((blueRedOut[blueOff + 1].toInt() and 0xFF) >= 245)
        assertTrue((blueRedOut[blueOff + 2].toInt() and 0xFF) >= 245)
        assertTrue((blueRedOut[redOff].toInt() and 0xFF) >= 245)
        assertTrue("Printed text must remain dark", (blueRedOut[blackOff].toInt() and 0xFF) < 55)

        val fullEraseOut = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            rgba, w, h, ScanEnhanceFilter.ERASE_HANDWRITING
        )
        assertTrue((fullEraseOut[blueOff].toInt() and 0xFF) >= 245)
        assertTrue((fullEraseOut[redOff].toInt() and 0xFF) >= 245)
        assertTrue("Gray pencil mark must become white", (fullEraseOut[pencilOff].toInt() and 0xFF) >= 245)
        assertTrue("Printed text must remain dark", (fullEraseOut[blackOff].toInt() and 0xFF) < 55)
    }

    @Test
    fun liveEdgeStabilityTrackerLocksAfterThreeSteadyFrames() {
        val tracker = LiveEdgeStabilityTracker(requiredSteadyFrames = 3)
        val q1 = ScanQuad(
            tl = NormPoint(0.15f, 0.12f),
            tr = NormPoint(0.85f, 0.13f),
            br = NormPoint(0.86f, 0.88f),
            bl = NormPoint(0.14f, 0.87f)
        )
        val q2 = ScanQuad(
            tl = NormPoint(0.154f, 0.122f),
            tr = NormPoint(0.848f, 0.131f),
            br = NormPoint(0.858f, 0.879f),
            bl = NormPoint(0.142f, 0.868f)
        )
        val q3 = ScanQuad(
            tl = NormPoint(0.152f, 0.121f),
            tr = NormPoint(0.849f, 0.130f),
            br = NormPoint(0.859f, 0.880f),
            bl = NormPoint(0.141f, 0.869f)
        )

        val iou = LiveEdgeStabilityTracker.quadIoU(q1, q2)
        assertTrue("Nearby quads should have high IoU (got $iou)", iou > 0.95f)

        val s1 = tracker.update(q1, true)
        assertTrue(s1.isDocumentDetected)
        assertEquals(1, s1.steadyFrameCount)
        assertFalse(s1.shouldAutoCapture)

        val s2 = tracker.update(q2, true)
        assertEquals(2, s2.steadyFrameCount)
        assertFalse(s2.shouldAutoCapture)

        val s3 = tracker.update(q3, true)
        assertEquals(3, s3.steadyFrameCount)
        assertTrue("Should trigger auto-shutter on 3rd steady frame", s3.shouldAutoCapture)
        assertTrue(s3.stabilityScore > 0.90f)

        // Large jump resets steady streak
        val shifted = ScanQuad(
            tl = NormPoint(0.35f, 0.35f),
            tr = NormPoint(0.95f, 0.35f),
            br = NormPoint(0.95f, 0.95f),
            bl = NormPoint(0.35f, 0.95f)
        )
        val sReset = tracker.update(shifted, true)
        assertEquals(1, sReset.steadyFrameCount)
        assertFalse(sReset.shouldAutoCapture)

        // Invalid document clears state completely
        val sInvalid = tracker.update(ScanQuad.FULL, false)
        assertFalse(sInvalid.isDocumentDetected)
        assertEquals(0, sInvalid.steadyFrameCount)
    }

    @Test
    fun buildPptxGeneratesValidOpenPresentationArchive() {
        val fakeJpeg = byteArrayOf(
            0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(),
            0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0xFF.toByte(), 0xD9.toByte()
        )
        val pptxBytes = OfficeOpenXmlExporter.buildPptx(
            title = "项目汇报 <2026> & 扫描件",
            slideJpegs = listOf(
                Triple(fakeJpeg, 1600, 900),
                Triple(fakeJpeg, 1200, 1600)
            )
        )
        assertEquals(0x50.toByte(), pptxBytes[0])
        assertEquals(0x4B.toByte(), pptxBytes[1])
        assertEquals(0x03.toByte(), pptxBytes[2])
        assertEquals(0x04.toByte(), pptxBytes[3])

        val entries = readZipEntries(pptxBytes)
        assertTrue(entries.containsKey("[Content_Types].xml"))
        assertTrue(entries.containsKey("_rels/.rels"))
        assertTrue(entries.containsKey("ppt/presentation.xml"))
        assertTrue(entries.containsKey("ppt/_rels/presentation.xml.rels"))
        assertTrue(entries.containsKey("ppt/slides/slide1.xml"))
        assertTrue(entries.containsKey("ppt/slides/slide2.xml"))
        assertTrue(entries.containsKey("ppt/slides/_rels/slide1.xml.rels"))
        assertTrue(entries.containsKey("ppt/media/image1.jpg"))
        assertTrue(entries.containsKey("ppt/media/image2.jpg"))

        val coreXml = String(entries["docProps/core.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(coreXml.contains("项目汇报 &lt;2026&gt; &amp; 扫描件"))

        val dbf = DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }
        for ((name, bytes) in entries) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                val doc = dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes))
                assertNotNull("Failed to parse PPTX XML $name", doc.documentElement)
            }
        }
    }

    @Test
    fun encryptedPdfContainsEncryptDictionaryAndUnlocksWithValidPassword() {
        val fakeJpeg = byteArrayOf(
            0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(),
            0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01,
            0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
            0xFF.toByte(), 0xD9.toByte()
        )
        val page = PdfPageInput(widthPx = 800, heightPx = 600, jpegBytes = fakeJpeg)
        val encrypted = PdfSecurityEngine.buildEncryptedPdfFromJpegs(
            pages = listOf(page),
            userPassword = "Secret#2026",
            mode = PdfPageSizeMode.A4_PORTRAIT
        ).getOrThrow()

        val pdfText = String(encrypted, StandardCharsets.ISO_8859_1)
        assertTrue(pdfText.startsWith("%PDF-1.4\n"))
        assertTrue(pdfText.contains("/Encrypt"))
        assertTrue(pdfText.contains("/Filter /Standard /V 2 /R 3 /Length 128"))
        assertTrue(pdfText.contains("/O <"))
        assertTrue(pdfText.contains("/U <"))
        assertTrue(pdfText.endsWith("%%EOF\n"))

        assertTrue(PdfSecurityEngine.verifyPdfUserPassword(encrypted, "Secret#2026"))
        assertFalse(PdfSecurityEngine.verifyPdfUserPassword(encrypted, "WrongPass"))

        val unlocked = PdfSecurityEngine.decryptStandardPdf14Streams(encrypted, "Secret#2026").getOrThrow()
        val unlockedText = String(unlocked, StandardCharsets.ISO_8859_1)
        assertTrue(unlockedText.startsWith("%PDF-1.4\n"))
        assertFalse("Unlocked PDF should not contain /Encrypt", unlockedText.contains("/Encrypt"))
        assertTrue(unlockedText.contains("/Filter /DCTDecode"))

        val failedUnlock = PdfSecurityEngine.decryptStandardPdf14Streams(encrypted, "WrongPass")
        assertTrue(failedUnlock.isFailure)
    }

    @Test
    fun editablePptxEmitsNativeTextBoxesInOverlayAndTextOnlyModes() {
        val fakeJpeg = byteArrayOf(
            0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(),
            0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0xFF.toByte(), 0xD9.toByte()
        )
        val slide1PixelBoxes = listOf(
            OcrLineBox("2026 Q4 业务汇报 <机密> & 总结", 120f, 80f, 1280f, 160f),
            OcrLineBox("第一项：移动端扫描与表格还原", 120f, 240f, 1100f, 310f)
        )
        val slide2NormalizedBoxes = listOf(
            OcrLineBox("Normalized Box Title", 0.10f, 0.12f, 0.85f, 0.22f)
        )

        val dbf = DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }

        // 1. EDITABLE_OVERLAY keeps background image AND overlays positioned <p:sp> TextBoxes
        val overlayBytes = OfficeOpenXmlExporter.buildPptx(
            title = "可编辑演示文稿",
            slideJpegs = listOf(
                Triple(fakeJpeg, 1600, 900),
                Triple(fakeJpeg, 1600, 900)
            ),
            pageOcrBoxes = listOf(slide1PixelBoxes, slide2NormalizedBoxes),
            layoutMode = PptxLayoutMode.EDITABLE_OVERLAY
        )
        val overlayEntries = readZipEntries(overlayBytes)
        assertTrue(overlayEntries.containsKey("ppt/media/image1.jpg"))
        assertTrue(overlayEntries.containsKey("ppt/media/image2.jpg"))

        val s1Xml = String(overlayEntries["ppt/slides/slide1.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(s1Xml.contains("<p:pic>"))
        assertTrue(s1Xml.contains("<p:sp>"))
        assertTrue(s1Xml.contains("""<p:cNvSpPr txBox="1"/>"""))
        assertTrue(s1Xml.contains("<p:txBody>"))
        assertTrue(s1Xml.contains("2026 Q4 业务汇报 &lt;机密&gt; &amp; 总结"))
        assertTrue(s1Xml.contains("第一项：移动端扫描与表格还原"))
        assertTrue(s1Xml.contains("""<a:alpha val="90000"/>"""))

        // Verify EMU vertical ordering (second textbox y > first textbox y)
        val yMatches = Regex("""<p:sp>[\s\S]*?<a:off x="(\d+)" y="(\d+)"/>""").findAll(s1Xml).toList()
        assertEquals(2, yMatches.size)
        val y0 = yMatches[0].groupValues[2].toLong()
        val y1 = yMatches[1].groupValues[2].toLong()
        assertTrue("Expected second box below first ($y0 vs $y1)", y1 > y0)
        assertTrue("Expected y within slide bounds", y1 < 6_858_000L)

        val s2Xml = String(overlayEntries["ppt/slides/slide2.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(s2Xml.contains("Normalized Box Title"))
        assertTrue(s2Xml.contains("""<p:cNvSpPr txBox="1"/>"""))

        for ((name, bytes) in overlayEntries) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                assertNotNull("Malformed overlay PPTX XML $name", dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes)))
            }
        }

        // 2. EDITABLE_TEXT_ONLY omits images and emits clean <a:noFill/> TextBoxes (including empty-slide notice)
        val textOnlyBytes = OfficeOpenXmlExporter.buildPptx(
            title = "纯文本演示",
            slideJpegs = listOf(
                Triple(ByteArray(0), 1600, 900),
                Triple(ByteArray(0), 1600, 900)
            ),
            pageOcrBoxes = listOf(slide1PixelBoxes, emptyList()),
            layoutMode = PptxLayoutMode.EDITABLE_TEXT_ONLY
        )
        val textOnlyEntries = readZipEntries(textOnlyBytes)
        assertFalse(textOnlyEntries.containsKey("ppt/media/image1.jpg"))
        val t1Xml = String(textOnlyEntries["ppt/slides/slide1.xml"]!!, StandardCharsets.UTF_8)
        assertFalse(t1Xml.contains("<p:pic>"))
        assertTrue(t1Xml.contains("<p:sp>"))
        assertTrue(t1Xml.contains("<a:noFill/>"))
        val t1Rels = String(textOnlyEntries["ppt/slides/_rels/slide1.xml.rels"]!!, StandardCharsets.UTF_8)
        assertFalse(t1Rels.contains("rIdImg1"))
        val t2Xml = String(textOnlyEntries["ppt/slides/slide2.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(t2Xml.contains("未检测到可编辑文字"))

        for ((name, bytes) in textOnlyEntries) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                assertNotNull("Malformed text-only PPTX XML $name", dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes)))
            }
        }

        // 3. IMAGE_ONLY suppresses <p:sp> TextBoxes even when OCR boxes are passed
        val imageOnlyBytes = OfficeOpenXmlExporter.buildPptx(
            title = "纯图演示",
            slideJpegs = listOf(Triple(fakeJpeg, 1600, 900)),
            pageOcrBoxes = listOf(slide1PixelBoxes),
            layoutMode = PptxLayoutMode.IMAGE_ONLY
        )
        val imageOnlyEntries = readZipEntries(imageOnlyBytes)
        val i1Xml = String(imageOnlyEntries["ppt/slides/slide1.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(i1Xml.contains("<p:pic>"))
        assertFalse(i1Xml.contains("<p:sp>"))
    }

    @Test
    fun nativeDocxTablesAndIncludeImagesToggleProduceValidWordArchive() {
        val fakeJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte())
        val table = RecognizedTable(
            rows = listOf(
                listOf("费用科目", "数量", "含税金额"),
                listOf("办公耗材 & 纸张", "12", "360.00"),
                listOf("快递费", "3", "45.00")
            ),
            columnCount = 3
        )

        val docxNoImg = OfficeOpenXmlExporter.buildDocx(
            title = "月度报销明细",
            paragraphs = listOf("# 一、汇总说明", "--- 第 1 页 ---", "全部发票已核验完毕。"),
            tables = listOf(table),
            embeddedPageJpegs = listOf(Triple(fakeJpeg, 1200, 1600)),
            includeImages = false
        )
        val entriesNoImg = readZipEntries(docxNoImg)
        assertFalse("includeImages=false must omit media/image1.jpg", entriesNoImg.containsKey("word/media/image1.jpg"))
        val docXml = String(entriesNoImg["word/document.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(docXml.contains("<w:tbl>"))
        assertTrue(docXml.contains("<w:tblGrid>"))
        assertTrue(docXml.contains("<w:tblCellMar>"))
        assertTrue(docXml.contains("<w:tblHeader/>"))
        assertTrue(docXml.contains("""w:fill="EFF6FF""""))
        assertTrue(docXml.contains("办公耗材 &amp; 纸张"))
        assertTrue(docXml.contains("一、汇总说明"))
        assertFalse(docXml.contains("<w:drawing>"))

        val docxWithImg = OfficeOpenXmlExporter.buildDocx(
            title = "月度报销明细",
            paragraphs = listOf("附原图"),
            tables = listOf(table),
            embeddedPageJpegs = listOf(Triple(fakeJpeg, 1200, 1600)),
            includeImages = true
        )
        val entriesWithImg = readZipEntries(docxWithImg)
        assertTrue(entriesWithImg.containsKey("word/media/image1.jpg"))
        val docWithImgXml = String(entriesWithImg["word/document.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(docWithImgXml.contains("<w:drawing>"))
        assertTrue(docWithImgXml.contains("""r:embed="rIdImg1""""))

        val dbf = DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }
        for ((name, bytes) in entriesNoImg) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                assertNotNull("Malformed DOCX XML $name", dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes)))
            }
        }
    }

    @Test
    fun aliyunAndBaiduOpenApiJsonParsersAndCloudPresetsWork() {
        // Endpoint classification
        assertTrue(CloudDriveOpenApiParser.isAliyunOpenApiEndpoint("https://openapi.alipan.com"))
        assertTrue(CloudDriveOpenApiParser.isAliyunOpenApiEndpoint(""))
        assertFalse(CloudDriveOpenApiParser.isAliyunOpenApiEndpoint("http://192.168.1.10:8080/dav"))
        assertTrue(CloudDriveOpenApiParser.isBaiduOpenApiEndpoint("https://pan.baidu.com"))
        assertTrue(CloudDriveOpenApiParser.isBaiduOpenApiEndpoint(""))
        assertFalse(CloudDriveOpenApiParser.isBaiduOpenApiEndpoint("http://192.168.1.10:5244/dav"))

        // Aliyun Drive Info
        val driveInfo = CloudDriveOpenApiParser.parseAliyunDriveInfoJson(
            """{"user_id":"u_100","default_drive_id":"111","resource_drive_id":"222","backup_drive_id":"333"}"""
        ).getOrThrow()
        assertEquals("222", driveInfo.preferredDriveId)
        val aliErr = CloudDriveOpenApiParser.parseAliyunDriveInfoJson(
            """{"code":"AccessTokenInvalid","message":"token expired"}"""
        )
        assertTrue(aliErr.isFailure)

        // Aliyun File List
        val aliListJson = """
            {
              "items": [
                {"file_id":"f_pdf","name":"合同扫描.pdf","type":"file","size":40960,"updated_at":"2026-12-25T08:30:00Z","mime_type":"application/pdf","file_extension":"pdf"},
                {"file_id":"d_inv","name":"发票归档","type":"folder","updated_at":"2026-12-24T12:00:00Z"}
              ],
              "next_marker": "cursor_2"
            }
        """.trimIndent()
        val aliPage = CloudDriveOpenApiParser.parseAliyunFileListJson(aliListJson, "src_ali", "/文档").getOrThrow()
        assertEquals("cursor_2", aliPage.nextCursor)
        assertEquals(2, aliPage.items.size)
        assertTrue("Folders must sort before files", aliPage.items[0].isDirectory)
        assertEquals("d_inv", aliPage.items[0].providerFileId)
        assertEquals("/文档/发票归档", aliPage.items[0].remotePath)
        assertEquals("f_pdf", aliPage.items[1].providerFileId)
        assertEquals("pdf", aliPage.items[1].extension)
        assertEquals(40960L, aliPage.items[1].sizeBytes)
        assertTrue(aliPage.items[1].modifiedMs > 0L)

        // Aliyun Download & Upload create session
        val aliDlUrl = CloudDriveOpenApiParser.parseAliyunDownloadUrlJson(
            """{"url":"https://cn-beijing-data.aliyundrive.net/dl?sig=ok","method":"GET"}"""
        ).getOrThrow()
        assertTrue(aliDlUrl.startsWith("https://"))

        val aliUpload = CloudDriveOpenApiParser.parseAliyunCreateUploadJson(
            """{"file_id":"new_f1","upload_id":"up_1","rapid_upload":false,"part_info_list":[{"part_number":1,"upload_url":"https://oss.alipan.com/part1"}]}"""
        ).getOrThrow()
        assertEquals("new_f1", aliUpload.fileId)
        assertEquals("up_1", aliUpload.uploadId)
        assertFalse(aliUpload.rapidUpload)
        assertEquals(1, aliUpload.parts.size)

        val aliRapid = CloudDriveOpenApiParser.parseAliyunCreateUploadJson(
            """{"file_id":"rapid_f2","rapid_upload":true}"""
        ).getOrThrow()
        assertTrue(aliRapid.rapidUpload)

        // Baidu Netdisk File List
        val baiduListJson = """
            {
              "errno": 0,
              "list": [
                {"fs_id": 9876543210, "path": "/apps/PinShot/报销单.xlsx", "server_filename": "报销单.xlsx", "size": 12345, "isdir": 0, "server_mtime": 1735120000},
                {"fs_id": 1234567890, "path": "/apps/PinShot/2026合同", "server_filename": "2026合同", "size": 0, "isdir": 1, "server_mtime": 1735110000}
              ]
            }
        """.trimIndent()
        val baiduItems = CloudDriveOpenApiParser.parseBaiduFileListJson(baiduListJson, "src_bd", "/apps/PinShot").getOrThrow()
        assertEquals(2, baiduItems.size)
        assertTrue(baiduItems[0].isDirectory)
        assertEquals("/2026合同", baiduItems[0].remotePath)
        assertEquals("1234567890", baiduItems[0].providerFileId)
        assertEquals("/报销单.xlsx", baiduItems[1].remotePath)
        assertEquals("xlsx", baiduItems[1].extension)
        assertEquals(1735120000L * 1000L, baiduItems[1].modifiedMs)

        // Baidu Error Handling
        val baiduErr = CloudDriveOpenApiParser.parseBaiduFileListJson("""{"errno":-6}""", "src_bd", "/")
        assertTrue(baiduErr.isFailure)
        assertTrue(baiduErr.exceptionOrNull()?.message?.contains("令牌") == true)

        // Baidu filemetas dlink, precreate, create, MD5 block list & SHA-1
        val dlink = CloudDriveOpenApiParser.parseBaiduFileMetasDownloadUrlJson(
            """{"errno":0,"list":[{"fs_id":9876543210,"dlink":"https://d.pcs.baidu.com/file/abc"}]}"""
        ).getOrThrow()
        assertEquals("https://d.pcs.baidu.com/file/abc", dlink)

        val pre = CloudDriveOpenApiParser.parseBaiduPrecreateJson(
            """{"errno":0,"return_type":1,"uploadid":"N1-abc","block_list":[0,1],"path":"/apps/PinShot/a.pdf"}"""
        ).getOrThrow()
        assertEquals("N1-abc", pre.uploadId)
        assertEquals(listOf(0, 1), pre.blockIndices)

        val createdPath = CloudDriveOpenApiParser.parseBaiduCreateResultJson(
            """{"errno":0,"fs_id":555,"path":"/apps/PinShot/a.pdf"}"""
        ).getOrThrow()
        assertEquals("/apps/PinShot/a.pdf", createdPath)

        val md5Blocks = CloudDriveOpenApiParser.computeBaiduBlockMd5List(ByteArray(3000), chunkSize = 1024)
        assertEquals(3, md5Blocks.size)
        assertEquals(32, md5Blocks[0].length)
        assertEquals(40, CloudDriveOpenApiParser.sha1HexUpper("PinShot".toByteArray(StandardCharsets.UTF_8)).length)

        // Backwards-compatible MediaSourceKind deserialization & presets
        assertEquals(MediaSourceKind.BAIDU_NETDISK, MediaSourceKind.fromWireOrName("BAIDU_NETDISK"))
        assertEquals(MediaSourceKind.BAIDU_NETDISK, MediaSourceKind.fromWireOrName("baidu_netdisk"))
        assertEquals(MediaSourceKind.QUARK_DRIVE, MediaSourceKind.fromWireOrName("QUARK_DRIVE"))
        assertEquals(MediaSourceKind.QUARK_DRIVE, MediaSourceKind.fromWireOrName("quark_drive"))
        assertEquals(MediaSourceKind.ALIYUN_DRIVE, MediaSourceKind.fromWireOrName("aliyun_drive"))
        assertEquals(MediaSourceKind.WEB_DAV, MediaSourceKind.fromWireOrName("unknown_legacy_kind"))
        assertTrue(MediaSourceClient.PRESETS.any { it.kind == MediaSourceKind.BAIDU_NETDISK })
        assertTrue(MediaSourceClient.PRESETS.any { it.kind == MediaSourceKind.QUARK_DRIVE })
        assertTrue(DEFAULT_CLOUD_DRIVE_QUICK_PRESETS.size >= 4)
    }

    @Test
    fun liveEdgeStabilityTrackerCooldownPreventsDoubleAutoCapture() {
        val tracker = LiveEdgeStabilityTracker(
            requiredSteadyFrames = 3,
            autoCaptureCooldownMs = 2000L
        )
        val docQuad = ScanQuad(
            tl = NormPoint(0.14f, 0.14f),
            tr = NormPoint(0.86f, 0.14f),
            br = NormPoint(0.86f, 0.86f),
            bl = NormPoint(0.14f, 0.86f)
        )

        assertFalse(tracker.update(docQuad, true, nowMs = 1000L).shouldAutoCapture)
        assertFalse(tracker.update(docQuad, true, nowMs = 1150L).shouldAutoCapture)
        val third = tracker.update(docQuad, true, nowMs = 1300L)
        assertTrue("3rd steady frame should trigger auto-capture", third.shouldAutoCapture)

        // Enter cooldown immediately after shutter fires
        tracker.markAutoCaptured(1300L)
        assertTrue(tracker.isInCooldown(1300L))
        assertEquals(1000L, tracker.cooldownRemainingMs(2300L))

        // Steady frames during cooldown must NOT double-fire, while keeping quad detected for UI overlay
        for (t in listOf(1450L, 1700L, 2100L, 2600L, 3299L)) {
            val st = tracker.update(docQuad, true, nowMs = t)
            assertTrue("Document quad stays visible during cooldown", st.isDocumentDetected)
            assertFalse("Must suppress auto-capture during cooldown at $t", st.shouldAutoCapture)
            assertEquals(0, st.steadyFrameCount)
        }

        // Briefly losing document during cooldown must NOT clear cooldown protection
        val lost = tracker.update(ScanQuad.FULL, false, nowMs = 2500L)
        assertFalse(lost.isDocumentDetected)
        assertTrue(tracker.isInCooldown(2800L))

        // After cooldown expires (>= 3300L), requires 3 fresh steady frames to arm again
        assertFalse(tracker.isInCooldown(3350L))
        assertEquals(0L, tracker.cooldownRemainingMs(3350L))
        val r1 = tracker.update(docQuad, true, nowMs = 3400L)
        assertEquals(1, r1.steadyFrameCount)
        assertFalse(r1.shouldAutoCapture)
        val r2 = tracker.update(docQuad, true, nowMs = 3550L)
        assertEquals(2, r2.steadyFrameCount)
        assertFalse(r2.shouldAutoCapture)
        val r3 = tracker.update(docQuad, true, nowMs = 3700L)
        assertEquals(3, r3.steadyFrameCount)
        assertTrue("Should re-arm cleanly after cooldown + 3 steady frames", r3.shouldAutoCapture)
    }
}
