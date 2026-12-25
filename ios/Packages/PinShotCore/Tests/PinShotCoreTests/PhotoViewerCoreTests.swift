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
}
