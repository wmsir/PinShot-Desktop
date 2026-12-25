package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.EraserBrushStroke
import cn.fwpt.pinshot.mobile.core.NormalizedBrushPoint
import cn.fwpt.pinshot.mobile.core.PhotoColorTag
import cn.fwpt.pinshot.mobile.core.PhotoPrintSizePreset
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlbumItem
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import cn.fwpt.pinshot.mobile.core.ViewerSortField
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class PhotoViewerSectionTwoUnitTest {

    @Test
    fun superResolution2xAnd4xPreservesSharpEdgesWithoutHaloOvershoot() {
        val w = 20
        val h = 16
        val src = ByteArray(w * h * 4)
        for (y in 0 until h) {
            for (x in 0 until w) {
                val v = if (x < 10) 32 else 224
                val o = (y * w + x) * 4
                src[o] = v.toByte()
                src[o + 1] = v.toByte()
                src[o + 2] = v.toByte()
                src[o + 3] = 255.toByte()
            }
        }

        val (sr2, w2, h2) = PhotoViewerAlgorithms.superResolveEdgePreservingRgba(src, w, h, scaleFactor = 2, detailStrength = 0.75f)
        assertEquals(40, w2)
        assertEquals(32, h2)
        assertEquals(40 * 32 * 4, sr2.size)
        // Left plateau stays dark (~32) and right plateau stays bright (~224) with sharp transition
        val leftVal = sr2[(16 * w2 + 4) * 4].toInt() and 0xFF
        val rightVal = sr2[(16 * w2 + 35) * 4].toInt() and 0xFF
        assertEquals(32, leftVal)
        assertEquals(224, rightVal)

        val (sr4, w4, h4) = PhotoViewerAlgorithms.superResolveEdgePreservingRgba(src, w, h, scaleFactor = 4, detailStrength = 0.65f)
        assertEquals(80, w4)
        assertEquals(64, h4)
        assertEquals(80 * 64 * 4, sr4.size)
    }

    @Test
    fun guidedFilterSubjectCutoutExtractsFineEdgesAndSwapsIdBackdrop() {
        val w = 32
        val h = 32
        val rgba = ByteArray(w * h * 4)
        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                val inSubject = x in 10..21 && y in 8..25
                val isHairFringe = (x == 9 || x == 22) && y in 10..18
                when {
                    inSubject -> {
                        rgba[o] = 45; rgba[o + 1] = 60; rgba[o + 2] = 90; rgba[o + 3] = 255.toByte()
                    }
                    isHairFringe -> {
                        // Semi-blended fine hair strand against white studio background
                        rgba[o] = 150.toByte(); rgba[o + 1] = 155.toByte(); rgba[o + 2] = 168.toByte(); rgba[o + 3] = 255.toByte()
                    }
                    else -> {
                        rgba[o] = 248.toByte(); rgba[o + 1] = 248.toByte(); rgba[o + 2] = 250.toByte(); rgba[o + 3] = 255.toByte()
                    }
                }
            }
        }

        // Transparent PNG cutout
        val transparent = PhotoViewerAlgorithms.guidedFilterSubjectCutoutRgba(
            rgba, w, h, tolerance = 42, guideRadius = 3, replaceRgb = null
        )
        assertEquals(0, transparent[3].toInt() and 0xFF) // Outer background corner alpha == 0
        val subjectAlpha = transparent[(16 * w + 16) * 4 + 3].toInt() and 0xFF
        assertEquals(255, subjectAlpha)

        // Classic ID-Blue backdrop swap
        val idBlue = PhotoViewerAlgorithms.guidedFilterSubjectCutoutRgba(
            rgba, w, h, tolerance = 42, guideRadius = 3, replaceRgb = intArrayOf(67, 142, 219)
        )
        assertEquals(67, idBlue[0].toInt() and 0xFF)
        assertEquals(142, idBlue[1].toInt() and 0xFF)
        assertEquals(219, idBlue[2].toInt() and 0xFF)
    }

    @Test
    fun exemplarPatchInpaintHealsBothRectAndBrushStrokesWithSurroundingTexture() {
        val w = 32
        val h = 32
        val img = ByteArray(w * h * 4)
        // Checker/stripe background texture around [70..110]
        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                val tex = if ((x + y) % 2 == 0) 84 else 96
                img[o] = tex.toByte(); img[o + 1] = (tex + 10).toByte(); img[o + 2] = (tex + 18).toByte(); img[o + 3] = 255.toByte()
            }
        }
        // Bright red watermark defect inside (13..17, 13..17)
        for (y in 13..17) {
            for (x in 13..17) {
                val o = (y * w + x) * 4
                img[o] = 250.toByte(); img[o + 1] = 10; img[o + 2] = 10
            }
        }

        val rectHealed = PhotoViewerAlgorithms.exemplarEraseRectRgba(img, w, h, 13, 13, 5, 5, patchRadius = 2, searchRadius = 10)
        val centerR = rectHealed[(15 * w + 15) * 4].toInt() and 0xFF
        assertTrue("Expected texture R in 75..105, got $centerR", centerR in 75..105)

        val brushHealed = PhotoViewerAlgorithms.exemplarEraseBrushStrokesRgba(
            img,
            w,
            h,
            strokes = listOf(
                EraserBrushStroke(
                    points = listOf(NormalizedBrushPoint(0.38f, 0.48f), NormalizedBrushPoint(0.58f, 0.48f)),
                    radiusNorm = 0.12f
                )
            ),
            patchRadius = 2,
            searchRadius = 10
        )
        val brushCenterR = brushHealed[(15 * w + 15) * 4].toInt() and 0xFF
        assertTrue("Expected brush-healed R in 75..105, got $brushCenterR", brushCenterR in 75..105)
    }

    @Test
    fun oldPhotoRestorationHealsCreaseAndSynthesizesNaturalColor() {
        val w = 36
        val h = 36
        val aged = ByteArray(w * h * 4)
        for (y in 0 until h) {
            for (x in 0 until w) {
                val o = (y * w + x) * 4
                // Faded low-contrast grayscale (upper sky brighter, lower darker)
                val baseGray = if (y < 14) 176 else 118
                aged[o] = baseGray.toByte()
                aged[o + 1] = (baseGray - 4).toByte()
                aged[o + 2] = (baseGray - 12).toByte()
                aged[o + 3] = 255.toByte()
            }
        }
        // Sharp white paper fold crease down column x = 18
        for (y in 4 until h - 4) {
            val o = (y * w + 18) * 4
            aged[o] = 252.toByte(); aged[o + 1] = 252.toByte(); aged[o + 2] = 252.toByte()
        }

        val restored = PhotoViewerAlgorithms.restoreAndColorizeOldPhotoRgba(
            aged,
            w,
            h,
            removeCreasesAndScratches = true,
            colorizeStrength = 0.90f,
            contrastRestore = 0.70f
        )
        // 1. Crease at (18, 24) should be healed close to neighboring column (15, 24)
        val healedCreaseLuma = (restored[(24 * w + 18) * 4].toInt() and 0xFF)
        val flankLuma = (restored[(24 * w + 15) * 4].toInt() and 0xFF)
        assertTrue("Crease should be healed close to flank: $healedCreaseLuma vs $flankLuma", abs(healedCreaseLuma - flankLuma) <= 24)

        // 2. Colorization produces non-zero natural RGB channel separation (sky blue vs mid-frame warmth)
        val skyOff = (5 * w + 10) * 4
        val skyR = restored[skyOff].toInt() and 0xFF
        val skyB = restored[skyOff + 2].toInt() and 0xFF
        assertTrue("Sky blue channel ($skyB) should exceed red ($skyR) after colorization", skyB > skyR)
    }

    @Test
    fun multiSize300DpiA4PrintLayoutCoversAllFivePresetsAndCropMarks() {
        val oneInch = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            PhotoPrintSizePreset.ONE_INCH, photoCount = 1, fillFirstPageWhenSingle = true, includeCropMarks = true
        )
        assertEquals(300, oneInch.dpi)
        assertEquals(2480, oneInch.pageWidthPx)
        assertEquals(3508, oneInch.pageHeightPx)
        assertEquals(25, oneInch.placements.size)
        assertEquals(25 * 8, oneInch.cropMarks.size)

        val twoInch = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(PhotoPrintSizePreset.TWO_INCH, photoCount = 1)
        assertEquals(16, twoInch.slotsPerPage)

        val fiveInch = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(PhotoPrintSizePreset.FIVE_INCH, photoCount = 4, fillFirstPageWhenSingle = false)
        assertEquals(4, fiveInch.slotsPerPage)
        assertEquals(1, fiveInch.pageCount)

        val sixInch = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(PhotoPrintSizePreset.SIX_INCH, photoCount = 3, fillFirstPageWhenSingle = false)
        assertEquals(2, sixInch.slotsPerPage)
        assertEquals(2, sixInch.pageCount)
        assertTrue(sixInch.placements.first().rotate90ForFit)

        val nineGrid = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(PhotoPrintSizePreset.NINE_GRID, photoCount = 9, fillFirstPageWhenSingle = false)
        assertEquals(9, nineGrid.slotsPerPage)
        assertEquals(1, nineGrid.pageCount)
    }

    @Test
    fun albumGridSupportsStarRatingsColorTagsAndExifGpsClusters() {
        val items = listOf(
            PhotoViewerAlbumItem("1", "u://hz1", "westlake_1.jpg", "Travel", "JPG", 1000, 100),
            PhotoViewerAlbumItem("2", "u://hz2", "westlake_2.jpg", "Travel", "JPG", 1200, 200),
            PhotoViewerAlbumItem("3", "u://sh1", "bund_1.jpg", "Travel", "JPG", 1500, 300)
        )
        val ratings = mapOf("u://hz1" to 5, "u://hz2" to 3, "u://sh1" to 4)
        val tags = mapOf("u://hz1" to PhotoColorTag.GREEN, "u://sh1" to PhotoColorTag.GREEN, "u://hz2" to PhotoColorTag.RED)
        val gpsClusters = PhotoViewerAlgorithms.clusterPhotosByGps(
            mapOf(
                "u://hz1" to (30.2580 to 120.1480),
                "u://hz2" to (30.2620 to 120.1520),
                "u://sh1" to (31.2397 to 121.4998)
            )
        )
        assertEquals(2, gpsClusters.size)
        val hzCluster = gpsClusters.first { "u://hz1" in it.uriStrings }
        assertTrue(hzCluster.label.contains("杭州"))
        assertEquals(2, hzCluster.uriStrings.size)

        val filtered = PhotoViewerAlgorithms.sortAndFilterAlbum(
            items = items,
            sortField = ViewerSortField.RATING,
            ascending = false,
            minStarRating = 4,
            ratingsByUri = ratings,
            colorTagFilter = PhotoColorTag.GREEN,
            colorTagsByUri = tags,
            gpsClusterUris = hzCluster.uriStrings
        )
        assertEquals(1, filtered.size)
        assertEquals("westlake_1.jpg", filtered.first().displayName)
    }
}
