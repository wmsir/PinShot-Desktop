package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.AnnotationItem
import cn.fwpt.pinshot.mobile.core.AnnotationToolId
import cn.fwpt.pinshot.mobile.core.ClipboardItemKind
import cn.fwpt.pinshot.mobile.core.ClipboardStudioEngine
import cn.fwpt.pinshot.mobile.core.ClipboardTextTransform
import cn.fwpt.pinshot.mobile.core.CloudUploadCore
import cn.fwpt.pinshot.mobile.core.ColorCopyFormat
import cn.fwpt.pinshot.mobile.core.ColorToolkit
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.EntitlementTier
import cn.fwpt.pinshot.mobile.core.FilenameTemplateEngine
import cn.fwpt.pinshot.mobile.core.Gif89aEncoder
import cn.fwpt.pinshot.mobile.core.HistoryItemKind
import cn.fwpt.pinshot.mobile.core.HistoryRecordItem
import cn.fwpt.pinshot.mobile.core.OcrPostFormatter
import cn.fwpt.pinshot.mobile.core.OcrTextBlock
import cn.fwpt.pinshot.mobile.core.Pdf14Exporter
import cn.fwpt.pinshot.mobile.core.PdfPageInput
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.PiiCategory
import cn.fwpt.pinshot.mobile.core.PiiRedactionEngine
import cn.fwpt.pinshot.mobile.core.PinyinSearchEngine
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.QrPayloadKind
import cn.fwpt.pinshot.mobile.core.QrPayloadParser
import cn.fwpt.pinshot.mobile.core.RectAreaInt
import cn.fwpt.pinshot.mobile.core.ScrollStitchCore
import cn.fwpt.pinshot.mobile.core.SopGuideExporter
import cn.fwpt.pinshot.mobile.core.UploadLinkFormat
import cn.fwpt.pinshot.mobile.core.Vec2F
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.charset.StandardCharsets

class AndroidStudioCoreUnitTest {

    @Test
    fun piiRedactionDetectsValidIdCardPhoneEmailIpTokenAndRejectsInvalid() {
        assertTrue(PiiRedactionEngine.isValidCnIdCard("11010519491231002X"))
        assertFalse(PiiRedactionEngine.isValidCnIdCard("110105194912310021"))
        assertTrue(PiiRedactionEngine.isValidLuhnCard("4532015112830366"))
        assertFalse(PiiRedactionEngine.isValidLuhnCard("4532015112830367"))

        val blocks = listOf(
            OcrTextBlock("1", "联系手机 13812345678 邮箱 admin@fwpt.cn", RectAreaInt(10, 20, 400, 30)),
            OcrTextBlock("2", "身份证 11010519491231002X 服务器 192.168.1.10 金额 ¥12,500.00", RectAreaInt(10, 60, 500, 30)),
            OcrTextBlock("3", "密钥 sk-proj-abcdefghijklmnopqrstuvwxyz1234", RectAreaInt(10, 100, 420, 30))
        )
        val hits = PiiRedactionEngine.detectPiiInOcrBlocks(blocks, 800, 600)
        val cats = hits.map { it.category }.toSet()
        assertTrue(PiiCategory.PHONE in cats)
        assertTrue(PiiCategory.EMAIL in cats)
        assertTrue(PiiCategory.ID_CARD in cats)
        assertTrue(PiiCategory.IPV4 in cats)
        assertTrue(PiiCategory.AMOUNT in cats)
        assertTrue(PiiCategory.API_TOKEN in cats)
    }

    @Test
    fun qrPayloadParserHandlesWifiEscapesAndBlocksUnsafeSchemes() {
        val wifi = QrPayloadParser.parseQrPayload("WIFI:T:WPA;S:Office\\;5G;P:pass\\:1234;H:true;;")
        assertEquals(QrPayloadKind.WIFI, wifi.kind)
        assertEquals("Office;5G", wifi.wifiSsid)
        assertEquals("pass:1234", wifi.wifiPassword)

        val safeUrl = QrPayloadParser.parseQrPayload("https://fwpt.cn/pinshot.html")
        assertEquals(QrPayloadKind.URL, safeUrl.kind)
        assertEquals("https://fwpt.cn/pinshot.html", safeUrl.safeHttpUrl)

        assertFalse(QrPayloadParser.isSafeHttpUrl("javascript:alert(1)"))
        assertFalse(QrPayloadParser.isSafeHttpUrl("file:///etc/passwd"))
        assertFalse(QrPayloadParser.isSafeHttpUrl("https://user@evil.example/a"))
    }

    @Test
    fun colorToolkitComputesWcagTailwindAndCssExport() {
        val info = ColorToolkit.analyze(37, 99, 235)
        assertEquals("#2563EB", info.hex)
        assertEquals("rgb(37, 99, 235)", info.rgb)
        assertTrue(info.tailwind.token.contains("blue-600"))
        assertTrue(info.wcag.onWhite >= 4.5)
        assertEquals(9, info.scale.size)

        val sw = ColorToolkit.makeSwatch(37, 99, 235)
        assertEquals("2563EB", ColorToolkit.formatColorValue(sw, ColorCopyFormat.HEX_NO_HASH))
        assertTrue(ColorToolkit.exportSwatchesCss(listOf(sw)).contains("--pinshot-color-1: #2563EB"))
        assertTrue(ColorToolkit.exportSwatchesJson(listOf(sw)).contains("#2563EB"))
    }

    @Test
    fun ocrPostFormatterUnwrapsCjkFormatsCodeAndExcelTables() {
        val unwrapped = OcrPostFormatter.smartRemoveNewlines("瞬贴支持离线\n识字与智能\n排版功能。")
        assertEquals("瞬贴支持离线识字与智能排版功能。", unwrapped)

        val tableBlocks = listOf(
            OcrTextBlock("1", "项目", RectAreaInt(10, 10, 60, 20)),
            OcrTextBlock("2", "金额", RectAreaInt(120, 10, 60, 20)),
            OcrTextBlock("3", "云服务", RectAreaInt(10, 45, 60, 20)),
            OcrTextBlock("4", "¥1,280.50", RectAreaInt(120, 45, 90, 20))
        )
        val table = OcrPostFormatter.formatOcrAsTable(tableBlocks, cleanNumbers = true)
        assertEquals(2, table.rows.size)
        assertEquals("1280.50", table.rows[1][1])
        assertTrue(table.markdown.contains("| 项目 | 金额 |"))
        assertTrue(table.tsv.contains("云服务\t1280.50"))
    }

    @Test
    fun clipboardStudioEngineTransformsDetectsSensitiveAndAutoBurns() {
        val entry = ClipboardStudioEngine.createTextEntry("sk-test-1234567890abcdefghij", autoBurnSec = 60, nowMs = 1000L)
        assertTrue(entry.isSensitive)
        assertEquals("API 密钥", entry.sensitiveLabel)
        assertTrue(entry.previewText.contains("••••"))
        assertEquals(1, ClipboardStudioEngine.purgeExpiredSensitive(listOf(entry), nowMs = 30_000L).size)
        assertEquals(0, ClipboardStudioEngine.purgeExpiredSensitive(listOf(entry), nowMs = 62_000L).size)

        val colorEntry = ClipboardStudioEngine.createTextEntry("#2563EB")
        assertEquals(ClipboardItemKind.COLOR, colorEntry.kind)

        val pretty = ClipboardStudioEngine.transformText("{\"a\":1}", ClipboardTextTransform.JSON_PRETTY).getOrThrow()
        assertTrue(pretty.contains("\"a\": 1"))
        val b64 = ClipboardStudioEngine.transformText("PinShot", ClipboardTextTransform.BASE64_ENCODE).getOrThrow()
        assertEquals("PinShot", ClipboardStudioEngine.transformText(b64, ClipboardTextTransform.BASE64_DECODE).getOrThrow())
        assertEquals("HELLO", ClipboardStudioEngine.transformText("hello", ClipboardTextTransform.UPPERCASE).getOrThrow())
    }

    @Test
    fun annotationSerializationFilenameTemplateAndPinyinSearchWork() {
        val anns = listOf(
            AnnotationItem("a1", AnnotationToolId.MOSAIC, startX = 10f, startY = 20f, endX = 80f, endY = 90f),
            AnnotationItem("a2", AnnotationToolId.PEN, points = listOf(Vec2F(1f, 2f), Vec2F(5f, 8f)))
        )
        val roundTrip = AnnotationItem.listFromJson(AnnotationItem.listToJson(anns))
        assertEquals(2, roundTrip.size)
        assertEquals(AnnotationToolId.MOSAIC, roundTrip[0].tool)
        assertEquals(2, roundTrip[1].points.size)

        val fn = FilenameTemplateEngine.formatExportFileName("PinShot_{type}_{seq}", "Shot", seq = 7)
        assertEquals("PinShot_Shot_007", fn)

        val rec = HistoryRecordItem(
            id = "h1",
            kind = HistoryItemKind.SCREENSHOT,
            title = "报销发票截图",
            filePath = "/tmp/a.png",
            ocrText = "北京科技有限公司合计金额"
        )
        val hit = PinyinSearchEngine.matchHistoryItem(rec, "bxfp", includeOcr = true)
        assertNotNull(hit)
    }

    @Test
    fun pdf14SopGuideGif89aScrollStitchAndCloudSigV4Work() {
        val fakeJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(), 0x00, 0x10, 0xFF.toByte(), 0xD9.toByte())
        val pdf = Pdf14Exporter.buildPdfFromJpegs(listOf(PdfPageInput(800, 600, fakeJpeg)), PdfPageSizeMode.A4_PORTRAIT).getOrThrow()
        val pdfStr = String(pdf, StandardCharsets.ISO_8859_1)
        assertTrue(pdfStr.startsWith("%PDF-1.4"))
        assertTrue(pdfStr.trimEnd().endsWith("%%EOF"))

        val html = SopGuideExporter.renderGuideHtml(
            "<Script>指南", "副标题", "2026-12-21",
            listOf(SopGuideExporter.GuideStepInput(1, "打开菜单", "点击按钮", "javascript:evil()"))
        )
        assertTrue(html.contains("&lt;Script&gt;指南"))
        assertFalse(html.contains("javascript:evil()"))

        val w = 16; val h = 16
        val f1 = ByteArray(w * h * 4) { idx -> if (idx % 4 == 3) 255.toByte() else ((idx * 7) % 255).toByte() }
        val f2 = ByteArray(w * h * 4) { idx -> if (idx % 4 == 3) 255.toByte() else ((idx * 13) % 255).toByte() }
        val gif = Gif89aEncoder.encodeGif89a(listOf(f1, f2), w, h, 8).getOrThrow()
        assertEquals("GIF89a", String(gif, 0, 6, StandardCharsets.ISO_8859_1))
        assertEquals(0x3B.toByte(), gif.last())

        // Scroll stitch synthetic scrolling pattern
        val sw = 32; val sh = 64
        fun synthFrame(offsetY: Int): ByteArray {
            val buf = ByteArray(sw * sh * 4)
            for (y in 0 until sh) {
                val srcY = if (y < 10) y else y + offsetY // sticky top 10px
                for (x in 0 until sw) {
                    val i = (y * sw + x) * 4
                    val v = ((srcY * 19 + x * 11) xor (srcY * 7)) and 0xFF
                    buf[i] = v.toByte(); buf[i + 1] = ((v * 3) and 0xFF).toByte(); buf[i + 2] = ((v + 40) and 0xFF).toByte(); buf[i + 3] = 255.toByte()
                }
            }
            return buf
        }
        val match = ScrollStitchCore.analyzeScrollFrame(synthFrame(0), synthFrame(18), sw, sh, minDeltaPx = 6)
        assertEquals(ScrollStitchCore.STATUS_MATCHED, match.statusCode)
        assertEquals(18, match.deltaY)
        assertTrue(match.stickyHeaderPx >= 8)

        // Cloud S3 SigV4 & WebDAV URL builder
        val signed = CloudUploadCore.signS3PutRequest(
            endpoint = "https://minio.example.com",
            bucket = "pinshot",
            objectKey = "2026/demo.png",
            region = "us-east-1",
            accessKey = "AKIAEXAMPLE",
            secretKey = "secret123",
            payloadSha256Hex = CloudUploadCore.sha256Hex("ok".toByteArray()),
            amzDate = "20261221T020000Z"
        ).getOrThrow()
        assertTrue(signed.authorization.startsWith("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261221/us-east-1/s3/aws4_request"))
        assertEquals("![demo](https://img.fwpt.cn/a.png)", CloudUploadCore.formatUploadedLink("https://img.fwpt.cn/a.png", "demo", UploadLinkFormat.MARKDOWN))
    }

    @Test
    fun unifiedEntitlementKeepsFreeCoreUnlockedAndProGated() {
        val free = EntitlementSnapshot(tier = EntitlementTier.FREE)
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.BASIC_CAPTURE_ANNOTATE, free))
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_LOCAL_PLAYBACK, free))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, free))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.SCREEN_RECORD, free))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.CLOUD_UPLOAD, free))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.GUIDE_EXPORT, free))
        assertFalse(AnnotationToolId.MOSAIC.isPro)
        assertFalse(AnnotationToolId.BLUR.isPro)
        assertTrue(AnnotationToolId.SPOTLIGHT.isPro)
    }
}
