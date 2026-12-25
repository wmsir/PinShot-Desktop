package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.CollageTemplateId
import cn.fwpt.pinshot.mobile.core.DuplicateProbe
import cn.fwpt.pinshot.mobile.core.IdPhotoPreset
import cn.fwpt.pinshot.mobile.core.PhotoExifInfo
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlbumItem
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import cn.fwpt.pinshot.mobile.core.ViewerSortField
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PhotoViewerUnitTest {

    @Test
    fun naturalSortAndAlbumFilterRespectNumericOrderAndFavorites() {
        assertTrue(PhotoViewerAlgorithms.compareNaturalNames("IMG_2.jpg", "IMG_10.jpg") < 0)
        val items = listOf(
            PhotoViewerAlbumItem("1", "content://1", "img10.jpg", "Camera", "JPG", 500, 200),
            PhotoViewerAlbumItem("2", "content://2", "img2.png", "Screenshots", "PNG", 1500, 100),
            PhotoViewerAlbumItem("3", "content://3", "img1.webp", "Camera", "WEBP", 200, 300)
        )
        val sorted = PhotoViewerAlgorithms.sortAndFilterAlbum(items, ViewerSortField.NAME, ascending = true)
        assertEquals(listOf("img1.webp", "img2.png", "img10.jpg"), sorted.map { it.displayName })

        val favOnly = PhotoViewerAlgorithms.sortAndFilterAlbum(
            items,
            ViewerSortField.SIZE,
            ascending = false,
            favoritesOnly = true,
            favoriteUris = setOf("content://2")
        )
        assertEquals(1, favOnly.size)
        assertEquals("img2.png", favOnly[0].displayName)
    }

    @Test
    fun dhashAndDuplicateClusterIdentifyExactAndSimilarPhotos() {
        val w = 32; val h = 32
        val gradA = ByteArray(w * h * 4)
        val gradB = ByteArray(w * h * 4)
        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                val v = ((x * 8) and 0xFF).toByte()
                gradA[o] = v; gradA[o + 1] = v; gradA[o + 2] = v; gradA[o + 3] = 255.toByte()
                val inv = (255 - (x * 8)).coerceIn(0, 255).toByte()
                gradB[o] = inv; gradB[o + 1] = inv; gradB[o + 2] = inv; gradB[o + 3] = 255.toByte()
            }
        }
        val hA = PhotoViewerAlgorithms.computeRgbaDhash(gradA, w, h)
        val hB = PhotoViewerAlgorithms.computeRgbaDhash(gradB, w, h)
        assertEquals(0, PhotoViewerAlgorithms.dhashHammingDistance(hA, hA))
        assertTrue(PhotoViewerAlgorithms.dhashHammingDistance(hA, hB) >= 48)

        val clusters = PhotoViewerAlgorithms.groupDuplicatesByHash(
            listOf(
                DuplicateProbe("1", "u1", "small.jpg", 800, 600, 100_000, "sha1", hA),
                DuplicateProbe("2", "u2", "large.jpg", 4000, 3000, 2_000_000, "sha2", hA),
                DuplicateProbe("3", "u3", "other.jpg", 1200, 900, 300_000, "sha3", hB)
            ),
            maxHamming = 4
        )
        assertEquals(1, clusters.size)
        assertEquals("large.jpg", clusters[0].items.first().displayName)
    }

    @Test
    fun smartCutoutRemovesBorderBackdropAndMagicEraserHealsGradient() {
        val w = 24; val h = 24
        val rgba = ByteArray(w * h * 4) { 255.toByte() }
        for (y in 8 until 16) {
            for (x in 8 until 16) {
                val o = (y * w + x) * 4
                rgba[o] = 20; rgba[o + 1] = 60; rgba[o + 2] = 180.toByte(); rgba[o + 3] = 255.toByte()
            }
        }
        val redId = PhotoViewerAlgorithms.applySmartCutoutRgba(
            rgba, w, h, tolerance = 40, feather = 10, replaceRgb = intArrayOf(217, 45, 32)
        )
        assertEquals(217, redId[0].toInt() and 0xFF)
        assertEquals(45, redId[1].toInt() and 0xFF)
        val centerOff = (12 * w + 12) * 4
        assertEquals(180, redId[centerOff + 2].toInt() and 0xFF)

        // Gradient healing with Magic Eraser
        val gw = 20; val gh = 20
        val grad = ByteArray(gw * gh * 4)
        for (y in 0 until gh) {
            for (x in 0 until gw) {
                val o = (y * gw + x) * 4
                val v = ((x * 200) / (gw - 1)).toByte()
                grad[o] = v; grad[o + 1] = v; grad[o + 2] = v; grad[o + 3] = 255.toByte()
            }
        }
        for (y in 6 until 14) {
            for (x in 6 until 14) {
                val o = (y * gw + x) * 4
                grad[o] = 255.toByte(); grad[o + 1] = 0; grad[o + 2] = 0
            }
        }
        val healed = PhotoViewerAlgorithms.applyMagicEraserRgba(grad, gw, gh, 6, 6, 8, 8)
        val leftR = healed[(10 * gw + 7) * 4].toInt() and 0xFF
        val rightR = healed[(10 * gw + 12) * 4].toInt() and 0xFF
        assertTrue(rightR > leftR)
    }

    @Test
    fun histogramMinimapCollageTemplatesBatchRenameAndExifWork() {
        val px = byteArrayOf(
            255.toByte(), 0, 0, 255.toByte(),
            0, 255.toByte(), 0, 255.toByte(),
            0, 0, 255.toByte(), 255.toByte(),
            128.toByte(), 128.toByte(), 128.toByte(), 255.toByte()
        )
        val hist = PhotoViewerAlgorithms.computeHistogramFromRgba(px, 2, 2)
        assertEquals(1, hist.r[255])
        assertEquals(1, hist.g[255])
        assertEquals(1, hist.b[255])

        assertFalse(PhotoViewerAlgorithms.computeMinimapViewport(1.0f, 0f, 0f, 1000f, 800f).visible)
        val mm = PhotoViewerAlgorithms.computeMinimapViewport(2.5f, 0f, 0f, 1000f, 800f)
        assertTrue(mm.visible)
        assertTrue(mm.w < 0.5f)

        assertEquals(9, PhotoViewerAlgorithms.computeCollageCells(CollageTemplateId.GRID_3X3).first.size)
        assertEquals(295, IdPhotoPreset.ONE_INCH.widthPx)

        val renamed = PhotoViewerAlgorithms.previewBatchRename(
            listOf("A.jpg", "B.png"), true, "Trip", 1, 3, "webp"
        )
        assertEquals("Trip_001.webp", renamed[0].after)
        assertEquals("Trip_002.webp", renamed[1].after)

        val summary = PhotoViewerAlgorithms.formatExifSummary(
            PhotoViewerAlbumItem("1", "u", "DSC01.JPG", "DCIM", "JPG", 2048, 0, 4000, 3000),
            PhotoExifInfo(hasExif = true, cameraMake = "SONY", cameraModel = "A7M4", fNumber = "f/1.8", iso = "200")
        )
        assertTrue(summary.contains("SONY A7M4"))
        assertTrue(summary.contains("ISO 200"))
    }
}
