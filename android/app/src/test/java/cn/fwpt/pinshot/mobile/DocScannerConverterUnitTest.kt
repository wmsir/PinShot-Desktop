package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.CloudDocFilter
import cn.fwpt.pinshot.mobile.core.CloudDriveDocItem
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.IdCardTemplate
import cn.fwpt.pinshot.mobile.core.NormPoint
import cn.fwpt.pinshot.mobile.core.OcrLineBox
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.RecognizedTable
import cn.fwpt.pinshot.mobile.core.ScanEnhanceFilter
import cn.fwpt.pinshot.mobile.core.ScanQuad
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.abs

class DocScannerConverterUnitTest {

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

    private fun setPixel(rgba: ByteArray, width: Int, x: Int, y: Int, r: Int, g: Int, b: Int, a: Int = 255) {
        val o = (y * width + x) * 4
        rgba[o] = r.toByte()
        rgba[o + 1] = g.toByte()
        rgba[o + 2] = b.toByte()
        rgba[o + 3] = a.toByte()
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
    fun homographySolverAndPerspectiveWarpRectifyTrapezoidAccurately() {
        val src = listOf(0.0 to 0.0, 100.0 to 0.0, 100.0 to 200.0, 0.0 to 200.0)
        val dst = listOf(10.0 to 20.0, 110.0 to 20.0, 110.0 to 220.0, 10.0 to 220.0)
        val h = DocScannerAlgorithms.solveHomography3x3(src, dst)
        assertNotNull(h)
        val hh = h!!
        // Verify translation mapping (x + 10, y + 20)
        val px = (hh[0] * 50.0 + hh[1] * 80.0 + hh[2]) / (hh[6] * 50.0 + hh[7] * 80.0 + hh[8])
        val py = (hh[3] * 50.0 + hh[4] * 80.0 + hh[5]) / (hh[6] * 50.0 + hh[7] * 80.0 + hh[8])
        assertTrue(abs(px - 60.0) < 1e-4)
        assertTrue(abs(py - 100.0) < 1e-4)

        // Degenerate collinear points return null
        val degenerate = listOf(0.0 to 0.0, 10.0 to 0.0, 20.0 to 0.0, 30.0 to 0.0)
        assertNull(DocScannerAlgorithms.solveHomography3x3(degenerate, dst))

        // Perspective warp extracts inner colored document region cleanly
        val w = 100
        val hImg = 100
        val img = makeRgba(w, hImg, 20, 20, 20)
        for (y in 20 until 80) {
            for (x in 20 until 80) {
                val red = if (x < 50) 240 else 40
                val blue = if (y < 50) 30 else 220
                setPixel(img, w, x, y, red, 120, blue)
            }
        }
        val quad = ScanQuad(
            tl = NormPoint(0.20f, 0.20f),
            tr = NormPoint(0.79f, 0.20f),
            br = NormPoint(0.79f, 0.79f),
            bl = NormPoint(0.20f, 0.79f)
        )
        val (outW, outH) = DocScannerAlgorithms.computeTargetDimensions(w, hImg, quad, maxEdge = 1800)
        assertTrue(outW in 55..65)
        assertTrue(outH in 55..65)

        val warped = DocScannerAlgorithms.perspectiveWarpRgba(img, w, hImg, quad, 40, 40)
        assertEquals(40 * 40 * 4, warped.size)
        // Top-left quadrant of warped output should be red=240, blue=30
        val tlOff = (6 * 40 + 6) * 4
        assertTrue((warped[tlOff].toInt() and 0xFF) > 200)
        assertTrue((warped[tlOff + 2].toInt() and 0xFF) < 60)
        // Bottom-right quadrant should be red=40, blue=220
        val brOff = (34 * 40 + 34) * 4
        assertTrue((warped[brOff].toInt() and 0xFF) < 70)
        assertTrue((warped[brOff + 2].toInt() and 0xFF) > 190)
    }

    @Test
    fun autoDetectDocumentQuadFindsPaperInsideDarkBackground() {
        val w = 120
        val h = 160
        val rgba = makeRgba(w, h, 24, 28, 36)
        // Draw bright white sheet from x=24..95, y=24..135
        for (y in 24..135) {
            for (x in 24..95) {
                setPixel(rgba, w, x, y, 245, 245, 242)
            }
        }
        val quad = DocScannerAlgorithms.detectDocumentQuadRgba(rgba, w, h)
        assertTrue("Expected tl.x near 0.20, got ${quad.tl.x}", abs(quad.tl.x - 0.20f) < 0.06f)
        assertTrue("Expected tl.y near 0.15, got ${quad.tl.y}", abs(quad.tl.y - 0.15f) < 0.06f)
        assertTrue("Expected br.x near 0.80, got ${quad.br.x}", abs(quad.br.x - 0.80f) < 0.06f)
        assertTrue("Expected br.y near 0.85, got ${quad.br.y}", abs(quad.br.y - 0.85f) < 0.06f)

        // Flat uniform frame degrades cleanly to ScanQuad.FULL
        val flat = makeRgba(64, 64, 180, 180, 180)
        assertEquals(ScanQuad.FULL, DocScannerAlgorithms.detectDocumentQuadRgba(flat, 64, 64))
    }

    @Test
    fun allEightScanEnhanceFiltersWorkIncludingHandwritingRemovalAndInvoiceRedKeep() {
        val w = 48
        val h = 48
        // Base shadowed warm beige paper with black printed text, blue handwritten strokes, and crimson red stamp
        val rgba = makeRgba(w, h, 195, 190, 178)
        // Left side shadow gradient
        for (y in 0 until h) {
            for (x in 0 until 16) {
                setPixel(rgba, w, x, y, 130, 126, 118)
            }
        }
        // Black printed ink block at (18..24, 10..16)
        for (y in 10..16) {
            for (x in 18..24) {
                setPixel(rgba, w, x, y, 22, 22, 22)
            }
        }
        // Blue handwritten ink block at (28..34, 10..16)
        for (y in 10..16) {
            for (x in 28..34) {
                setPixel(rgba, w, x, y, 28, 62, 218)
            }
        }
        // Red official stamp block at (20..28, 28..36)
        for (y in 28..36) {
            for (x in 20..28) {
                setPixel(rgba, w, x, y, 215, 36, 42)
            }
        }

        // Verify all 8 filters produce valid RGBA buffers of identical length
        for (filter in ScanEnhanceFilter.entries) {
            val res = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, filter)
            assertEquals("Filter ${filter.name} buffer size", rgba.size, res.size)
        }

        // ORIGINAL preserves bytes identically
        assertArrayEquals(rgba, DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, ScanEnhanceFilter.ORIGINAL))

        // DOCUMENT_WHITEN whitens shadowed beige paper while keeping black text dark
        val whitened = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, ScanEnhanceFilter.DOCUMENT_WHITEN)
        val shadowPaperOff = (4 * w + 4) * 4
        assertTrue("Shadow paper should whiten", (whitened[shadowPaperOff].toInt() and 0xFF) >= 225)
        val blackTextOff = (13 * w + 21) * 4
        assertTrue("Printed text should stay dark", (whitened[blackTextOff].toInt() and 0xFF) < 70)

        // BW_CRISP outputs pure monochrome channels (R == G == B) with white paper & black text
        val bw = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, ScanEnhanceFilter.BW_CRISP)
        assertEquals(bw[blackTextOff], bw[blackTextOff + 1])
        assertEquals(bw[blackTextOff], bw[blackTextOff + 2])
        assertTrue((bw[blackTextOff].toInt() and 0xFF) < 40)
        val plainPaperOff = (40 * w + 40) * 4
        assertTrue((bw[plainPaperOff].toInt() and 0xFF) > 220)

        // REMOVE_HANDWRITING erases blue ink to pure white while keeping black printed text dark!
        val noHandwriting = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, ScanEnhanceFilter.REMOVE_HANDWRITING)
        val blueInkOff = (13 * w + 31) * 4
        assertTrue("Blue ink R should become white", (noHandwriting[blueInkOff].toInt() and 0xFF) >= 245)
        assertTrue("Blue ink G should become white", (noHandwriting[blueInkOff + 1].toInt() and 0xFF) >= 245)
        assertTrue("Blue ink B should become white", (noHandwriting[blueInkOff + 2].toInt() and 0xFF) >= 245)
        assertTrue("Printed black text must remain dark", (noHandwriting[blackTextOff].toInt() and 0xFF) < 60)

        // INVOICE_RED_KEEP retains vivid crimson red stamp while whitening beige paper & sharpening black text!
        val redKeep = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba, w, h, ScanEnhanceFilter.INVOICE_RED_KEEP)
        val redStampOff = (32 * w + 24) * 4
        val rr = redKeep[redStampOff].toInt() and 0xFF
        val rg = redKeep[redStampOff + 1].toInt() and 0xFF
        val rb = redKeep[redStampOff + 2].toInt() and 0xFF
        assertTrue("Red stamp R should stay bright red (got $rr)", rr >= 200)
        assertTrue("Red stamp should strongly dominate G/B (R=$rr,G=$rg,B=$rb)", rr - rg >= 120 && rr - rb >= 120)
        assertTrue("Invoice paper background should whiten", (redKeep[plainPaperOff].toInt() and 0xFF) >= 245)
        assertTrue("Invoice black text should stay dark", (redKeep[blackTextOff].toInt() and 0xFF) < 60)
    }

    @Test
    fun paragraphReconstructionFormattingAndTableReconstructionWork() {
        val paraLines = listOf(
            OcrLineBox("瞬贴文档扫描工作台支持高清透视矫正", 20f, 10f, 380f, 34f),
            OcrLineBox("并可将多页纸质文档快速合并导出。", 20f, 40f, 300f, 64f),
            OcrLineBox("1. 支持离线中英识字与表格提取", 20f, 96f, 340f, 120f)
        )
        val reconstructed = DocScannerAlgorithms.reconstructParagraphs(paraLines)
        val paras = reconstructed.split('\n')
        assertEquals(2, paras.size)
        assertEquals("瞬贴文档扫描工作台支持高清透视矫正并可将多页纸质文档快速合并导出。", paras[0])
        assertEquals("1. 支持离线中英识字与表格提取", paras[1])

        val formatted = DocScannerAlgorithms.cleanAndFormatOcrText(
            "合 同 编号:A2026, 共计128元!\n\n  第二行测试  ",
            addCjkSpacing = true,
            normalizePunctuation = true,
            removeBlankLines = true
        )
        assertEquals("合同编号：A2026，共计 128 元！\n第二行测试", formatted)

        // Preserve URLs and thousand-separated numbers during punctuation normalization
        val preserved = DocScannerAlgorithms.cleanAndFormatOcrText(
            "官网:https://fwpt.cn 金额:1,280.50",
            addCjkSpacing = false,
            normalizePunctuation = true,
            removeBlankLines = true
        )
        assertEquals("官网：https://fwpt.cn 金额：1,280.50", preserved)

        // 3x3 invoice table with a sparse middle cell in the last row
        val tableLines = listOf(
            OcrLineBox("项目名称", 10f, 10f, 110f, 32f),
            OcrLineBox("数量", 160f, 12f, 210f, 34f),
            OcrLineBox("金额", 280f, 11f, 360f, 33f),
            OcrLineBox("A4打印纸", 12f, 52f, 115f, 74f),
            OcrLineBox("10", 165f, 53f, 205f, 75f),
            OcrLineBox("250.00", 282f, 52f, 358f, 74f),
            OcrLineBox("合计", 10f, 94f, 80f, 116f),
            OcrLineBox("250.00", 284f, 95f, 360f, 117f)
        )
        val table = DocScannerAlgorithms.reconstructTableFromBoxes(tableLines)
        assertNotNull(table)
        val tbl = table!!
        assertEquals(3, tbl.columnCount)
        assertEquals(3, tbl.rows.size)
        assertEquals(listOf("项目名称", "数量", "金额"), tbl.rows[0])
        assertEquals(listOf("A4打印纸", "10", "250.00"), tbl.rows[1])
        assertEquals(listOf("合计", "", "250.00"), tbl.rows[2])
    }

    @Test
    fun structuredFieldExtractionExtractsInvoiceContactIdAndTracking() {
        val sampleText = """
            增值税电子普通发票
            发票代码：044032100111
            发票号码：88776655
            开票日期：2026年12月25日
            购买方名称：深圳市云帆智能科技有限公司
            纳税人识别号：91440300MA5F123456
            价税合计（小写）：¥1,280.50
            税额：¥72.48
            联系电话：138-1234-5678
            电子邮箱：finance@example.cn
            官网：https://fwpt.cn/docs
            身份证：11010519491231002X
            快递单号：SF1234567890123
        """.trimIndent()

        val fields = DocScannerAlgorithms.extractStructuredFields(sampleText)
        val byLabel = fields.associate { it.label to it.value }
        assertEquals("044032100111", byLabel["发票代码"])
        assertEquals("88776655", byLabel["发票号码"])
        assertEquals("2026年12月25日", byLabel["开票日期"])
        assertEquals("¥1,280.50", byLabel["价税合计"])
        assertEquals("¥72.48", byLabel["税额"])
        assertEquals("13812345678", byLabel["手机号"])
        assertEquals("finance@example.cn", byLabel["电子邮箱"])
        assertEquals("https://fwpt.cn/docs", byLabel["网址"])
        assertEquals("11010519491231002X", byLabel["身份证号"])
        assertEquals("SF1234567890123", byLabel["快递单号"])
        assertTrue(fields.any { it.label == "公司名称" && it.value.contains("云帆智能科技有限公司") })
    }

    @Test
    fun officeOpenXmlDocxAndXlsxGenerateValidZipStructureAndXml() {
        val table = RecognizedTable(
            rows = listOf(
                listOf("品名", "规格,备注", "金额"),
                listOf("A4纸", "80g \"高白\"", "250.50"),
                listOf("票据 & 汇总", "00123", "100")
            ),
            columnCount = 3
        )
        val fakeJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte())
        val docxBytes = OfficeOpenXmlExporter.buildDocx(
            title = "扫描报告 <2026> & 汇总",
            paragraphs = listOf("第一段：高清文档转换。", "第二段含换行\n次行内容"),
            tables = listOf(table),
            embeddedPageJpegs = listOf(Triple(fakeJpeg, 1200, 1600))
        )
        val docxEntries = readZipEntries(docxBytes)
        assertTrue(docxEntries.containsKey("[Content_Types].xml"))
        assertTrue(docxEntries.containsKey("_rels/.rels"))
        assertTrue(docxEntries.containsKey("word/_rels/document.xml.rels"))
        assertTrue(docxEntries.containsKey("word/document.xml"))
        assertTrue(docxEntries.containsKey("word/media/image1.jpg"))
        assertArrayEquals(fakeJpeg, docxEntries["word/media/image1.jpg"])

        val docXml = String(docxEntries["word/document.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(docXml.contains("扫描报告 &lt;2026&gt; &amp; 汇总"))
        assertTrue(docXml.contains("<w:tbl>"))
        assertTrue(docXml.contains("""r:embed="rIdImg1""""))
        assertTrue(docXml.contains("票据 &amp; 汇总"))

        // Verify Excel column naming A..ZZ
        assertEquals("A", OfficeOpenXmlExporter.excelColumnName(0))
        assertEquals("Z", OfficeOpenXmlExporter.excelColumnName(25))
        assertEquals("AA", OfficeOpenXmlExporter.excelColumnName(26))
        assertEquals("ZZ", OfficeOpenXmlExporter.excelColumnName(701))

        val xlsxBytes = OfficeOpenXmlExporter.buildXlsx("财务/明细:2026", table)
        val xlsxEntries = readZipEntries(xlsxBytes)
        assertTrue(xlsxEntries.containsKey("[Content_Types].xml"))
        assertTrue(xlsxEntries.containsKey("_rels/.rels"))
        assertTrue(xlsxEntries.containsKey("xl/workbook.xml"))
        assertTrue(xlsxEntries.containsKey("xl/_rels/workbook.xml.rels"))
        assertTrue(xlsxEntries.containsKey("xl/styles.xml"))
        assertTrue(xlsxEntries.containsKey("xl/sharedStrings.xml"))
        assertTrue(xlsxEntries.containsKey("xl/worksheets/sheet1.xml"))

        // Verify every generated XML entry in both archives parses cleanly as well-formed XML
        val dbf = DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }
        for ((name, bytes) in docxEntries) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                val parsed = dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes))
                assertNotNull("Failed to parse DOCX XML $name", parsed.documentElement)
            }
        }
        for ((name, bytes) in xlsxEntries) {
            if (name.endsWith(".xml") || name.endsWith(".rels")) {
                val parsed = dbf.newDocumentBuilder().parse(ByteArrayInputStream(bytes))
                assertNotNull("Failed to parse XLSX XML $name", parsed.documentElement)
            }
        }

        val sheetXml = String(xlsxEntries["xl/worksheets/sheet1.xml"]!!, StandardCharsets.UTF_8)
        val sharedXml = String(xlsxEntries["xl/sharedStrings.xml"]!!, StandardCharsets.UTF_8)
        val workbookXml = String(xlsxEntries["xl/workbook.xml"]!!, StandardCharsets.UTF_8)
        assertTrue(workbookXml.contains("财务_明细_2026"))
        assertTrue(sheetXml.contains("""r="C2""""))
        assertTrue(sheetXml.contains("<v>250.50</v>"))
        assertTrue(sharedXml.contains("00123"))
        assertTrue(sharedXml.contains("票据 &amp; 汇总"))
    }

    @Test
    fun csvBomMarkdownPdfRangeAndCloudDriveFilteringWork() {
        val table = RecognizedTable(
            rows = listOf(
                listOf("项目", "说明"),
                listOf("发票A", "含逗号,与\"引号\"")
            ),
            columnCount = 2
        )
        val csvBytes = DocScannerAlgorithms.tableToCsvBytes(table)
        assertEquals(0xEF.toByte(), csvBytes[0])
        assertEquals(0xBB.toByte(), csvBytes[1])
        assertEquals(0xBF.toByte(), csvBytes[2])
        val csvText = String(csvBytes, 3, csvBytes.size - 3, StandardCharsets.UTF_8)
        assertEquals("项目,说明\r\n发票A,\"含逗号,与\"\"引号\"\"\"", csvText)

        val md = DocScannerAlgorithms.tableToMarkdown(table)
        assertTrue(md.contains("| 项目 | 说明 |"))
        assertTrue(md.contains("| --- | --- |"))

        // PDF page ranges
        assertEquals(listOf(0, 1, 2, 4), DocScannerAlgorithms.parsePdfPageRange("1-3, 5", 8))
        assertEquals(listOf(0, 1, 2), DocScannerAlgorithms.parsePdfPageRange("", 3))
        assertEquals(listOf(3, 4, 5), DocScannerAlgorithms.parsePdfPageRange("4-99", 6))
        assertEquals(emptyList<Int>(), DocScannerAlgorithms.parsePdfPageRange("invalid", 5))

        // Remote dir normalization
        assertEquals("/", DocScannerAlgorithms.normalizeRemoteDir(""))
        assertEquals("/docs/2026", DocScannerAlgorithms.normalizeRemoteDir("docs\\2026/"))
        assertEquals("/a/c", DocScannerAlgorithms.normalizeRemoteDir("/a/b/../c/"))
        assertEquals("/", DocScannerAlgorithms.normalizeRemoteDir("/../../"))

        // Cloud drive filtering
        val docs = listOf(
            CloudDriveDocItem("1", "s1", "合同目录", "/合同目录", true, 0, 100, "inode/directory", ""),
            CloudDriveDocItem("2", "s1", "报销单.pdf", "/报销单.pdf", false, 1200, 200, "application/pdf", "pdf"),
            CloudDriveDocItem("3", "s1", "方案.docx", "/方案.docx", false, 3400, 300, "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "docx"),
            CloudDriveDocItem("4", "s1", "明细表.xlsx", "/明细表.xlsx", false, 5600, 400, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "xlsx"),
            CloudDriveDocItem("5", "s1", "扫描件.jpg", "/扫描件.jpg", false, 8900, 500, "image/jpeg", "jpg"),
            CloudDriveDocItem("6", "s1", "归档.zip", "/归档.zip", false, 9900, 600, "application/zip", "zip")
        )
        assertEquals(6, DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.ALL, "").size)
        assertEquals("合同目录", DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.ALL, "").first().name)
        assertEquals(listOf("报销单.pdf"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.PDF, "").map { it.name })
        assertEquals(listOf("方案.docx"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.WORD, "").map { it.name })
        assertEquals(listOf("明细表.xlsx"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.EXCEL, "").map { it.name })
        assertEquals(listOf("扫描件.jpg"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.IMAGE, "").map { it.name })
        assertEquals(listOf("归档.zip"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.OTHER, "").map { it.name })
        assertEquals(listOf("报销单.pdf"), DocScannerAlgorithms.filterCloudDocs(docs, CloudDocFilter.ALL, "报销").map { it.name })

        // Verify ID card template ratios
        assertEquals(5, IdCardTemplate.entries.size)
        assertTrue(IdCardTemplate.ID_CARD_A4.ratioW > IdCardTemplate.ID_CARD_A4.ratioH)
    }
}
