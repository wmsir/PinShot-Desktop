import XCTest
@testable import PinShotCore

final class PhotoViewerCoreTests: XCTestCase {

    func testNaturalSortAndAlbumFilter() {
        XCTAssertEqual(PhotoViewerAlgorithms.compareNaturalNames("IMG_2.JPG", "IMG_10.JPG"), .orderedAscending)
        let items = [
            PhotoViewerAlbumItem(id: "1", sourceKey: "k1", displayName: "img10.jpg", albumName: "相机", formatLabel: "JPG", sizeBytes: 500, modifiedSec: 200),
            PhotoViewerAlbumItem(id: "2", sourceKey: "k2", displayName: "img2.png", albumName: "截屏", formatLabel: "PNG", sizeBytes: 1500, modifiedSec: 100),
            PhotoViewerAlbumItem(id: "3", sourceKey: "k3", displayName: "img1.heic", albumName: "相机", formatLabel: "HEIC", sizeBytes: 200, modifiedSec: 300)
        ]
        let sorted = PhotoViewerAlgorithms.sortAndFilterAlbum(items: items, sortField: .name, ascending: true)
        XCTAssertEqual(sorted.map(\.displayName), ["img1.heic", "img2.png", "img10.jpg"])

        let favs = PhotoViewerAlgorithms.sortAndFilterAlbum(
            items: items,
            sortField: .size,
            ascending: false,
            favoritesOnly: true,
            favoriteKeys: ["k2"]
        )
        XCTAssertEqual(favs.count, 1)
        XCTAssertEqual(favs.first?.displayName, "img2.png")
    }

    func testDhashAndDuplicateClustering() {
        let w = 32, h = 32
        var gradA = [UInt8](repeating: 255, count: w * h * 4)
        var gradB = [UInt8](repeating: 255, count: w * h * 4)
        for y in 0..<h {
            for x in 0..<w {
                let o = (y * w + x) * 4
                let v = UInt8(min(255, x * 8))
                gradA[o] = v; gradA[o + 1] = v; gradA[o + 2] = v
                let inv = UInt8(255 - Int(v))
                gradB[o] = inv; gradB[o + 1] = inv; gradB[o + 2] = inv
            }
        }
        let hA = PhotoViewerAlgorithms.computeRgbaDhash(rgba: Data(gradA), width: w, height: h)
        let hB = PhotoViewerAlgorithms.computeRgbaDhash(rgba: Data(gradB), width: w, height: h)
        XCTAssertEqual(PhotoViewerAlgorithms.dhashHammingDistance(hA, hA), 0)
        XCTAssertGreaterThanOrEqual(PhotoViewerAlgorithms.dhashHammingDistance(hA, hB), 48)

        let clusters = PhotoViewerAlgorithms.groupDuplicates(probes: [
            DuplicateProbe(id: "1", sourceKey: "k1", displayName: "small.jpg", width: 800, height: 600, sizeBytes: 100_000, sha256: "s1", dhash: hA),
            DuplicateProbe(id: "2", sourceKey: "k2", displayName: "large.jpg", width: 4000, height: 3000, sizeBytes: 2_000_000, sha256: "s2", dhash: hA),
            DuplicateProbe(id: "3", sourceKey: "k3", displayName: "other.jpg", width: 1200, height: 900, sizeBytes: 300_000, sha256: "s3", dhash: hB)
        ], maxHamming: 4)
        XCTAssertEqual(clusters.count, 1)
        XCTAssertEqual(clusters[0].items.first?.displayName, "large.jpg")
    }

    func testSmartCutoutAndMagicEraserGradientHealing() {
        let w = 24, h = 24
        var bytes = [UInt8](repeating: 255, count: w * h * 4)
        for y in 8..<16 {
            for x in 8..<16 {
                let o = (y * w + x) * 4
                bytes[o] = 20; bytes[o + 1] = 60; bytes[o + 2] = 180; bytes[o + 3] = 255
            }
        }
        let cutout = PhotoViewerAlgorithms.applySmartCutoutRgba(
            rgba: Data(bytes), width: w, height: h, tolerance: 40, feather: 10, replaceRgb: (217, 45, 32)
        )
        XCTAssertEqual(cutout[0], 217)
        XCTAssertEqual(cutout[1], 45)
        XCTAssertEqual(cutout[(12 * w + 12) * 4 + 2], 180)

        let gw = 20, gh = 20
        var grad = [UInt8](repeating: 255, count: gw * gh * 4)
        for y in 0..<gh {
            for x in 0..<gw {
                let o = (y * gw + x) * 4
                let v = UInt8((x * 200) / (gw - 1))
                grad[o] = v; grad[o + 1] = v; grad[o + 2] = v
            }
        }
        for y in 6..<14 {
            for x in 6..<14 {
                let o = (y * gw + x) * 4
                grad[o] = 255; grad[o + 1] = 0; grad[o + 2] = 0
            }
        }
        let healed = PhotoViewerAlgorithms.applyMagicEraserRgba(rgba: Data(grad), width: gw, height: gh, rx: 6, ry: 6, rw: 8, rh: 8)
        XCTAssertGreaterThan(healed[(10 * gw + 12) * 4], healed[(10 * gw + 7) * 4])
    }

    func testHistogramMinimapCollageRenameAndExif() {
        let px = Data([255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 128, 128, 128, 255])
        let hist = PhotoViewerAlgorithms.computeHistogram(rgba: px, width: 2, height: 2)
        XCTAssertEqual(hist.r[255], 1)
        XCTAssertEqual(hist.g[255], 1)
        XCTAssertEqual(hist.b[255], 1)

        XCTAssertFalse(PhotoViewerAlgorithms.computeMinimapViewport(scale: 1.0, offsetX: 0, offsetY: 0, stageW: 400, stageH: 600).visible)
        XCTAssertTrue(PhotoViewerAlgorithms.computeMinimapViewport(scale: 2.5, offsetX: 0, offsetY: 0, stageW: 400, stageH: 600).visible)
        XCTAssertEqual(PhotoViewerAlgorithms.computeCollageCells(template: .grid3x3).0.count, 9)
        XCTAssertEqual(IdPhotoPreset.oneInch.widthPx, 295)

        let renames = PhotoViewerAlgorithms.previewBatchRename(fileNames: ["A.jpg", "B.png"], enabled: true, prefix: "Trip", startIndex: 1, padDigits: 3, ext: "jpg")
        XCTAssertEqual(renames[0].after, "Trip_001.jpg")
        XCTAssertEqual(renames[1].after, "Trip_002.jpg")

        let summary = PhotoViewerAlgorithms.formatExifSummary(
            item: PhotoViewerAlbumItem(id: "1", sourceKey: "k", displayName: "DSC01.HEIC", width: 4032, height: 3024),
            exif: PhotoExifInfo(hasExif: true, cameraMake: "Apple", cameraModel: "iPhone 16 Pro", fNumber: "f/1.8", iso: "100")
        )
        XCTAssertTrue(summary.contains("Apple iPhone 16 Pro"))
        XCTAssertTrue(summary.contains("ISO 100"))
    }

    func testLosslessJpegExifStripPreservesJfifIccAndScanData() {
        func makeSeg(_ marker: UInt8, _ payload: [UInt8]) -> [UInt8] {
            let len = payload.count + 2
            return [0xFF, marker, UInt8((len >> 8) & 0xFF), UInt8(len & 0xFF)] + payload
        }

        let jfif = Array("JFIF\0".utf8) + [1, 1, 0, 0, 1, 0, 1, 0, 0]
        let exif = Array("Exif\0\0GPS_PRIVATE_TAG".utf8)
        let icc = Array("ICC_PROFILE\0".utf8) + [1, 1, 0x53, 0x52, 0x47, 0x42]
        let iptc = Array("IPTC_TAG_BLOCK\0PRIVATE".utf8)
        let comment = Array("Secret camera note".utf8)
        let dqt = [UInt8](repeating: 0x10, count: 8)
        let scanTail: [UInt8] = [0x00, 0x06, 0x01, 0x11, 0x22, 0x33, 0x44, 0xFF, 0xD9]

        var raw: [UInt8] = [0xFF, 0xD8]
        raw += makeSeg(0xE0, jfif)
        raw += makeSeg(0xE1, exif)
        raw += makeSeg(0xE2, icc)
        raw += makeSeg(0xED, iptc)
        raw += makeSeg(0xFE, comment)
        raw += makeSeg(0xDB, dqt)
        raw += [0xFF, 0xDA]
        raw += scanTail

        let jpegData = Data(raw)
        XCTAssertTrue(PhotoViewerAlgorithms.hasJpegExifOrMetadata(jpegData))

        let stripped = PhotoViewerAlgorithms.stripJpegExifLossless(jpegData)
        XCTAssertFalse(PhotoViewerAlgorithms.hasJpegExifOrMetadata(stripped))

        let text = String(decoding: stripped, as: UTF8.self)
        XCTAssertTrue(text.contains("JFIF"))
        XCTAssertTrue(text.contains("ICC_PROFILE"))
        XCTAssertFalse(text.contains("GPS_PRIVATE_TAG"))
        XCTAssertFalse(text.contains("IPTC_TAG_BLOCK"))
        XCTAssertFalse(text.contains("Secret camera note"))
        XCTAssertEqual(Array(stripped.suffix(scanTail.count)), scanTail)

        let nonJpeg = Data([0x89, 0x50, 0x4E, 0x47, 0x01, 0x02])
        XCTAssertEqual(PhotoViewerAlgorithms.stripJpegExifLossless(nonJpeg), nonJpeg)
    }

    func testCollageTemplatesIncludeVerticalStripAndReclaimableStorageMath() {
        for tpl in CollageTemplateId.allCases {
            let (cells, aspect) = PhotoViewerAlgorithms.computeCollageCells(template: tpl)
            XCTAssertEqual(cells.count, tpl.cellCount)
            XCTAssertGreaterThan(aspect, 0)
            var area = 0.0
            for c in cells {
                XCTAssertGreaterThanOrEqual(c.x, -0.0001)
                XCTAssertGreaterThanOrEqual(c.y, -0.0001)
                XCTAssertLessThanOrEqual(c.x + c.w, 1.001)
                XCTAssertLessThanOrEqual(c.y + c.h, 1.001)
                area += c.w * c.h
            }
            XCTAssertGreaterThan(area, 0.98)
            XCTAssertLessThan(area, 1.02)
        }

        let (stripCells, stripAspect) = PhotoViewerAlgorithms.computeCollageCells(template: .verticalStrip)
        XCTAssertEqual(stripCells.count, 4)
        XCTAssertLessThan(stripAspect, 0.6)

        let clusters = [
            DuplicateCluster(
                id: "dup_1",
                exactMatch: false,
                similarityPct: 95,
                items: [
                    DuplicateProbe(id: "1", sourceKey: "k1", displayName: "hi.jpg", width: 4000, height: 3000, sizeBytes: 3_000_000, sha256: "a", dhash: 1),
                    DuplicateProbe(id: "2", sourceKey: "k2", displayName: "mid.jpg", width: 1600, height: 1200, sizeBytes: 600_000, sha256: "b", dhash: 1),
                    DuplicateProbe(id: "3", sourceKey: "k3", displayName: "low.jpg", width: 800, height: 600, sizeBytes: 150_000, sha256: "c", dhash: 1)
                ]
            )
        ]
        XCTAssertEqual(PhotoViewerAlgorithms.computeDuplicateReclaimableBytes(clusters: clusters), 750_000)

        let pxWithAlpha = Data([
            180, 20, 40, 255,
            180, 20, 40, 255,
            99, 99, 99, 0
        ])
        let hist = PhotoViewerAlgorithms.computeHistogram(rgba: pxWithAlpha, width: 3, height: 1)
        XCTAssertEqual(hist.r[180], 2)
        XCTAssertEqual(hist.r[99], 0)
    }

    func testOfflineVisionAiSuperResGuidedMattingExemplarEraserAndOldPhotoRestore() {
        let w = 20, h = 20
        var img = [UInt8](repeating: 240, count: w * h * 4)
        for y in 0..<h {
            for x in 0..<w {
                let o = (y * w + x) * 4
                let inBox = x >= 6 && x < 14 && y >= 6 && y < 14
                img[o] = inBox ? 30 : 235
                img[o + 1] = inBox ? 80 : 235
                img[o + 2] = inBox ? 190 : 235
                img[o + 3] = 255
            }
        }

        // 1) 2x and 4x Edge-Preserving Super-Resolution
        let sr2 = PhotoViewerAlgorithms.applySuperResolutionRgba(rgba: Data(img), width: w, height: h, scaleFactor: 2, detailStrength: 0.6)
        XCTAssertEqual(sr2.width, w * 2)
        XCTAssertEqual(sr2.height, h * 2)
        XCTAssertEqual(sr2.data.count, sr2.width * sr2.height * 4)

        let sr4 = PhotoViewerAlgorithms.applySuperResolutionRgba(rgba: Data(img), width: w, height: h, scaleFactor: 4, detailStrength: 0.6)
        XCTAssertEqual(sr4.width, w * 4)
        XCTAssertEqual(sr4.height, h * 4)

        // 2) Guided-Filter Hair/Subject Matting
        var coarse = [UInt8](repeating: 0, count: w * h)
        for y in 6..<14 {
            for x in 6..<14 { coarse[y * w + x] = 255 }
        }
        let matted = PhotoViewerAlgorithms.applyGuidedFilterMattingRgba(
            rgba: Data(img),
            width: w,
            height: h,
            coarseMask: coarse,
            radius: 2,
            epsilon: 0.002,
            replaceRgb: (67, 142, 219)
        )
        XCTAssertEqual(matted[0], 67)
        XCTAssertEqual(matted[1], 142)
        XCTAssertEqual(matted[(10 * w + 10) * 4], 30)

        // 3) Exemplar Patch-Matching Smart Eraser
        var striped = [UInt8](repeating: 255, count: 24 * 24 * 4)
        for y in 0..<24 {
            for x in 0..<24 {
                let o = (y * 24 + x) * 4
                let v: UInt8 = ((x + y) % 2 == 0) ? 190 : 210
                striped[o] = v; striped[o + 1] = v; striped[o + 2] = v; striped[o + 3] = 255
            }
        }
        for y in 9..<15 {
            for x in 9..<15 {
                let o = (y * 24 + x) * 4
                striped[o] = 255; striped[o + 1] = 0; striped[o + 2] = 0
            }
        }
        let erased = PhotoViewerAlgorithms.applyExemplarSmartEraserRgba(rgba: Data(striped), width: 24, height: 24, rx: 9, ry: 9, rw: 6, rh: 6)
        let centerOff = (12 * 24 + 12) * 4
        XCTAssertGreaterThanOrEqual(erased[centerOff], 180)
        XCTAssertGreaterThanOrEqual(erased[centerOff + 1], 180, "Red blemish must be replaced by surrounding neutral texture")

        // 4) Old-Photo Crease/Scratch Restoration & Smart Colorize
        let ow = 28, oh = 28
        var oldPhoto = [UInt8](repeating: 140, count: ow * oh * 4)
        for y in 0..<oh {
            for x in 0..<ow {
                let o = (y * ow + x) * 4
                let g = UInt8(80 + (y * 120) / oh)
                oldPhoto[o] = g; oldPhoto[o + 1] = g; oldPhoto[o + 2] = g; oldPhoto[o + 3] = 255
            }
        }
        // Sharp white 1px crease at x = 14
        for y in 4..<24 {
            let o = (y * ow + 14) * 4
            oldPhoto[o] = 254; oldPhoto[o + 1] = 254; oldPhoto[o + 2] = 254
        }
        let restored = PhotoViewerAlgorithms.restoreAndColorizeOldPhotoRgba(
            rgba: Data(oldPhoto),
            width: ow,
            height: oh,
            repairScratches: true,
            colorize: true,
            warmth: 0.2
        )
        let creaseSampleOff = (14 * ow + 14) * 4
        XCTAssertLessThan(restored[creaseSampleOff], 235, "Bright white crease line must be healed")
        // Colorized midtone pixel should have non-zero chroma (R != B)
        let midOff = (12 * ow + 12) * 4
        XCTAssertNotEqual(restored[midOff], restored[midOff + 2])
    }

    func testMultiSize300DpiA4PrintComposerAndGpsStarColorGalleryFilters() {
        for preset in PhotoPrintLayoutPreset.allCases {
            let layout = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
                preset: preset,
                copiesCount: preset.maxSlotsPerPage,
                includeCropMarks: true
            )
            XCTAssertEqual(layout.slots.count, preset.maxSlotsPerPage)
            for slot in layout.slots {
                XCTAssertGreaterThanOrEqual(slot.xPx, 0)
                XCTAssertGreaterThanOrEqual(slot.yPx, 0)
                XCTAssertLessThanOrEqual(slot.xPx + slot.widthPx, Double(A4PrintSheetLayout.a4WidthPx))
                XCTAssertLessThanOrEqual(slot.yPx + slot.heightPx, Double(A4PrintSheetLayout.a4HeightPx))
            }
            if preset != .fullA4 {
                XCTAssertEqual(layout.cropMarks.count, layout.slots.count * 8)
            }
        }

        let items = [
            PhotoViewerAlbumItem(id: "1", sourceKey: "sh1", displayName: "bund1.jpg", gpsLat: 31.235, gpsLon: 121.490),
            PhotoViewerAlbumItem(id: "2", sourceKey: "sh2", displayName: "bund2.jpg", gpsLat: 31.228, gpsLon: 121.475),
            PhotoViewerAlbumItem(id: "3", sourceKey: "bj1", displayName: "palace.jpg", gpsLat: 39.916, gpsLon: 116.397)
        ]
        let clusters = PhotoViewerAlgorithms.clusterPhotosByGpsLocation(items: items)
        XCTAssertEqual(clusters.count, 2)
        XCTAssertEqual(clusters[0].label, "上海")
        XCTAssertEqual(clusters[0].itemKeys.count, 2)
        XCTAssertEqual(clusters[1].label, "北京")

        let ratings = ["sh1": 5, "sh2": 3, "bj1": 4]
        let tags: [String: PhotoColorTag] = ["sh1": .red, "sh2": .blue, "bj1": .red]
        let filtered = PhotoViewerAlgorithms.sortAndFilterAlbum(
            items: items,
            sortField: .rating,
            ascending: false,
            minStarRating: 4,
            colorTagFilter: .red,
            ratingsByKey: ratings,
            colorTagsByKey: tags
        )
        XCTAssertEqual(filtered.map(\.sourceKey), ["sh1", "bj1"])
    }
}
