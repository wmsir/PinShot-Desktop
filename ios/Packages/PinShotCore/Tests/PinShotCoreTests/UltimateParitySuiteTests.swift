import Foundation
import XCTest
@testable import PinShotCore

final class UltimateParitySuiteTests: XCTestCase {

    // MARK: - Helper to Unpack Both Stored (Method 0) and Deflated (Method 8) ZIP Archives

    private func unpackZipArchive(_ data: Data) -> [String: Data] {
        var entries: [String: Data] = [:]
        let bytes = [UInt8](data)
        var offset = 0

        func readU16(_ pos: Int) -> UInt16 {
            UInt16(bytes[pos]) | (UInt16(bytes[pos + 1]) << 8)
        }
        func readU32(_ pos: Int) -> UInt32 {
            UInt32(bytes[pos])
                | (UInt32(bytes[pos + 1]) << 8)
                | (UInt32(bytes[pos + 2]) << 16)
                | (UInt32(bytes[pos + 3]) << 24)
        }

        while offset + 30 <= bytes.count {
            let sig = readU32(offset)
            if sig != 0x0403_4B50 { break }
            let method = readU16(offset + 8)
            let crc = readU32(offset + 14)
            let compSize = Int(readU32(offset + 18))
            let uncompSize = Int(readU32(offset + 22))
            let nameLen = Int(readU16(offset + 26))
            let extraLen = Int(readU16(offset + 28))
            let nameStart = offset + 30
            let dataStart = nameStart + nameLen + extraLen
            let dataEnd = dataStart + compSize
            guard dataEnd <= bytes.count else {
                XCTFail("ZIP entry bounds exceeded archive size")
                break
            }
            let path = String(bytes: bytes[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
            let rawPayload = Data(bytes[dataStart..<dataEnd])
            let decoded: Data
            if method == 0 {
                decoded = rawPayload
            } else if method == 8 {
                guard let inf = ZipDirectArchiveReader.decompressDeflateZlib(rawPayload, expectedSize: uncompSize) else {
                    XCTFail("Failed to inflate DEFLATE entry \(path)")
                    break
                }
                decoded = inf
            } else {
                XCTFail("Unexpected ZIP method \(method)")
                break
            }
            XCTAssertEqual(decoded.count, uncompSize, "Size mismatch for \(path)")
            XCTAssertEqual(ZipDirectArchiveReader.computeCrc32(decoded), crc, "CRC32 mismatch for \(path)")
            entries[path] = decoded
            offset = dataEnd
        }
        return entries
    }

    // MARK: - 1. Direct .zip / .cbz Archive Reader (Natural Sort + Zero Disk Extraction)

    func testZipDirectArchiveStreamingNaturalSortAndZeroDiskExtraction() throws {
        XCTAssertTrue(ZipDirectArchiveReader.isArchiveExtension("cbz"))
        XCTAssertTrue(ZipDirectArchiveReader.isArchiveExtension(".ZIP"))
        XCTAssertFalse(ZipDirectArchiveReader.isArchiveExtension("pdf"))

        let page1Payload = Data(repeating: 0x5A, count: 900)
        let page2Payload = Data((0..<1200).map { UInt8(($0 / 8) % 251) })
        let page10Payload = Data(repeating: 0xAB, count: 1500)

        let cbzData = ZipDirectArchiveReader.buildDeflatedZipArchive(entries: [
            ("vol1/page_10.jpg", page10Payload),
            ("__MACOSX/._page_1.png", Data(repeating: 0x00, count: 128)),
            ("vol1/page_2.jpg", page2Payload),
            ("vol1/notes.txt", Data("non-image metadata".utf8)),
            ("vol1/page_1.png", page1Payload)
        ])

        // 1. In-memory Central Directory inspection & natural page ordering
        let memIndex = try ZipDirectArchiveReader.inspectArchive(data: cbzData, archiveName: "episode_01.cbz").get()
        XCTAssertEqual(memIndex.archiveName, "episode_01.cbz")
        XCTAssertEqual(memIndex.entries.count, 3)
        XCTAssertEqual(memIndex.entries.map(\.displayName), ["page_1.png", "page_2.jpg", "page_10.jpg"])
        XCTAssertEqual(memIndex.entries[0].compressionMethod, 8)
        XCTAssertLessThan(memIndex.entries[0].compressedSize, page1Payload.count)

        // 2. FileHandle streaming Central Directory & entry reader with zero temp extraction on disk
        let tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("pinshot_cbz_test_\(UUID().uuidString.prefix(8))", isDirectory: true)
        try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tempDir) }

        let archiveURL = tempDir.appendingPathComponent("manga_vol1.cbz")
        try cbzData.write(to: archiveURL, options: .atomic)

        let diskIndex = try ZipDirectArchiveReader.inspectArchive(at: archiveURL).get()
        XCTAssertEqual(diskIndex.entries.map(\.displayName), ["page_1.png", "page_2.jpg", "page_10.jpg"])

        let decodedP1 = try ZipDirectArchiveReader.readEntryData(at: archiveURL, entry: diskIndex.entries[0]).get()
        let decodedP2 = try ZipDirectArchiveReader.readEntryData(at: archiveURL, entry: diskIndex.entries[1]).get()
        let decodedP10 = try ZipDirectArchiveReader.readEntryData(at: archiveURL, entry: diskIndex.entries[2]).get()

        XCTAssertEqual(decodedP1, page1Payload)
        XCTAssertEqual(decodedP2, page2Payload)
        XCTAssertEqual(decodedP10, page10Payload)

        let filesOnDisk = try FileManager.default.contentsOfDirectory(atPath: tempDir.path)
        XCTAssertEqual(filesOnDisk, ["manga_vol1.cbz"], "Archive reader must never extract page files onto disk")
    }

    // MARK: - 2. Multi-Photo GIF89a, 2x2/2x3/3x3 Social Grid Slicer, 6 Magazine Collages & Sync Compare

    func testMultiPhotoGif89aSocialGridSlicerMagazineAndCompareViewport() throws {
        func solidFrame(w: Int, h: Int, r: UInt8, g: UInt8, b: UInt8) -> (rgba: Data, width: Int, height: Int) {
            var buf = [UInt8](repeating: 255, count: w * h * 4)
            for i in 0..<(w * h) {
                buf[i * 4] = r
                buf[i * 4 + 1] = g
                buf[i * 4 + 2] = b
            }
            return (Data(buf), w, h)
        }

        let frames = [
            solidFrame(w: 32, h: 24, r: 230, g: 40, b: 40),
            solidFrame(w: 24, h: 32, r: 40, g: 210, b: 70),
            solidFrame(w: 28, h: 28, r: 45, g: 110, b: 240)
        ]
        let normalGif = try PhotoCreativeStudioCore.synthesizeMultiPhotoGif89a(
            frames: frames,
            maxEdge: 32,
            fps: 5,
            boomerang: false
        ).get()
        let boomerangGif = try PhotoCreativeStudioCore.synthesizeMultiPhotoGif89a(
            frames: frames,
            maxEdge: 32,
            fps: 5,
            boomerang: true
        ).get()

        XCTAssertEqual(String(decoding: normalGif.prefix(6), as: UTF8.self), "GIF89a")
        XCTAssertEqual(normalGif.last, 0x3B)
        XCTAssertEqual(String(decoding: boomerangGif.prefix(6), as: UTF8.self), "GIF89a")
        XCTAssertEqual(boomerangGif.last, 0x3B)
        XCTAssertGreaterThan(boomerangGif.count, normalGif.count)

        // 90x90 color-coded grid -> 2x2 (4), 2x3 (6), 3x3 (9) social slicer
        let w = 90, h = 90
        var gridRgba = [UInt8](repeating: 255, count: w * h * 4)
        for y in 0..<h {
            let rowCell = y / 30
            for x in 0..<w {
                let colCell = x / 30
                let o = (y * w + x) * 4
                gridRgba[o] = UInt8(rowCell * 80 + 20)
                gridRgba[o + 1] = UInt8(colCell * 80 + 30)
                gridRgba[o + 2] = 140
            }
        }
        let gridData = Data(gridRgba)

        let tiles2x2 = PhotoCreativeStudioCore.sliceRgbaIntoSocialGrid(rgba: gridData, width: w, height: h, preset: .grid2x2)
        XCTAssertEqual(tiles2x2.count, 4)
        XCTAssertEqual(tiles2x2[0].widthPx, 45)
        XCTAssertEqual(tiles2x2[0].heightPx, 45)

        let tiles2x3 = PhotoCreativeStudioCore.sliceRgbaIntoSocialGrid(rgba: gridData, width: w, height: h, preset: .grid2x3, squareTiles: true)
        XCTAssertEqual(tiles2x3.count, 6)
        XCTAssertEqual(tiles2x3[0].widthPx, 30)
        XCTAssertEqual(tiles2x3[0].heightPx, 30)

        let tiles3x3 = PhotoCreativeStudioCore.sliceRgbaIntoSocialGrid(rgba: gridData, width: w, height: h, preset: .grid3x3)
        XCTAssertEqual(tiles3x3.count, 9)
        for idx in 0..<9 {
            let tile = tiles3x3[idx]
            XCTAssertEqual(tile.widthPx, 30)
            XCTAssertEqual(tile.heightPx, 30)
            let centerOff = (15 * 30 + 15) * 4
            let expectedR = UInt8((idx / 3) * 80 + 20)
            let expectedG = UInt8((idx % 3) * 80 + 30)
            XCTAssertEqual(tile.rgba[centerOff], expectedR)
            XCTAssertEqual(tile.rgba[centerOff + 1], expectedG)
        }

        // 6 Magazine Collage templates
        XCTAssertEqual(MagazineCollageTemplate.allCases.count, 6)
        for tpl in MagazineCollageTemplate.allCases {
            let spec = PhotoCreativeStudioCore.magazineTemplateSpec(tpl)
            XCTAssertEqual(spec.slots.count, tpl.slotCount)
            XCTAssertGreaterThan(spec.aspectWidthOverHeight, 0.5)
            for slot in spec.slots {
                XCTAssertGreaterThanOrEqual(slot.normX, 0.0)
                XCTAssertLessThanOrEqual(slot.normX + slot.normW, 1.01)
                XCTAssertGreaterThanOrEqual(slot.normY, 0.0)
                XCTAssertLessThanOrEqual(slot.normY + slot.normH, 1.01)
            }
        }

        // 2/3/4-up Synchronized Compare Viewport & Slideshow BGM WAV synthesizer
        XCTAssertEqual(SynchronizedCompareViewport.computePanes(photoCount: 2).count, 2)
        XCTAssertEqual(SynchronizedCompareViewport.computePanes(photoCount: 3, layout: .threeHeroTop).count, 3)
        XCTAssertEqual(SynchronizedCompareViewport.computePanes(photoCount: 4, layout: .fourQuad).count, 4)

        let zoomed = SynchronizedCompareViewport().applyingGesture(zoomMultiplier: 3.0, deltaNormX: 4.0, deltaNormY: -4.0)
        XCTAssertEqual(zoomed.zoomScale, 3.0, accuracy: 1e-6)
        XCTAssertEqual(zoomed.normPanX, 1.0, accuracy: 1e-6)
        XCTAssertEqual(zoomed.normPanY, -1.0, accuracy: 1e-6)

        XCTAssertEqual(SlideshowTransitionStyle.allCases.count, 5)
        let wav = SlideshowAmbientWavSynthesizer.synthesizeLoopWav(preset: .morningPiano, durationSec: 2.0, sampleRate: 16000)
        XCTAssertEqual(String(decoding: wav.prefix(4), as: UTF8.self), "RIFF")
        XCTAssertEqual(String(decoding: wav[8..<12], as: UTF8.self), "WAVE")
        XCTAssertEqual(wav.count, 64_044)
    }

    // MARK: - 3. Binary .dwg (AC1014 / AC1015) Bit-Stream Entity Parser & ASCII .dxf Parser

    func testBinaryDwgBitStreamAndAsciiDxfParser() throws {
        let entities: [CadGeometricEntity] = [
            .line(layer: "WALL", colorHex: "#F87171", x1: 0.0, y1: 0.0, x2: 120.0, y2: 0.0),
            .circle(layer: "AXIS", colorHex: "#38BDF8", cx: 60.0, cy: 40.0, radius: 15.0),
            .arc(layer: "AXIS", colorHex: "#38BDF8", cx: 60.0, cy: 40.0, radius: 25.0, startDeg: 0.0, endDeg: 90.0),
            .polyline(layer: "WALL", colorHex: "#F87171", points: [(0.0, 0.0), (120.0, 0.0), (120.0, 80.0), (0.0, 80.0)], closed: true)
        ]
        let texts: [CadTextAnnotation] = [
            CadTextAnnotation(layer: "TEXT", colorHex: "#FACC15", text: "主卧 4200x3600", x: 30.0, y: 35.0, height: 5.0)
        ]

        // Test AC1015 (R2000 DefaultDouble DD bit-stream encoding)
        let dwg2000 = CadDwgDxfParser.buildBinaryDwgArchive(versionCode: "AC1015", entities: entities, texts: texts)
        let parsed2000 = try CadDwgDxfParser.parseCadData(dwg2000).get()
        XCTAssertEqual(parsed2000.versionCode, "AC1015")
        XCTAssertEqual(parsed2000.entities.count, 4)
        XCTAssertEqual(parsed2000.texts.count, 1)
        XCTAssertEqual(parsed2000.texts[0].text, "主卧 4200x3600")
        XCTAssertEqual(Set(parsed2000.layers.map(\.name)), Set(["AXIS", "TEXT", "WALL"]))
        XCTAssertEqual(parsed2000.minX, 0.0, accuracy: 1e-4)
        XCTAssertEqual(parsed2000.maxX, 120.0, accuracy: 1e-4)
        XCTAssertEqual(parsed2000.minY, 0.0, accuracy: 1e-4)
        XCTAssertEqual(parsed2000.maxY, 80.0, accuracy: 1e-4)

        // Test AC1014 (R14 3BD bit-stream encoding)
        let dwgR14 = CadDwgDxfParser.buildBinaryDwgArchive(versionCode: "AC1014", entities: entities, texts: texts)
        let parsedR14 = try CadDwgDxfParser.parseCadData(dwgR14).get()
        XCTAssertEqual(parsedR14.versionCode, "AC1014")
        XCTAssertEqual(parsedR14.entities.count, 4)

        // Test ASCII .dxf parser
        let dxfText = """
        0
        SECTION
        2
        ENTITIES
        0
        LINE
        8
        WALL
        62
        1
        10
        10.0
        20
        20.0
        11
        110.0
        21
        20.0
        0
        CIRCLE
        8
        EQUIP
        62
        4
        10
        55.0
        20
        45.0
        40
        12.5
        0
        ENDSEC
        0
        EOF
        """
        let parsedDxf = try CadDwgDxfParser.parseCadData(Data(dxfText.utf8)).get()
        XCTAssertEqual(parsedDxf.versionCode, "DXF")
        XCTAssertEqual(parsedDxf.entities.count, 2)
        XCTAssertEqual(Set(parsedDxf.layers.map(\.name)), Set(["EQUIP", "WALL"]))

        // Verify Camera RAW extension catalog
        XCTAssertTrue(CameraRawFormatDetector.isCameraRawExtension("dng"))
        XCTAssertTrue(CameraRawFormatDetector.isCameraRawExtension(".CR3"))
        XCTAssertTrue(CameraRawFormatDetector.isCameraRawExtension("arw"))
        XCTAssertFalse(CameraRawFormatDetector.isCameraRawExtension("jpg"))
    }

    // MARK: - 4. PSD Multi-Layer PackBits RLE Channel Decoder, Visibility Toggle & Transparent Layer Export

    func testPsdPerLayerPackBitsRleCompositeAndTransparentSingleLayerExport() throws {
        var bgRgba = [UInt8](repeating: 0, count: 16 * 16 * 4)
        for i in 0..<(16 * 16) {
            bgRgba[i * 4] = 20
            bgRgba[i * 4 + 1] = 60
            bgRgba[i * 4 + 2] = 220
            bgRgba[i * 4 + 3] = 255
        }

        // 8x8 badge placed at (4, 4): outer 2px border is transparent (alpha=0), inner 4x4 is opaque red
        var badgeRgba = [UInt8](repeating: 0, count: 8 * 8 * 4)
        for y in 2..<6 {
            for x in 2..<6 {
                let o = (y * 8 + x) * 4
                badgeRgba[o] = 240
                badgeRgba[o + 1] = 30
                badgeRgba[o + 2] = 30
                badgeRgba[o + 3] = 255
            }
        }

        let psdData = PsdDocumentDecoder.buildSyntheticRlePsd(
            canvasWidth: 16,
            canvasHeight: 16,
            layers: [
                (name: "背景底图", left: 0, top: 0, width: 16, height: 16, opacity: 255, visible: true, rgba: Data(bgRgba)),
                (name: "角标印章", left: 4, top: 4, width: 8, height: 8, opacity: 255, visible: true, rgba: Data(badgeRgba))
            ]
        )

        let doc = try PsdDocumentDecoder.decodePsd(data: psdData).get()
        XCTAssertEqual(doc.canvasWidth, 16)
        XCTAssertEqual(doc.canvasHeight, 16)
        XCTAssertEqual(doc.layers.count, 2)
        XCTAssertEqual(doc.layers[0].name, "背景底图")
        XCTAssertEqual(doc.layers[1].name, "角标印章")

        // Both layers visible -> center (8, 8) shows red badge, corner (1, 1) shows blue background
        let compBoth = PsdDocumentDecoder.compositeVisibleLayers(document: doc, visibleIndices: [0, 1])
        let centerOff = (8 * 16 + 8) * 4
        let cornerOff = (1 * 16 + 1) * 4
        XCTAssertEqual(compBoth.rgba[centerOff], 240)
        XCTAssertEqual(compBoth.rgba[centerOff + 2], 30)
        XCTAssertEqual(compBoth.rgba[cornerOff], 20)
        XCTAssertEqual(compBoth.rgba[cornerOff + 2], 220)

        // Toggle top badge layer OFF -> center (8, 8) reveals blue background underneath
        let compBgOnly = PsdDocumentDecoder.compositeVisibleLayers(document: doc, visibleIndices: [0])
        XCTAssertEqual(compBgOnly.rgba[centerOff], 20)
        XCTAssertEqual(compBgOnly.rgba[centerOff + 1], 60)
        XCTAssertEqual(compBgOnly.rgba[centerOff + 2], 220)

        // Single-layer transparent extraction -> 8x8 tight bounds with alpha=0 outside drawn square
        guard let single = PsdDocumentDecoder.extractSingleLayerTransparentRgba(document: doc, layerIndex: 1, fullCanvasSize: false) else {
            XCTFail("Expected non-nil extracted layer")
            return
        }
        XCTAssertEqual(single.width, 8)
        XCTAssertEqual(single.height, 8)
        XCTAssertEqual(single.rgba[3], 0, "Transparent border pixel must retain alpha == 0")
        let innerOff = (3 * 8 + 3) * 4
        XCTAssertEqual(single.rgba[innerOff], 240)
        XCTAssertEqual(single.rgba[innerOff + 3], 255)
    }

    // MARK: - 5. Exam Question Auto-Segmentation, Handwriting Clean & A4 Practice Paper Pagination

    func testExamQuestionAutoSegmentationHandwritingCleanAndA4Pagination() {
        let lines: [OcrLineBox] = [
            OcrLineBox(text: "一、综合测试题", left: 0.06, top: 0.04, right: 0.36, bottom: 0.07),
            OcrLineBox(text: "1. 已知函数 f(x) = sin(x) + 2x，求导数 f'(0) 的值", left: 0.06, top: 0.11, right: 0.82, bottom: 0.14),
            OcrLineBox(text: "A. 1    B. 2    C. 3    D. 4", left: 0.08, top: 0.15, right: 0.72, bottom: 0.18),
            OcrLineBox(text: "2、在光滑水平面上，质量为 2kg 的物体受到 6N 牛顿拉力，求加速度", left: 0.06, top: 0.27, right: 0.88, bottom: 0.31),
            OcrLineBox(text: "3. 将 NaOH 溶液滴入 H2SO4 溶液中发生中和反应，计算摩尔浓度", left: 0.06, top: 0.43, right: 0.89, bottom: 0.47)
        ]

        let questions = ExamQuestionSegmenter.segmentQuestions(lines: lines)
        XCTAssertEqual(questions.count, 3)
        XCTAssertTrue(questions[0].stemText.contains("A. 1"), "Choice options must stay attached to Question 1")
        XCTAssertEqual(questions[0].subject, .math)
        XCTAssertEqual(questions[1].subject, .physics)
        XCTAssertEqual(questions[2].subject, .chemistry)

        // Crop Question 1 from synthetic 100x100 exam sheet containing black print + red teacher pen mark
        let pw = 100, ph = 100
        var pageRgba = [UInt8](repeating: 246, count: pw * ph * 4)
        for i in 0..<(pw * ph) { pageRgba[i * 4 + 3] = 255 }
        // Printed black stem pixel at (20, 13) and red ink check mark at (50, 16)
        let blackOff = (13 * pw + 20) * 4
        pageRgba[blackOff] = 18; pageRgba[blackOff + 1] = 18; pageRgba[blackOff + 2] = 20
        let redOff = (16 * pw + 50) * 4
        pageRgba[redOff] = 235; pageRgba[redOff + 1] = 24; pageRgba[redOff + 2] = 24

        let cleaned = ExamQuestionSegmenter.cropAndCleanQuestionRgba(
            pageRgba: Data(pageRgba),
            pageWidth: pw,
            pageHeight: ph,
            question: questions[0],
            eraseHandwriting: true
        )
        XCTAssertGreaterThan(cleaned.width, 60)
        XCTAssertGreaterThan(cleaned.height, 6)

        // Verify red ink was erased to clean paper while printed black pixel remained dark
        let x0 = Int((questions[0].normLeft * Double(pw)).rounded())
        let y0 = Int((questions[0].normTop * Double(ph)).rounded())
        let relRedX = 50 - x0
        let relRedY = 16 - y0
        let cRedOff = (relRedY * cleaned.width + relRedX) * 4
        XCTAssertGreaterThan(cleaned.rgba[cRedOff + 1], 210, "Red teacher ink must be erased back to white paper")

        let relBlkX = 20 - x0
        let relBlkY = 13 - y0
        let cBlkOff = (relBlkY * cleaned.width + relBlkX) * 4
        XCTAssertLessThan(cleaned.rgba[cBlkOff], 90, "Printed black glyph must remain sharp and legible")

        // Verify A4 practice exam layout pagination across multiple pages
        let cfg = MistakePracticePaperConfig(spacingPreset: .generous)
        let planned = ExamQuestionSegmenter.planPracticeExamA4Pages(
            itemImageSizes: Array(repeating: (widthPx: 800, heightPx: 260), count: 8),
            config: cfg
        )
        XCTAssertGreaterThanOrEqual(planned.count, 2)
        XCTAssertTrue(planned[0].isFirstQuestionPage)
        XCTAssertFalse(planned[1].isFirstQuestionPage)
        XCTAssertEqual(planned.reduce(0) { $0 + $1.placements.count }, 8)
    }

    // MARK: - 6. Screen Moiré Suppression & Dual-Shot Laminated ID Anti-Glare Fusion

    func testScreenMoireSuppressionAndDualShotAntiGlareFusion() {
        // 1. High-frequency alternating red/blue screen subpixel Moiré fringe pattern
        let mw = 24, mh = 24
        var moireRgba = [UInt8](repeating: 255, count: mw * mh * 4)
        for y in 0..<mh {
            for x in 0..<mw {
                let o = (y * mw + x) * 4
                if (x + y) % 2 == 0 {
                    moireRgba[o] = 220; moireRgba[o + 1] = 120; moireRgba[o + 2] = 60
                } else {
                    moireRgba[o] = 60; moireRgba[o + 1] = 120; moireRgba[o + 2] = 220
                }
            }
        }
        let suppressed = DocUltimateImageFilters.suppressScreenMoireRgba(
            rgba: Data(moireRgba),
            width: mw,
            height: mh,
            strength: 0.90
        )
        let centerOff = (12 * mw + 12) * 4
        let diffAfter = abs(Int(suppressed[centerOff]) - Int(suppressed[centerOff + 2]))
        XCTAssertLessThan(diffAfter, 40, "Subpixel rainbow chroma fringe (initial |R-B|=160) must be strongly attenuated")

        // 2. Dual-Shot Laminated ID Anti-Glare Fusion with 2D translation shift (dx=+2, dy=-1)
        let iw = 32, ih = 32
        var shotA = [UInt8](repeating: 255, count: iw * ih * 4)
        var shotB = [UInt8](repeating: 255, count: iw * ih * 4)

        func cardDiffuseColor(cardX: Int, cardY: Int) -> (UInt8, UInt8, UInt8) {
            let r = UInt8(45 + (cardX * 3) % 50)
            let g = UInt8(95 + (cardY * 4) % 50)
            let b: UInt8 = 178
            return (r, g, b)
        }

        for y in 0..<ih {
            for x in 0..<iw {
                let o = (y * iw + x) * 4
                let cA = cardDiffuseColor(cardX: x, cardY: y)
                shotA[o] = cA.0; shotA[o + 1] = cA.1; shotA[o + 2] = cA.2

                // Shot B is shifted by (+2, -1) relative to Shot A
                let srcCardX = max(0, min(iw - 1, x - 2))
                let srcCardY = max(0, min(ih - 1, y + 1))
                let cB = cardDiffuseColor(cardX: srcCardX, cardY: srcCardY)
                shotB[o] = cB.0; shotB[o + 1] = cB.1; shotB[o + 2] = cB.2
            }
        }

        // Specular white glare hotspot in Shot A at 8..<14, 8..<14
        for y in 8..<14 {
            for x in 8..<14 {
                let o = (y * iw + x) * 4
                shotA[o] = 252; shotA[o + 1] = 253; shotA[o + 2] = 250
            }
        }
        // Separate glare hotspot in Shot B at 22..<26, 20..<24
        for y in 20..<24 {
            for x in 22..<26 {
                let o = (y * iw + x) * 4
                shotB[o] = 251; shotB[o + 1] = 252; shotB[o + 2] = 249
            }
        }

        let fused = DocUltimateImageFilters.fuseDualShotAntiGlareRgba(
            shotARgba: Data(shotA),
            widthA: iw,
            heightA: ih,
            shotBRgba: Data(shotB),
            widthB: iw,
            heightB: ih
        )
        XCTAssertGreaterThanOrEqual(fused.healedPixelCount, 30)

        let healedSpotOff = (10 * iw + 10) * 4
        XCTAssertLessThan(fused.rgba[healedSpotOff], 120, "Specular glare hotspot in Shot A must be replaced by diffuse card detail")
        XCTAssertGreaterThan(fused.rgba[healedSpotOff + 2], 150)

        let cleanSpotOff = (21 * iw + 23) * 4
        XCTAssertLessThan(fused.rgba[cleanSpotOff], 120, "Hotspot present only in Shot B must not contaminate clean Shot A region")
    }

    // MARK: - 7. Multi-Page Contract Straddle Seal (骑缝章) & PDF AcroForm Inspector

    func testMultiPageContractStraddleSealAndAcroFormFieldInspector() {
        let pageDims = Array(repeating: (width: 595.28, height: 841.89), count: 4)
        let slices = ContractStraddleSealCore.computeStraddleSlices(
            pageSizesPt: pageDims,
            sealDiameterPt: 120.0,
            verticalCenterRatio: 0.50
        )
        XCTAssertEqual(slices.count, 4)
        for (idx, sl) in slices.enumerated() {
            XCTAssertEqual(sl.pageIndex, idx)
            XCTAssertEqual(sl.normSliceWidth, 0.25, accuracy: 1e-6)
            XCTAssertEqual(sl.stampWidthPt, 30.0, accuracy: 1e-4)
            XCTAssertEqual(sl.stampXPt, 595.28 - 30.0, accuracy: 1e-4, "Straddle slice must sit flush on the right page edge")
        }

        let sealBitmap = Data(repeating: 210, count: 100 * 100 * 4)
        let bitmapStrips = ContractStraddleSealCore.sliceSealRgbaVertically(
            sealRgba: sealBitmap,
            sealWidth: 100,
            sealHeight: 100,
            pageCount: 4
        )
        XCTAssertEqual(bitmapStrips.count, 4)
        XCTAssertEqual(bitmapStrips.map(\.width).reduce(0, +), 100)

        // Synthetic PDF with UTF-16BE CJK field name, checkbox (/Btn /Yes), and read-only choice (/Ch)
        let acroPdf = """
        %PDF-1.4
        1 0 obj << /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] >> >> endobj
        2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
        3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Annots [4 0 R 5 0 R 6 0 R] >> endobj
        4 0 obj << /Type /Annot /Subtype /Widget /FT /Tx /T <FEFF753265B9540D79F0> /V (瞬贴企业用户) /Rect [72 700 260 724] >> endobj
        5 0 obj << /Type /Annot /Subtype /Widget /FT /Btn /T (agree_clause) /V /Yes /Rect [72 660 88 676] >> endobj
        6 0 obj << /Type /Annot /Subtype /Widget /FT /Ch /T (branch_city) /V (Shanghai) /Opt [(Beijing) (Shanghai) (Shenzhen)] /Ff 1 /Rect [72 620 210 642] >> endobj
        %%EOF
        """
        let acroData = Data(acroPdf.utf8)
        let fields = PdfAcroFormCore.inspectAcroFormFields(pdfData: acroData)
        XCTAssertEqual(fields.count, 3)

        XCTAssertEqual(fields[0].fieldName, "甲方名称")
        XCTAssertEqual(fields[0].kind, .text)
        XCTAssertEqual(fields[0].textValue, "瞬贴企业用户")
        XCTAssertEqual(fields[0].rectWidthPt, 188.0, accuracy: 1e-3)

        XCTAssertEqual(fields[1].fieldName, "agree_clause")
        XCTAssertEqual(fields[1].kind, .checkbox)
        XCTAssertTrue(fields[1].isChecked)

        XCTAssertEqual(fields[2].fieldName, "branch_city")
        XCTAssertEqual(fields[2].kind, .choice)
        XCTAssertEqual(fields[2].options, ["Beijing", "Shanghai", "Shenzhen"])
        XCTAssertTrue(fields[2].isReadOnly)

        let digest = PdfAcroFormCore.computeTamperEvidentSealDigest(
            pdfData: acroData,
            signerTitle: "合同专用章",
            filledFieldCount: 3,
            dateText: "2026-12-26"
        )
        XCTAssertEqual(digest.sha256Hex.count, 64)
        XCTAssertTrue(digest.verificationFooter.contains("合同专用章"))
    }

    // MARK: - 8. Page-Turn Stillness Auto-Shutter State Machine & TTS Sentence Splitter

    func testPageTurnStillnessAutoShutterStateMachineAndTtsSplitter() {
        let w = 48, h = 48

        func makeSharpPageRgba(invertPhase: Bool) -> Data {
            var buf = [UInt8](repeating: 255, count: w * h * 4)
            for y in 0..<h {
                for x in 0..<w {
                    let cell = ((x / 3) + (y / 3)) % 2 == 0
                    let bright = invertPhase ? !cell : cell
                    let v: UInt8 = bright ? 235 : 22
                    let o = (y * w + x) * 4
                    buf[o] = v; buf[o + 1] = v; buf[o + 2] = v
                }
            }
            return Data(buf)
        }

        let page1 = makeSharpPageRgba(invertPhase: false)
        let page2 = makeSharpPageRgba(invertPhase: true)
        let blurryFrame = Data(repeating: 128, count: w * h * 4)

        var state = PageTurnAutoShutterState()
        let cfg = PageTurnAutoShutterConfig(
            motionSpikeThreshold: 14.5,
            stillnessThreshold: 4.2,
            requiredStillDurationMs: 600,
            minLaplacianSharpness: 11.0,
            postCaptureCooldownMs: 750
        )

        // Frame 1 (t = 0 ms): initializes reference grid, does not fire yet
        var step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page1, width: w, height: h, timestampMs: 0, state: state, config: cfg)
        state = step.nextState
        XCTAssertFalse(step.evaluation.shouldFireShutter)

        // Frame 2 (t = 350 ms): < 600 ms stillness -> still stabilizing
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page1, width: w, height: h, timestampMs: 350, state: state, config: cfg)
        state = step.nextState
        XCTAssertFalse(step.evaluation.shouldFireShutter)
        XCTAssertEqual(step.evaluation.phase, .stabilizingFocus)

        // Frame 3 (t = 640 ms): >= 600 ms stillness & high Laplacian sharpness -> FIRES shutter #1!
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page1, width: w, height: h, timestampMs: 640, state: state, config: cfg)
        state = step.nextState
        XCTAssertTrue(step.evaluation.shouldFireShutter)
        XCTAssertEqual(state.capturedPageCount, 1)

        // Frame 4 (t = 1600 ms): same page un-turned -> holds without duplicate capture
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page1, width: w, height: h, timestampMs: 1600, state: state, config: cfg)
        state = step.nextState
        XCTAssertFalse(step.evaluation.shouldFireShutter)
        XCTAssertEqual(step.evaluation.phase, .holdingCapturedPage)

        // Frame 5 (t = 1900 ms): page turns to out-of-focus blurry page -> motion spike detected
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: blurryFrame, width: w, height: h, timestampMs: 1900, state: state, config: cfg)
        state = step.nextState
        XCTAssertEqual(step.evaluation.phase, .pageTurningMotion)
        XCTAssertFalse(step.evaluation.shouldFireShutter)

        // Frames 6 & 7 (t = 2000..2700 ms): still for 700 ms BUT out of focus (sharpness == 0) -> MUST NOT fire!
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: blurryFrame, width: w, height: h, timestampMs: 2000, state: state, config: cfg)
        state = step.nextState
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: blurryFrame, width: w, height: h, timestampMs: 2700, state: state, config: cfg)
        state = step.nextState
        XCTAssertFalse(step.evaluation.shouldFireShutter, "Out-of-focus page must never trigger auto-shutter")

        // Frames 8..10: sharp page 2 arrives (t = 2900), stabilizes at t = 3000, fires at t = 3620!
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page2, width: w, height: h, timestampMs: 2900, state: state, config: cfg)
        state = step.nextState
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page2, width: w, height: h, timestampMs: 3000, state: state, config: cfg)
        state = step.nextState
        step = PageTurnAutoShutterEngine.evaluateFrame(currRgba: page2, width: w, height: h, timestampMs: 3620, state: state, config: cfg)
        state = step.nextState
        XCTAssertTrue(step.evaluation.shouldFireShutter)
        XCTAssertEqual(state.capturedPageCount, 2)

        // Sentence-highlighted TTS Proofreading Splitter
        let sentences = TtsProofreadingSplitter.splitSentences("第一句校对正常。第二句含小数 3.14 不会误断！第三句核对完毕？")
        XCTAssertEqual(sentences.count, 3)
        XCTAssertTrue(sentences[1].text.contains("3.14"))
    }

    // MARK: - 9. Native Electronic PDF Styled Text/Color/Hyperlink/Vector-Table Stream Parser & Office Exporter

    func testNativePdfStyledStreamTableHyperlinkAndOfficeExport() {
        let contentStream = """
        BT
        /F1 18 Tf
        0.85 0.12 0.10 rg
        1 0 0 1 54 764 Tm
        (Official Portal) Tj
        ET
        60 600 m 300 600 l S
        60 570 m 300 570 l S
        60 540 m 300 540 l S
        60 600 m 60 540 l S
        180 600 m 180 540 l S
        300 600 m 300 540 l S
        BT
        /F2 12 Tf
        0 0 0 rg
        1 0 0 1 72 580 Tm
        (Item) Tj
        1 0 0 1 192 580 Tm
        (Amount) Tj
        1 0 0 1 72 550 Tm
        (Server) Tj
        1 0 0 1 192 550 Tm
        (1280) Tj
        ET
        """

        let vectorPdf = """
        %PDF-1.4
        1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
        2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
        3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Annots [6 0 R] /Contents 7 0 R >> endobj
        4 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >> endobj
        5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
        6 0 obj << /Type /Annot /Subtype /Link /Rect [50 755 240 785] /A << /S /URI /URI (https://fwpt.cn/docs) >> >> endobj
        7 0 obj << /Length \(contentStream.utf8.count) >>
        stream
        \(contentStream)
        endstream
        endobj
        %%EOF
        """

        let pages = NativePdfStreamExtractor.extractStyledPages(pdfData: Data(vectorPdf.utf8))
        XCTAssertEqual(pages.count, 1)
        XCTAssertTrue(pages[0].hasNativeGlyphStream)
        XCTAssertEqual(pages[0].hyperlinks.count, 1)
        XCTAssertEqual(pages[0].hyperlinks[0].url, "https://fwpt.cn/docs")

        guard let headingRun = pages[0].runs.first(where: { $0.text == "Official Portal" }) else {
            XCTFail("Expected styled heading run")
            return
        }
        XCTAssertTrue(headingRun.bold)
        XCTAssertEqual(headingRun.fontSizePt, 18.0, accuracy: 0.01)
        XCTAssertEqual(headingRun.colorHex, "D91F1A")
        XCTAssertEqual(headingRun.hyperlinkUrl, "https://fwpt.cn/docs")

        XCTAssertEqual(pages[0].vectorTables.count, 1)
        XCTAssertEqual(pages[0].vectorTables[0].rows, [["Item", "Amount"], ["Server", "1280"]])

        // Styled .docx export verification
        let docxData = NativePdfStyledOfficeExporter.buildStyledDocx(title: "年度报告", pages: pages)
        let docxEntries = unpackZipArchive(docxData)
        let wordDocXml = String(data: docxEntries["word/document.xml"] ?? Data(), encoding: .utf8) ?? ""
        let wordRelsXml = String(data: docxEntries["word/_rels/document.xml.rels"] ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(wordDocXml.contains("D91F1A"))
        XCTAssertTrue(wordDocXml.contains("<w:sz w:val=\"36\"/>"))
        XCTAssertTrue(wordDocXml.contains("<w:hyperlink "))
        XCTAssertTrue(wordDocXml.contains("<w:tbl>"))
        XCTAssertTrue(wordDocXml.contains("Server"))
        XCTAssertTrue(wordRelsXml.contains("https://fwpt.cn/docs"))

        // Styled .xlsx & .pptx export verification
        let xlsxData = NativePdfStyledOfficeExporter.buildStyledXlsx(sheetName: "明细表", pages: pages)
        let xlsxEntries = unpackZipArchive(xlsxData)
        XCTAssertNotNil(xlsxEntries["xl/worksheets/sheet1.xml"])

        let pptxData = NativePdfStyledOfficeExporter.buildStyledPptx(title: "年度演示", pages: pages)
        let pptxEntries = unpackZipArchive(pptxData)
        let slide1Xml = String(data: pptxEntries["ppt/slides/slide1.xml"] ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(slide1Xml.contains("D91F1A"))
        XCTAssertTrue(slide1Xml.contains("hlinkClick"))
    }

    // MARK: - 10. Official OneID Personal Cloud Vault Codec & Full-PDF Translation Planner

    func testOneIdPersonalVaultCodecAndPdfTranslationPlanner() throws {
        XCTAssertEqual(
            OneIdPersonalVaultCodec.normalizeFolderPath("..\\../2026合同//扫描归档/./"),
            "/2026合同/扫描归档"
        )
        XCTAssertEqual(
            OneIdPersonalVaultCodec.buildQuotaURL()?.absoluteString,
            "https://fwpt.cn/pinshot-api/api/v1/vault/quota"
        )
        XCTAssertNil(
            OneIdPersonalVaultCodec.buildItemActionURL(action: "download", itemId: "../etc/passwd"),
            "Path traversal item IDs must be rejected"
        )
        XCTAssertEqual(
            OneIdPersonalVaultCodec.buildItemActionURL(action: "trash", itemId: "vault_item_01")?.absoluteString,
            "https://fwpt.cn/pinshot-api/api/v1/vault/trash/vault_item_01"
        )

        // Safe non-JSON HTTP 403 error message preservation
        let corsErr = OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(
            data: Data("Invalid CORS request".utf8),
            statusCode: 403,
            fallbackContext: "同步云空间"
        )
        XCTAssertTrue(corsErr.contains("403"))
        XCTAssertTrue(corsErr.contains("Invalid CORS request"))

        let quotaJson = Data(#"{"ok":true,"usedBytes":10485760,"quotaBytes":524288000,"itemCount":12,"trashCount":2}"#.utf8)
        let quota = try OneIdPersonalVaultCodec.parseQuotaResponse(data: quotaJson, statusCode: 200).get()
        XCTAssertEqual(quota.usedBytes, 10_485_760)
        XCTAssertEqual(quota.itemCount, 12)
        XCTAssertEqual(quota.trashCount, 2)
        XCTAssertEqual(quota.usageFraction, 0.02, accuracy: 1e-4)

        let listJson = Data(#"{"ok":true,"folder":"/合同","folders":["2026"],"items":[{"id":"doc_1","name":"采购协议.pdf","mimeType":"application/pdf","sizeBytes":40960,"updatedAt":1760000000000}]}"#.utf8)
        let listRes = try OneIdPersonalVaultCodec.parseListResponse(data: listJson, statusCode: 200).get()
        XCTAssertEqual(listRes.currentFolder, "/合同")
        XCTAssertEqual(listRes.folders, ["/合同/2026"])
        XCTAssertEqual(listRes.items.count, 1)
        XCTAssertEqual(listRes.items[0].fileExtension, "pdf")
        XCTAssertFalse(listRes.items[0].isTrashed)

        // Full-Document PDF Bilingual Translation batching & spread math
        let blocks = [
            PdfTranslatableBlock(pageIndex: 0, normX: 0.1, normY: 0.1, normW: 0.8, normH: 0.05, sourceText: "Executive Summary"),
            PdfTranslatableBlock(pageIndex: 1, normX: 0.1, normY: 0.2, normW: 0.8, normH: 0.05, sourceText: "Quarterly Revenue Growth")
        ]
        let batches = PdfFullTranslationPlanner.buildBatchRanges(blocks: blocks, maxCharsPerBatch: 1000)
        XCTAssertEqual(batches, [[0, 1]])
        let parsed = PdfFullTranslationPlanner.parseBatchResponse("[[#0]] 执行摘要\n[[#1]] 季度营收增长", expectedCount: 2)
        XCTAssertEqual(parsed, ["执行摘要", "季度营收增长"])

        let spread = PdfFullTranslationPlanner.computeSideBySideSpreadSizes(pageWidthPt: 595.0, pageHeightPt: 842.0, gutterPt: 18.0)
        XCTAssertEqual(spread.spreadWidthPt, 1208.0, accuracy: 1e-4)
        XCTAssertEqual(spread.rightOriginX, 613.0, accuracy: 1e-4)
    }
}
