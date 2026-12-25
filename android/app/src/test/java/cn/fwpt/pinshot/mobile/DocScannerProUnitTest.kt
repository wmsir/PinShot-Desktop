package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityTracker
import cn.fwpt.pinshot.mobile.core.NormPoint
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.PdfPageInput
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.PdfSecurityEngine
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
}
