package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.CollageTemplateId
import cn.fwpt.pinshot.mobile.core.DuplicateProbe
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream

class PhotoViewerProUnitTest {

    @Test
    fun dhashDetectsNearDuplicatesAndComputesReclaimableStorage() {
        val w = 36
        val h = 32
        val base = ByteArray(w * h * 4)
        val slightNoise = ByteArray(w * h * 4)
        val inverted = ByteArray(w * h * 4)

        for (y in 0 until h) {
            for (x in 0 until w) {
                val off = (y * w + x) * 4
                val v = ((x * 240) / (w - 1)).coerceIn(0, 255)
                base[off] = v.toByte()
                base[off + 1] = v.toByte()
                base[off + 2] = v.toByte()
                base[off + 3] = 255.toByte()

                val v2 = (v + if ((x + y) % 5 == 0) 2 else 0).coerceIn(0, 255)
                slightNoise[off] = v2.toByte()
                slightNoise[off + 1] = v2.toByte()
                slightNoise[off + 2] = v2.toByte()
                slightNoise[off + 3] = 255.toByte()

                val inv = (255 - v).coerceIn(0, 255)
                inverted[off] = inv.toByte()
                inverted[off + 1] = inv.toByte()
                inverted[off + 2] = inv.toByte()
                inverted[off + 3] = 255.toByte()
            }
        }

        val hBase = PhotoViewerAlgorithms.computeRgbaDhash(base, w, h)
        val hNear = PhotoViewerAlgorithms.computeRgbaDhash(slightNoise, w, h)
        val hInv = PhotoViewerAlgorithms.computeRgbaDhash(inverted, w, h)

        assertTrue(PhotoViewerAlgorithms.dhashHammingDistance(hBase, hNear) <= 2)
        assertTrue(PhotoViewerAlgorithms.dhashHammingDistance(hBase, hInv) >= 48)

        val clusters = PhotoViewerAlgorithms.groupDuplicatesByHash(
            listOf(
                DuplicateProbe("1", "u1", "copy_small.jpg", 1280, 960, 420_000L, "s1", hNear),
                DuplicateProbe("2", "u2", "orig_hi.jpg", 4032, 3024, 3_600_000L, "s2", hBase),
                DuplicateProbe("3", "u3", "copy_tiny.jpg", 640, 480, 120_000L, "s3", hNear),
                DuplicateProbe("4", "u4", "distinct.jpg", 1920, 1080, 900_000L, "s4", hInv)
            ),
            maxHamming = 6
        )

        assertEquals(1, clusters.size)
        assertEquals(3, clusters[0].items.size)
        assertEquals("orig_hi.jpg", clusters[0].items.first().displayName)
        val reclaimable = PhotoViewerAlgorithms.computeDuplicateReclaimableBytes(clusters)
        assertEquals(540_000L, reclaimable)
    }

    @Test
    fun rgbHistogramCounts256BinsAndIgnoresTransparentPixels() {
        val rgba = byteArrayOf(
            200.toByte(), 10, 20, 255.toByte(),
            200.toByte(), 10, 20, 255.toByte(),
            10, 220.toByte(), 30, 255.toByte(),
            50, 60, 70, 0 // fully transparent — should be excluded
        )
        val hist = PhotoViewerAlgorithms.computeHistogramFromRgba(rgba, 2, 2)
        assertEquals(256, hist.r.size)
        assertEquals(256, hist.g.size)
        assertEquals(256, hist.b.size)
        assertEquals(256, hist.luma.size)
        assertEquals(2, hist.r[200])
        assertEquals(1, hist.g[220])
        assertEquals(1, hist.b[30])
        assertEquals(0, hist.r[50])
        assertTrue(hist.maxCount >= 2)
    }

    @Test
    fun losslessJpegExifStripRemovesApp1App13ComWhilePreservingJfifIccAndScanData() {
        fun buildSegment(marker: Int, payload: ByteArray): ByteArray {
            val out = ByteArrayOutputStream()
            out.write(0xFF)
            out.write(marker)
            val len = payload.size + 2
            out.write((len ushr 8) and 0xFF)
            out.write(len and 0xFF)
            out.write(payload)
            return out.toByteArray()
        }

        val jfifPayload = byteArrayOf('J'.code.toByte(), 'F'.code.toByte(), 'I'.code.toByte(), 'F'.code.toByte(), 0, 1, 1, 0, 0, 1, 0, 1, 0, 0)
        val exifPayload = "Exif\u0000\u0000GPS_SECRET_COORDS".toByteArray(Charsets.US_ASCII)
        val iccPayload = "ICC_PROFILE\u0000\u0001\u0001SRGB".toByteArray(Charsets.US_ASCII)
        val iptcPayload = "IPTC_METADATA_BLOCK\u0000SECRET".toByteArray(Charsets.US_ASCII)
        val commentPayload = "Private camera note".toByteArray(Charsets.US_ASCII)
        val dqtPayload = ByteArray(8) { 0x10 }
        val sosEntropy = byteArrayOf(0x00, 0x06, 0x01, 0x11, 0x22, 0x33, 0x44, 0xFF.toByte(), 0xD9.toByte())

        val jpeg = ByteArrayOutputStream().apply {
            write(0xFF); write(0xD8) // SOI
            write(buildSegment(0xE0, jfifPayload)) // APP0 JFIF (keep)
            write(buildSegment(0xE1, exifPayload)) // APP1 EXIF (strip)
            write(buildSegment(0xE2, iccPayload))  // APP2 ICC_PROFILE (keep)
            write(buildSegment(0xED, iptcPayload)) // APP13 IPTC (strip)
            write(buildSegment(0xFE, commentPayload)) // COM (strip)
            write(buildSegment(0xDB, dqtPayload))  // DQT (keep)
            write(0xFF); write(0xDA)               // SOS
            write(sosEntropy)
        }.toByteArray()

        assertTrue(PhotoViewerAlgorithms.hasJpegExifOrMetadata(jpeg))
        val stripped = PhotoViewerAlgorithms.stripJpegExifLossless(jpeg)
        assertFalse(PhotoViewerAlgorithms.hasJpegExifOrMetadata(stripped))

        val strippedStr = String(stripped, Charsets.ISO_8859_1)
        assertTrue(strippedStr.contains("JFIF"))
        assertTrue(strippedStr.contains("ICC_PROFILE"))
        assertFalse(strippedStr.contains("GPS_SECRET_COORDS"))
        assertFalse(strippedStr.contains("IPTC_METADATA_BLOCK"))
        assertFalse(strippedStr.contains("Private camera note"))
        // Verify SOI and trailing SOS..EOI scan bytes are preserved verbatim
        assertEquals(0xFF, stripped[0].toInt() and 0xFF)
        assertEquals(0xD8, stripped[1].toInt() and 0xFF)
        assertEquals(0xFF, stripped[stripped.size - 2].toInt() and 0xFF)
        assertEquals(0xD9, stripped[stripped.size - 1].toInt() and 0xFF)
        assertArrayEquals(sosEntropy, stripped.copyOfRange(stripped.size - sosEntropy.size, stripped.size))

        // Non-JPEG bytes must pass through safely untouched
        val pngStub = byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(), 1, 2, 3)
        assertArrayEquals(pngStub, PhotoViewerAlgorithms.stripJpegExifLossless(pngStub))
    }

    @Test
    fun collageLayoutMathCoversAllTemplatesWithinNormalizedBounds() {
        for (tpl in CollageTemplateId.entries) {
            val (cells, aspect) = PhotoViewerAlgorithms.computeCollageCells(tpl)
            assertEquals(tpl.cellCount, cells.size)
            assertTrue("Aspect ratio must be positive for $tpl", aspect > 0f)
            var totalArea = 0.0
            for (c in cells) {
                assertTrue(c.x >= -0.0001f && c.y >= -0.0001f)
                assertTrue(c.w > 0f && c.h > 0f)
                assertTrue(c.x + c.w <= 1.001f)
                assertTrue(c.y + c.h <= 1.001f)
                totalArea += c.w.toDouble() * c.h.toDouble()
            }
            assertTrue("Total cell area for $tpl should fill canvas (~1.0)", totalArea in 0.98..1.02)
        }

        val (stripCells, stripAspect) = PhotoViewerAlgorithms.computeCollageCells(CollageTemplateId.VERTICAL_STRIP)
        assertEquals(4, stripCells.size)
        assertTrue(stripAspect < 0.6f)
        assertEquals(0f, stripCells[0].y, 0.001f)
        assertEquals(0.75f, stripCells[3].y, 0.001f)
    }

    @Test
    fun gif89aEncoderProducesValidMultiFrameStreamAndInspectsBackCleanly() {
        val w = 16
        val h = 12
        val frame1 = ByteArray(w * h * 4)
        val frame2 = ByteArray(w * h * 4)
        val frame3 = ByteArray(w * h * 4)
        for (i in 0 until w * h) {
            val o = i * 4
            frame1[o] = 255.toByte(); frame1[o + 1] = 0; frame1[o + 2] = 0; frame1[o + 3] = 255.toByte()
            frame2[o] = 0; frame2[o + 1] = 200.toByte(); frame2[o + 2] = 50; frame2[o + 3] = 255.toByte()
            frame3[o] = 30; frame3[o + 1] = 60; frame3[o + 2] = 240.toByte(); frame3[o + 3] = 255.toByte()
        }

        val gif = PhotoViewerAlgorithms.encodeAnimatedGif89a(
            framesRgba = listOf(frame1, frame2, frame3),
            width = w,
            height = h,
            delayMs = 180,
            loopCount = 0
        )

        // Header GIF89a & trailer 0x3B
        assertEquals("GIF89a", String(gif, 0, 6, Charsets.US_ASCII))
        assertEquals(w, (gif[6].toInt() and 0xFF) or ((gif[7].toInt() and 0xFF) shl 8))
        assertEquals(h, (gif[8].toInt() and 0xFF) or ((gif[9].toInt() and 0xFF) shl 8))
        assertEquals(0x3B, gif.last().toInt() and 0xFF)
        assertTrue(String(gif, Charsets.ISO_8859_1).contains("NETSCAPE2.0"))

        // Round-trip via pure-Kotlin binary GIF frame inspector
        val parsed = PhotoViewerAlgorithms.inspectGifFrames(gif)
        assertEquals(3, parsed.size)
        for (idx in 0 until 3) {
            assertEquals(idx, parsed[idx].index)
            assertEquals(180, parsed[idx].delayMs)
            assertEquals(w, parsed[idx].width)
            assertEquals(h, parsed[idx].height)
        }
    }

    @Test
    fun animatedWebpHeaderDetectionDistinguishesStaticAndAnimated() {
        val animatedWebp = ByteArrayOutputStream().apply {
            write("RIFF".toByteArray(Charsets.US_ASCII))
            write(byteArrayOf(30, 0, 0, 0))
            write("WEBP".toByteArray(Charsets.US_ASCII))
            write("VP8X".toByteArray(Charsets.US_ASCII))
            write(byteArrayOf(10, 0, 0, 0))
            write(byteArrayOf(0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0)) // Animation flag bit 0x02 set
        }.toByteArray()

        val staticWebp = ByteArrayOutputStream().apply {
            write("RIFF".toByteArray(Charsets.US_ASCII))
            write(byteArrayOf(30, 0, 0, 0))
            write("WEBP".toByteArray(Charsets.US_ASCII))
            write("VP8X".toByteArray(Charsets.US_ASCII))
            write(byteArrayOf(10, 0, 0, 0))
            write(byteArrayOf(0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0)) // Animation flag cleared
        }.toByteArray()

        assertTrue(PhotoViewerAlgorithms.isAnimatedWebp(animatedWebp))
        assertFalse(PhotoViewerAlgorithms.isAnimatedWebp(staticWebp))
    }
}
