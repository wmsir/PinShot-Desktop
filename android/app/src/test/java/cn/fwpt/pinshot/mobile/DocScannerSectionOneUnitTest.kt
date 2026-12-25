package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.CloudDriveDocItem
import cn.fwpt.pinshot.mobile.core.CloudOAuthPkceEngine
import cn.fwpt.pinshot.mobile.core.CloudOAuthProvider
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.FormulaKind
import cn.fwpt.pinshot.mobile.core.LocalVaultSyncFile
import cn.fwpt.pinshot.mobile.core.ObjectCountPreset
import cn.fwpt.pinshot.mobile.core.OcrLineBox
import cn.fwpt.pinshot.mobile.core.OfficeFormatKind
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.OfficeReverseDocumentParser
import cn.fwpt.pinshot.mobile.core.OfficialSealConfig
import cn.fwpt.pinshot.mobile.core.OfficialSealShape
import cn.fwpt.pinshot.mobile.core.PdfVisualEditorEngine
import cn.fwpt.pinshot.mobile.core.PdfVisualPageState
import cn.fwpt.pinshot.mobile.core.PptxLayoutMode
import cn.fwpt.pinshot.mobile.core.RecognizedTable
import cn.fwpt.pinshot.mobile.core.TableMergedRegion
import cn.fwpt.pinshot.mobile.core.VaultSyncActionKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream

class DocScannerSectionOneUnitTest {

    private fun readZipTextEntry(zipBytes: ByteArray, entryPath: String): String? {
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            while (true) {
                val entry = zis.nextEntry ?: break
                if (entry.name == entryPath) {
                    return zis.readBytes().toString(StandardCharsets.UTF_8)
                }
            }
        }
        return null
    }

    @Test
    fun mathAndChemFormulaParserGeneratesLatexMathMlAndWordMathXml() {
        // 1. Algebraic fraction + radical + superscript
        val quadFormula = DocScannerAlgorithms.parseFormulaExpression("x = (-b ± √(b^2 - 4ac)) / (2a)")
        assertEquals(FormulaKind.MATH, quadFormula.kind)
        assertTrue(quadFormula.latex.contains("\\frac"))
        assertTrue(quadFormula.latex.contains("\\sqrt"))
        assertTrue(quadFormula.mathMl.contains("<mfrac>"))
        assertTrue(quadFormula.mathMl.contains("<msqrt>"))
        assertTrue(quadFormula.ommlXml.contains("<m:oMathPara>"))
        assertTrue(quadFormula.ommlXml.contains("<m:f>"))
        assertTrue(quadFormula.ommlXml.contains("<m:rad>"))

        // 2. Definite integral & matrix
        val integral = DocScannerAlgorithms.parseFormulaExpression("\\int_{0}^{\\infty} e^{-x^2} dx")
        assertTrue(integral.ommlXml.contains("<m:nary>"))
        assertTrue(integral.mathMl.contains("<msubsup>") || integral.mathMl.contains("<munderover>"))

        val matrix = DocScannerAlgorithms.parseFormulaExpression("\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}")
        assertTrue(matrix.mathMl.contains("<mtable>"))
        assertTrue(matrix.ommlXml.contains("<m:m>"))

        // 3. Chemical equation with subscripts & gas arrow
        val chem = DocScannerAlgorithms.parseFormulaExpression("2H2O2 -> 2H2O + O2↑")
        assertEquals(FormulaKind.CHEMICAL, chem.kind)
        assertTrue(chem.latex.contains("H_{2}O_{2}") || chem.latex.contains("_{2}"))
        assertTrue(chem.ommlXml.contains("<m:sSub>"))

        // 4. Spatial 2D stacked fraction boxes recognition
        val stackedBoxes = listOf(
            OcrLineBox("a + b", 120f, 80f, 200f, 104f),
            OcrLineBox("─────", 112f, 108f, 208f, 116f),
            OcrLineBox("c + d", 120f, 120f, 200f, 144f)
        )
        val spatialFormulas = DocScannerAlgorithms.recognizeFormulasFromBoxes(stackedBoxes)
        assertTrue(spatialFormulas.isNotEmpty())
        assertTrue(spatialFormulas.first().latex.contains("\\frac"))
    }

    @Test
    fun bookScanModeSplitsGutterFlattensCurvatureAndRemovesEdgeFingers() {
        val w = 120
        val h = 80
        val spread = ByteArray(w * h * 4)
        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                // Central dark spine gutter around x = 58..62
                val v = if (x in 58..62) 48 else 242
                spread[o] = v.toByte()
                spread[o + 1] = v.toByte()
                spread[o + 2] = v.toByte()
                spread[o + 3] = 255.toByte()
            }
        }
        // Paint warm skin-tone finger blob connected to left border (x in 0..11, y in 30..48)
        for (y in 30..48) {
            for (x in 0..11) {
                val o = (y * w + x) * 4
                spread[o] = 218.toByte()
                spread[o + 1] = 158.toByte()
                spread[o + 2] = 132.toByte()
            }
        }

        val fingerClean = DocScannerAlgorithms.eraseEdgeFingersRgba(spread, w, h)
        val healedOff = (38 * w + 4) * 4
        val healedR = fingerClean[healedOff].toInt() and 0xFF
        val healedB = fingerClean[healedOff + 2].toInt() and 0xFF
        // Skin redness chroma should be neutralized toward surrounding white paper
        assertTrue(healedB >= 195 && kotlin.math.abs(healedR - healedB) <= 20)

        val split = DocScannerAlgorithms.splitBookSpreadRgba(fingerClean, w, h)
        assertTrue(split.spineX in 52..68)
        assertTrue(split.leftWidth > 40 && split.rightWidth > 40)
        assertEquals(h, split.leftHeight)

        // Add curved horizontal text line + spine shadow on left page and verify decurveBookPageRgba
        val leftFlattened = DocScannerAlgorithms.decurveBookPageRgba(
            split.leftRgba,
            split.leftWidth,
            split.leftHeight,
            isLeftPage = true
        )
        assertEquals(split.leftWidth * split.leftHeight * 4, leftFlattened.size)
        // Spine edge near right boundary of left page should be shadow-compensated brighter than raw 48
        val spineProbe = (40 * split.leftWidth + (split.leftWidth - 2)) * 4
        assertTrue((leftFlattened[spineProbe].toInt() and 0xFF) > 120)
    }

    @Test
    fun mergedTableTwoColumnLayoutAndReverseOfficeRoundTripWork() {
        // 1. Two-column academic layout detection
        val twoColLines = listOf(
            OcrLineBox("双栏排版章节测试标题", 80f, 20f, 520f, 48f),
            OcrLineBox("左栏第一行正文内容测试段落", 40f, 80f, 260f, 102f),
            OcrLineBox("左栏第二行正文内容测试段落", 40f, 112f, 260f, 134f),
            OcrLineBox("左栏第三行正文内容测试段落", 40f, 144f, 260f, 166f),
            OcrLineBox("左栏第四行正文内容测试段落", 40f, 176f, 260f, 198f),
            OcrLineBox("右栏第一行正文内容测试段落", 340f, 80f, 560f, 102f),
            OcrLineBox("右栏第二行正文内容测试段落", 340f, 112f, 560f, 134f),
            OcrLineBox("右栏第三行正文内容测试段落", 340f, 144f, 560f, 166f),
            OcrLineBox("右栏第四行正文内容测试段落", 340f, 176f, 560f, 198f)
        )
        assertTrue(DocScannerAlgorithms.detectTwoColumnLayout(twoColLines))
        val orderedProse = DocScannerAlgorithms.reconstructParagraphs(twoColLines)
        assertTrue(orderedProse.indexOf("左栏第四行") < orderedProse.indexOf("右栏第一行"))

        // 2. Merged-cell table export to DOCX (<w:gridSpan>, <w:vMerge>, <w:cols>, <m:oMathPara>) & XLSX (<mergeCells>)
        val mergedTable = RecognizedTable(
            rows = listOf(
                listOf("年度财务总表", "", ""),
                listOf("研发部", "Q1", "120.00"),
                listOf("", "Q2", "150.00")
            ),
            columnCount = 3,
            mergedRegions = listOf(
                TableMergedRegion(startRow = 0, startCol = 0, rowSpan = 1, colSpan = 3),
                TableMergedRegion(startRow = 1, startCol = 0, rowSpan = 2, colSpan = 1)
            )
        )
        val formula = DocScannerAlgorithms.parseFormulaExpression("E = m c^2")
        val docxBytes = OfficeOpenXmlExporter.buildDocx(
            title = "综合排版文档",
            paragraphs = listOf("第一段正文"),
            tables = listOf(mergedTable),
            includeImages = false,
            formulas = listOf(formula),
            twoColumnLayout = true
        )
        val docXml = readZipTextEntry(docxBytes, "word/document.xml")
        assertNotNull(docXml)
        assertTrue(docXml!!.contains("<w:gridSpan w:val=\"3\"/>"))
        assertTrue(docXml.contains("<w:vMerge w:val=\"restart\"/>"))
        assertTrue(docXml.contains("<w:cols w:num=\"2\""))
        assertTrue(docXml.contains("<m:oMathPara>"))

        val xlsxBytes = OfficeOpenXmlExporter.buildXlsx("财务表", mergedTable)
        val sheetXml = readZipTextEntry(xlsxBytes, "xl/worksheets/sheet1.xml")
        assertNotNull(sheetXml)
        assertTrue(sheetXml!!.contains("<mergeCells count=\"2\">"))
        assertTrue(sheetXml.contains("ref=\"A1:C1\""))
        assertTrue(sheetXml.contains("ref=\"A2:A3\""))

        // 3. Offline Reverse Office -> ParsedOfficeDocument round-trip (.docx / .xlsx / .pptx)
        val parsedDocx = OfficeReverseDocumentParser.parseOfficeArchive(docxBytes, "综合排版文档.docx").getOrThrow()
        assertEquals(OfficeFormatKind.DOCX, parsedDocx.format)
        assertTrue(parsedDocx.twoColumnLayout)
        assertTrue(parsedDocx.tables.isNotEmpty())
        assertEquals(2, parsedDocx.tables.first().mergedRegions.size)

        val parsedXlsx = OfficeReverseDocumentParser.parseOfficeArchive(xlsxBytes, "财务表.xlsx").getOrThrow()
        assertEquals(OfficeFormatKind.XLSX, parsedXlsx.format)
        assertEquals(1, parsedXlsx.sheets.size)
        assertEquals("年度财务总表", parsedXlsx.sheets.first().table.rows[0][0])

        val pptxBytes = OfficeOpenXmlExporter.buildPptx(
            title = "季度汇报",
            slideJpegs = listOf(Triple(ByteArray(0), 1280, 720)),
            pageOcrBoxes = listOf(listOf(OcrLineBox("核心营收增长 38%", 100f, 120f, 680f, 180f))),
            layoutMode = PptxLayoutMode.EDITABLE_TEXT_ONLY
        )
        val parsedPptx = OfficeReverseDocumentParser.parseOfficeArchive(pptxBytes, "季度汇报.pptx").getOrThrow()
        assertEquals(OfficeFormatKind.PPTX, parsedPptx.format)
        assertEquals(1, parsedPptx.slides.size)
        assertTrue(parsedPptx.slides.first().shapes.any { it.text.contains("38%") })
    }

    @Test
    fun visualPdfPageEditorAndOfficialRedSealRasterizerWork() {
        var pages = listOf(
            PdfVisualPageState(originalPageIndex = 0),
            PdfVisualPageState(originalPageIndex = 1),
            PdfVisualPageState(originalPageIndex = 2)
        )
        pages = PdfVisualEditorEngine.reorderPage(pages, 2, 0)
        assertEquals(listOf(2, 0, 1), pages.map { it.originalPageIndex })
        pages = PdfVisualEditorEngine.rotatePage90(pages, 0)
        assertEquals(90, pages[0].rotationDeg)
        pages = PdfVisualEditorEngine.toggleDeletePage(pages, 1)
        assertTrue(pages[1].deleted)

        val circularSeal = DocScannerAlgorithms.rasterizeOfficialSealRgba(
            OfficialSealConfig(shape = OfficialSealShape.CIRCULAR, showCenterStar = true),
            width = 160,
            height = 160
        )
        assertEquals(160 * 160 * 4, circularSeal.size)
        // Center pixel lies inside the 5-pointed red star -> high alpha & red dominant
        val centerOff = (80 * 160 + 80) * 4
        assertTrue((circularSeal[centerOff].toInt() and 0xFF) > 180)
        assertTrue((circularSeal[centerOff + 3].toInt() and 0xFF) > 150)

        val ovalSeal = DocScannerAlgorithms.rasterizeOfficialSealRgba(
            OfficialSealConfig(shape = OfficialSealShape.OVAL, showCenterStar = false),
            width = 200,
            height = 140
        )
        assertEquals(200 * 140 * 4, ovalSeal.size)
    }

    @Test
    fun oauthPkceAutoRefreshAndBidirectionalDocVaultSyncPlannerWork() {
        val session = CloudOAuthPkceEngine.createPkceSession(
            provider = CloudOAuthProvider.ALIYUN_DRIVE,
            clientId = "app_client_123",
            redirectUri = "http://127.0.0.1:53682/oauth/callback",
            nowMs = 1_700_000_000_000L
        )
        assertTrue(session.codeVerifier.length >= 43)
        assertEquals(CloudOAuthPkceEngine.computeCodeChallengeS256(session.codeVerifier), session.codeChallenge)
        assertTrue(session.authorizeUrl.contains("code_challenge_method=S256"))

        // State validation blocks CSRF mismatch and extracts code on match
        val mismatch = CloudOAuthPkceEngine.parseRedirectCallbackOrCode(
            "http://127.0.0.1:53682/oauth/callback?code=AUTH999&state=WRONG",
            expectedState = session.state
        )
        assertTrue(mismatch.isFailure)
        val extractedCode = CloudOAuthPkceEngine.parseRedirectCallbackOrCode(
            "http://127.0.0.1:53682/oauth/callback?code=AUTH999&state=${session.state}",
            expectedState = session.state
        ).getOrThrow()
        assertEquals("AUTH999", extractedCode)

        val bundle = CloudOAuthPkceEngine.parseOAuthTokenResponseJson(
            provider = CloudOAuthProvider.ONE_DRIVE,
            json = """{"access_token":"acc_1","refresh_token":"ref_1","expires_in":3600}""",
            nowMs = 1_000_000L
        ).getOrThrow()
        assertFalse(CloudOAuthPkceEngine.isTokenExpiringSoon(bundle, nowMs = 1_500_000L))
        assertTrue(CloudOAuthPkceEngine.isTokenExpiringSoon(bundle, nowMs = 4_550_000L))

        // Bidirectional /PinShot-DocVault/ sync planner
        val localFiles = listOf(
            LocalVaultSyncFile("local_only.pdf", "/tmp/local_only.pdf", 1024L, 200_000L, "application/pdf"),
            LocalVaultSyncFile("same.docx", "/tmp/same.docx", 2048L, 200_000L, "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
        )
        val remoteFiles = listOf(
            CloudDriveDocItem("r1", "s1", "remote_only.xlsx", "/PinShot-DocVault/remote_only.xlsx", false, 4096L, 250_000L, "application/octet-stream", "xlsx"),
            CloudDriveDocItem("r2", "s1", "same.docx", "/PinShot-DocVault/same.docx", false, 2048L, 200_000L, "application/octet-stream", "docx")
        )
        val syncPlan = CloudOAuthPkceEngine.planBidirectionalVaultSync(localFiles, remoteFiles)
        assertEquals(VaultSyncActionKind.UPLOAD_TO_CLOUD, syncPlan.first { it.fileName == "local_only.pdf" }.action)
        assertEquals(VaultSyncActionKind.DOWNLOAD_TO_LOCAL, syncPlan.first { it.fileName == "remote_only.xlsx" }.action)
        assertEquals(VaultSyncActionKind.SKIP_UP_TO_DATE, syncPlan.first { it.fileName == "same.docx" }.action)
    }

    @Test
    fun verticalProToolsInvoiceContractCounterAndVCard30Work() {
        // 1. Batch electronic invoice tax-math & duplicate verifier + reimbursement .xlsx
        val inv1 = DocScannerAlgorithms.parseElectronicInvoice(
            """
            电子发票（增值税专用发票）
            发票号码：24312000000123456789
            开票日期：2026年05月18日
            销售方名称：上海云智信息技术有限公司
            项目名称：软件技术服务费
            合计金额：¥1000.00  合计税额：¥60.00
            价税合计（小写）：¥1060.00
            """.trimIndent(),
            "发票1.pdf"
        )
        assertTrue(inv1.taxMathValid)
        val invDup = DocScannerAlgorithms.parseElectronicInvoice(
            "发票号码：24312000000123456789\n金额：¥1000.00 税额：¥60.00 价税合计：¥1060.00",
            "发票1_重复.pdf"
        )
        val invBadMath = DocScannerAlgorithms.parseElectronicInvoice(
            "发票号码：24312000000987654321\n合计金额：¥500.00 合计税额：¥30.00 价税合计：¥590.00",
            "发票2_异常.pdf"
        )
        assertFalse(invBadMath.taxMathValid)

        val audit = DocScannerAlgorithms.auditInvoiceBatch(listOf(inv1, invDup, invBadMath))
        assertEquals(1, audit.validCount)
        assertEquals(1, audit.duplicateCount)
        assertEquals(1, audit.mathMismatchCount)
        val reimbXlsx = OfficeOpenXmlExporter.buildInvoiceReimbursementXlsx(audit)
        assertTrue(reimbXlsx.size > 512)

        // 2. Contract anti-tamper character diff + HTML & DOCX export
        val diff = DocScannerAlgorithms.computeContractAntiTamperDiff(
            originalText = "第一条 合同总金额为人民币 100,000 元，违约金比例为 5%。",
            revisedText = "第一条 合同总金额为人民币 180,000 元，违约金比例为 15%。"
        )
        assertTrue(diff.modifiedClauseCount >= 1)
        assertTrue(diff.addedCharCount > 0)
        val html = DocScannerAlgorithms.renderContractDiffHtml(diff)
        assertTrue(html.contains("<span class=\"add\">8</span>"))
        assertTrue(html.replace(Regex("<[^>]+>"), "").contains("180,000"))
        val diffDocx = OfficeOpenXmlExporter.buildContractDiffDocx(diff)
        assertNotNull(readZipTextEntry(diffDocx, "word/document.xml"))

        // 3. AI photo object counter + tap to add/remove markers
        val cw = 96; val ch = 96
        val objImg = ByteArray(cw * ch * 4) { idx -> if (idx % 4 == 3) 255.toByte() else 25.toByte() }
        val centers = listOf(24 to 24, 68 to 24, 24 to 68, 68 to 68)
        for ((cx, cy) in centers) {
            for (y in (cy - 9)..(cy + 9)) {
                for (x in (cx - 9)..(cx + 9)) {
                    if ((x - cx) * (x - cx) + (y - cy) * (y - cy) <= 81) {
                        val o = (y * cw + x) * 4
                        objImg[o] = 230.toByte(); objImg[o + 1] = 230.toByte(); objImg[o + 2] = 230.toByte()
                    }
                }
            }
        }
        val detected = DocScannerAlgorithms.detectObjectsForCountingRgba(
            objImg, cw, ch, ObjectCountPreset.PILL_CAPSULE, sensitivity = 0.6f
        )
        assertEquals(4, detected.size)
        val plusOne = DocScannerAlgorithms.toggleOrAddObjectMarker(detected, 0.5f, 0.5f)
        assertEquals(5, plusOne.size)
        val removedBack = DocScannerAlgorithms.toggleOrAddObjectMarker(plusOne, 0.5f, 0.5f)
        assertEquals(4, removedBack.size)

        // 4. Business card extractor -> RFC 2426 vCard 3.0 (.vcf)
        val profile = DocScannerAlgorithms.extractBusinessCardProfile(
            """
            林知远
            首席产品架构师
            杭州瞬贴智能科技有限公司
            手机：13812345678
            邮箱：zhiyuan@fwpt.cn
            地址：浙江省杭州市滨江区江南大道 88 号
            """.trimIndent()
        )
        assertEquals("林知远", profile.fullName)
        assertTrue(profile.organization.contains("杭州瞬贴智能科技有限公司"))
        val vcf = DocScannerAlgorithms.buildVCard30(profile)
        assertTrue(vcf.contains("BEGIN:VCARD"))
        assertTrue(vcf.contains("VERSION:3.0"))
        assertTrue(vcf.contains("FN:林知远"))
        assertTrue(vcf.contains("13812345678"))
        assertTrue(vcf.contains("END:VCARD"))
    }
}
